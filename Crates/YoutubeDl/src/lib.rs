//! # Example
//!
//! ```no_run
//! use youtube_dl::Youtube;
//!
//! # async fn run() -> Result<(), youtube_dl::Error> {
//! let yt = Youtube::new();
//! let info = yt.resolve("https://www.youtube.com/watch?v=BnPSlU0EimI").await?;
//! let audio = yt.download_audio(&info, None).await?;
//! println!("{} bytes of {}", audio.bytes.len(), audio.container);
//! # Ok(())
//! # }
//! ```

pub mod error;
mod winhttp;

pub use error::{Error, Result};

use serde_json::{Value, json};

const PLAYER_PATH: &str = "/youtubei/v1/player?prettyPrint=false";
const SEARCH_PATH: &str = "/youtubei/v1/search?prettyPrint=false";
const PLAYER_HOST: &str = "www.youtube.com";

const CONTEXTS: &[(&str, &str)] = &[("ANDROID", "20.10.38"), ("IOS", "20.10.4")];

#[derive(Debug, Clone)]
pub struct Format {
    pub itag: u64,
    pub bitrate: u64,
    pub content_length: Option<u64>,
    pub url: String,
}

#[derive(Debug, Clone)]
pub struct VideoInfo {
    pub id: String,
    pub title: String,
    pub author: String,
    pub duration_ms: Option<u64>,
    client: &'static str,
    pub formats: Vec<Format>,
}

#[derive(Debug)]
pub struct AudioData {
    pub bytes: Vec<u8>,
    pub container: String,
    pub duration_ms: Option<u64>,
}

pub type ProgressFn = dyn Fn(u8) + Send + Sync;

pub(crate) const MAX_BYTES: u64 = 256 * 1024 * 1024;
const CHUNK: u64 = 1024 * 1024;

fn parse_search_hits(data: &Value) -> Vec<SearchHit> {
    let mut hits = Vec::new();
    let sections = data
        .pointer(
            "/contents/twoColumnSearchResultsRenderer/primaryContents/sectionListRenderer/contents",
        )
        .or_else(|| data.pointer("/contents/sectionListRenderer/contents"))
        .and_then(Value::as_array);
    for section in sections.into_iter().flatten() {
        let items = section
            .pointer("/itemSectionRenderer/contents")
            .and_then(Value::as_array);
        for item in items.into_iter().flatten() {
            let v = item
                .get("videoRenderer")
                .or_else(|| item.get("compactVideoRenderer"));
            let Some(v) = v else { continue };
            let Some(id) = v["videoId"].as_str() else {
                continue;
            };
            let title = v
                .pointer("/title/runs/0/text")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .trim()
                .to_owned();
            let author = [
                "/ownerText/runs/0/text",
                "/longBylineText/runs/0/text",
                "/shortBylineText/runs/0/text",
            ]
            .iter()
            .find_map(|p| v.pointer(p).and_then(Value::as_str))
            .unwrap_or_default()
            .trim()
            .to_owned();
            let duration_s = ["/lengthText/simpleText", "/lengthText/runs/0/text"]
                .iter()
                .find_map(|p| v.pointer(p).and_then(Value::as_str))
                .and_then(parse_duration);
            if title.is_empty() {
                continue;
            }
            hits.push(SearchHit {
                id: id.to_owned(),
                title,
                author,
                duration_s,
            });
        }
    }
    hits
}

fn parse_duration(text: &str) -> Option<u64> {
    let mut total = 0u64;
    for part in text.trim().split(':') {
        total = total.checked_mul(60)?.checked_add(part.parse().ok()?)?;
    }
    (total > 0).then_some(total)
}

struct PageUrl<'a> {
    host: &'a str,
    path_query: &'a str,
}

fn parse_page(url: &str) -> Option<PageUrl<'_>> {
    let rest = url.strip_prefix("https://")?;
    let host_end = rest.find(['/', '?'])?;
    let host = &rest[..host_end];
    if host.is_empty() || host.contains(['@', ':']) {
        return None;
    }
    Some(PageUrl {
        host,
        path_query: &rest[host_end..],
    })
}

pub fn video_id(url: &str) -> Option<String> {
    let page = parse_page(url)?;
    let id = match page.host {
        "youtu.be" => {
            let path = page
                .path_query
                .trim_start_matches('/')
                .split(['?', '&'])
                .next()?;
            if path.contains('/') {
                return None;
            }
            path
        }
        "www.youtube.com" | "music.youtube.com" | "m.youtube.com" => {
            let (path, query) = page
                .path_query
                .split_once('?')
                .unwrap_or((page.path_query, ""));
            if path == "/watch" {
                query.split('&').find_map(|pair| pair.strip_prefix("v="))?
            } else {
                path.strip_prefix("/shorts/")?
            }
        }
        _ => return None,
    };
    (id.len() == 11
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'))
    .then(|| id.to_owned())
}

#[derive(Debug, Clone)]
pub struct SearchHit {
    pub id: String,
    pub title: String,
    pub author: String,
    pub duration_s: Option<u64>,
}

pub struct Youtube;

impl Youtube {
    pub fn new() -> Self {
        Self
    }

    pub async fn search(&self, query: &str) -> Result<Vec<SearchHit>> {
        let mut last = Error::Other("поиск не дал результата".into());
        for &(name, version) in CONTEXTS {
            match tokio::task::block_in_place(|| self.search_once(query, name, version)) {
                Ok(hits) if !hits.is_empty() => return Ok(hits),
                Ok(_) => last = Error::Other("поиск вернул пусто".into()),
                Err(err) => last = err,
            }
        }
        Err(last)
    }

    fn search_once(&self, query: &str, name: &str, version: &str) -> Result<Vec<SearchHit>> {
        let mut client = json!({"clientName": name, "clientVersion": version});
        if name == "ANDROID" {
            client["androidSdkVersion"] = json!(30);
        } else if name == "IOS" {
            client["deviceModel"] = json!("iPhone16,2");
        }
        let body = json!({"context": {"client": client}, "query": query}).to_string();
        let (status, bytes) = winhttp::Connection::open(PLAYER_HOST)?.request(
            "POST",
            SEARCH_PATH,
            Some("Content-Type: application/json"),
            body.as_bytes(),
        )?;
        if status != 200 {
            return Err(Error::Status(status));
        }
        let data: Value = serde_json::from_slice(&bytes)?;
        Ok(parse_search_hits(&data))
    }

    pub async fn resolve(&self, url: &str) -> Result<VideoInfo> {
        let id = video_id(url).ok_or_else(|| Error::Other(format!("не ссылка на видео: {url}")))?;
        let mut last = Error::NoAudio(id.clone());
        for &(name, version) in CONTEXTS {
            let step = id.clone();
            match tokio::task::block_in_place(|| self.player(&step, name, version)) {
                Ok(info) => return Ok(info),
                Err(err) => last = err,
            }
        }
        Err(last)
    }

    fn player(&self, id: &str, name: &'static str, version: &str) -> Result<VideoInfo> {
        let mut client = json!({"clientName": name, "clientVersion": version});
        if name == "ANDROID" {
            client["androidSdkVersion"] = json!(30);
        } else if name == "IOS" {
            client["deviceModel"] = json!("iPhone16,2");
        }
        let body = json!({"context": {"client": client}, "videoId": id}).to_string();
        let (status, bytes) = winhttp::Connection::open(PLAYER_HOST)?.request(
            "POST",
            PLAYER_PATH,
            Some("Content-Type: application/json"),
            body.as_bytes(),
        )?;
        if status != 200 {
            return Err(Error::Status(status));
        }
        let data: Value = serde_json::from_slice(&bytes)?;
        let playability = &data["playabilityStatus"];
        let status = playability["status"].as_str().unwrap_or("UNKNOWN");
        if status != "OK" {
            return Err(Error::Playability {
                status: status.to_owned(),
                reason: playability["reason"]
                    .as_str()
                    .unwrap_or_default()
                    .to_owned(),
            });
        }
        let details = &data["videoDetails"];
        let title = details["title"]
            .as_str()
            .unwrap_or_default()
            .trim()
            .to_owned();
        let author = details["author"]
            .as_str()
            .unwrap_or_default()
            .trim()
            .to_owned();
        if title.is_empty() || author.is_empty() {
            return Err(Error::Other("YouTube не вернул название видео.".into()));
        }
        let duration_ms = details["lengthSeconds"]
            .as_str()
            .and_then(|s| s.parse::<u64>().ok())
            .filter(|s| (1..=86400).contains(s))
            .map(|s| s * 1000);
        let mut formats = Vec::new();
        let mut ciphered = false;
        for row in data["streamingData"]["adaptiveFormats"]
            .as_array()
            .into_iter()
            .flatten()
        {
            let mime = row["mimeType"].as_str().unwrap_or_default();
            if !mime.starts_with("audio/mp4") {
                continue;
            }
            let Some(url) = row["url"].as_str() else {
                ciphered |= row["signatureCipher"].is_string();
                continue;
            };
            let valid = parse_page(url).is_some_and(|page| page.host.ends_with(".googlevideo.com"));
            if !valid {
                continue;
            }
            formats.push(Format {
                itag: row["itag"].as_u64().unwrap_or_default(),
                bitrate: row["bitrate"].as_u64().unwrap_or_default(),
                content_length: row["contentLength"]
                    .as_str()
                    .and_then(|s| s.parse::<u64>().ok())
                    .filter(|n| (1024..=MAX_BYTES).contains(n)),
                url: url.to_owned(),
            });
        }
        if formats.is_empty() {
            return Err(if ciphered {
                Error::Ciphered(id.to_owned())
            } else {
                Error::NoAudio(id.to_owned())
            });
        }
        formats.sort_by_key(|format| std::cmp::Reverse(format.bitrate));
        Ok(VideoInfo {
            id: id.to_owned(),
            title,
            author,
            duration_ms,
            client: name,
            formats,
        })
    }

    pub async fn download_audio(
        &self,
        info: &VideoInfo,
        progress: Option<&ProgressFn>,
    ) -> Result<AudioData> {
        match self.download_formats(info, progress) {
            Ok(audio) => Ok(audio),
            Err(err) => {
                let alternate = CONTEXTS.iter().find(|(name, _)| *name != info.client);
                let Some(&(name, version)) = alternate else {
                    return Err(err);
                };
                if !matches!(err, Error::Status(_)) {
                    return Err(err);
                }
                let id = info.id.clone();
                let info = tokio::task::block_in_place(|| self.player(&id, name, version))?;
                self.download_formats(&info, progress)
            }
        }
    }

    fn download_formats(
        &self,
        info: &VideoInfo,
        progress: Option<&ProgressFn>,
    ) -> Result<AudioData> {
        let mut last = Error::NoAudio(info.id.clone());
        for format in &info.formats {
            match self.fetch(format, progress) {
                Ok(bytes) => {
                    return Ok(AudioData {
                        bytes,
                        container: "m4a".into(),
                        duration_ms: info.duration_ms,
                    });
                }
                Err(err) => last = err,
            }
        }
        Err(last)
    }

    fn fetch(&self, format: &Format, progress: Option<&ProgressFn>) -> Result<Vec<u8>> {
        if let Some(total) = format.content_length
            && total > MAX_BYTES
        {
            return Err(Error::Other("слишком большой файл".into()));
        }
        let page = parse_page(&format.url).ok_or_else(|| Error::Other("неверная ссылка".into()))?;
        let mut bytes = Vec::new();
        loop {
            let start = bytes.len() as u64;
            let end = match format.content_length {
                Some(total) => (start + CHUNK).min(total) - 1,
                None => start + CHUNK - 1,
            };
            let mut chunk = None;
            let mut wait = 2;
            for _ in 0..4 {
                let range = format!("Range: bytes={start}-{end}");
                match winhttp::Connection::open(page.host)
                    .and_then(|c| c.request("GET", page.path_query, Some(&range), &[]))
                {
                    Ok((status, data)) if status == 206 || status == 200 => {
                        chunk = Some(data);
                        break;
                    }
                    Ok((403, _)) => {
                        std::thread::sleep(std::time::Duration::from_secs(wait));
                        wait *= 3;
                    }
                    Ok((status, _)) => return Err(Error::Status(status)),
                    Err(err) => return Err(err),
                }
            }
            let Some(chunk) = chunk else {
                return Err(Error::Status(403));
            };
            if chunk.is_empty() {
                break;
            }
            if bytes.len() as u64 + chunk.len() as u64 > MAX_BYTES {
                return Err(Error::Other("слишком большой файл".into()));
            }
            bytes.extend_from_slice(&chunk);
            if let (Some(report), Some(total)) = (progress, format.content_length) {
                report(((bytes.len() as u64 * 100) / total.max(1)).min(99) as u8);
            }
            if (chunk.len() as u64) < CHUNK
                || format
                    .content_length
                    .is_some_and(|t| bytes.len() as u64 >= t)
            {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(300));
        }
        if let Some(total) = format.content_length
            && bytes.len() as u64 != total
        {
            return Err(Error::Other("YouTube оборвал передачу.".into()));
        }
        if bytes.len() < 12 || &bytes[4..8] != b"ftyp" {
            return Err(Error::Other("YouTube вернул не аудиодорожку.".into()));
        }
        if let Some(report) = progress {
            report(100);
        }
        Ok(bytes)
    }
}

impl Default for Youtube {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_search_response() {
        let data = json!({
            "contents": {"twoColumnSearchResultsRenderer": {"primaryContents": {
                "sectionListRenderer": {"contents": [
                    {"itemSectionRenderer": {"contents": [
                        {"videoRenderer": {
                            "videoId": "BnPSlU0EimI",
                            "title": {"runs": [{"text": "One More Time"}]},
                            "ownerText": {"runs": [{"text": "Daft Punk"}]},
                            "lengthText": {"simpleText": "5:20"}
                        }},
                        {"videoRenderer": {
                            "videoId": "abcd1234efg",
                            "title": {"runs": [{"text": "Live set"}]},
                            "shortBylineText": {"runs": [{"text": "Someone"}]},
                            "lengthText": {"simpleText": "1:02:03"}
                        }}
                    ]}},
                    {"continuationItemRenderer": {}}
                ]}
            }}}
        });
        let hits = parse_search_hits(&data);
        assert_eq!(hits.len(), 2);
        assert_eq!(hits[0].id, "BnPSlU0EimI");
        assert_eq!(hits[0].title, "One More Time");
        assert_eq!(hits[0].author, "Daft Punk");
        assert_eq!(hits[0].duration_s, Some(320));
        assert_eq!(hits[1].author, "Someone");
        assert_eq!(hits[1].duration_s, Some(3723));
    }

    #[test]
    fn parses_duration_text() {
        assert_eq!(parse_duration("5:20"), Some(320));
        assert_eq!(parse_duration("1:02:03"), Some(3723));
        assert_eq!(parse_duration("0:45"), Some(45));
        assert_eq!(parse_duration(""), None);
        assert_eq!(parse_duration("x:y"), None);
    }

    #[test]
    fn video_id_accepts_only_plain_watch_links() {
        for (page, id) in [
            ("https://www.youtube.com/watch?v=BnPSlU0EimI", "BnPSlU0EimI"),
            (
                "https://music.youtube.com/watch?v=BnPSlU0EimI&si=x",
                "BnPSlU0EimI",
            ),
            ("https://youtu.be/BnPSlU0EimI?t=2", "BnPSlU0EimI"),
            ("https://www.youtube.com/shorts/BnPSlU0EimI", "BnPSlU0EimI"),
        ] {
            assert_eq!(video_id(page).as_deref(), Some(id), "{page}");
        }
        for page in [
            "https://www.youtube.com/watch?v=short",
            "https://www.youtube.com/playlist?list=PL123",
            "https://m.youtube.com/watch?v=",
            "https://www.youtube.com.evil.test/watch?v=BnPSlU0EimI",
            "https://youtu.be/BnPSlU0EimI/extra",
            "http://www.youtube.com/watch?v=BnPSlU0EimI",
            "https://user@www.youtube.com/watch?v=BnPSlU0EimI",
            "not a url",
        ] {
            assert_eq!(video_id(page), None, "{page}");
        }
    }

    #[test]
    #[ignore = "live search: InnerTube returns video hits"]
    fn live_youtube_search() {
        tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(async {
                let yt = Youtube::new();
                let hits = yt.search("daft punk one more time").await?;
                assert!(!hits.is_empty());
                for hit in hits.iter().take(5) {
                    println!(
                        "SEARCH_HIT {} | {} | {} | {:?}s",
                        hit.id, hit.author, hit.title, hit.duration_s
                    );
                }
                Ok::<(), Error>(())
            })
            .unwrap();
    }

    #[test]
    #[ignore = "live public video: resolve and download the audio track"]
    fn live_youtube_download() {
        tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(async {
                let yt = Youtube::new();
                let info = yt
                    .resolve("https://www.youtube.com/watch?v=dQw4w9WgXcQ")
                    .await?;
                assert!(!info.title.is_empty() && !info.formats.is_empty());
                println!(
                    "{} by {}: {} mp4a formats, {:?} ms",
                    info.title,
                    info.author,
                    info.formats.len(),
                    info.duration_ms
                );
                let audio = yt.download_audio(&info, None).await?;
                assert!(
                    audio.bytes.len() > 100_000,
                    "too small: {}",
                    audio.bytes.len()
                );
                assert_eq!(&audio.bytes[4..8], b"ftyp");
                let dir = tempfile::tempdir()?;
                let file = dir.path().join("audio.m4a");
                std::fs::write(&file, &audio.bytes)?;
                println!("saved {} bytes to {}", audio.bytes.len(), file.display());
                Ok::<(), Error>(())
            })
            .unwrap();
    }
}
