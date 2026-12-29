use std::path::Path;

use futures_util::StreamExt;
use reqwest::header::{AUTHORIZATION, HeaderMap, HeaderValue, USER_AGENT};
use serde::de::DeserializeOwned;
use serde_json::Value;
use tokio::io::AsyncWriteExt;

use crate::StreamUrl;
use crate::error::{Error, Result};
use crate::model::{DownloadInfoEntry, Resource, TrackInfo};

const API: &str = "https://api.music.yandex.net";
const USER_AGENT_STR: &str = "Yandex-Music-API/4.1.0 (Windows NT 10.0; Win64; x64)";

const SIGN_SALT: &str = "XGRlBW9FXlekgbPrRHuSiA";

const OAUTH_CLIENT_ID: &str = "23cabbbdc6cd418abb4b39c32c41195d";
const OAUTH_CLIENT_SECRET: &str = "53bc75238f0c4d08a118e51fe9203300";

pub struct YandexMusic {
    http: reqwest::Client,
    token: Option<String>,
}

impl YandexMusic {
    pub fn anonymous() -> Self {
        Self::build(None)
    }

    pub fn with_token(token: impl Into<String>) -> Self {
        Self::build(Some(token.into()))
    }

    fn build(token: Option<String>) -> Self {
        let mut headers = HeaderMap::new();
        headers.insert(USER_AGENT, HeaderValue::from_static(USER_AGENT_STR));
        let http = reqwest::Client::builder()
            .default_headers(headers)
            .redirect(reqwest::redirect::Policy::limited(10))
            .build()
            .expect("reqwest client");
        Self { http, token }
    }

    fn auth_headers(&self) -> HeaderMap {
        let mut headers = HeaderMap::new();
        if let Some(t) = &self.token
            && let Ok(v) = HeaderValue::from_str(&format!("OAuth {t}"))
        {
            headers.insert(AUTHORIZATION, v);
        }
        headers
    }

    pub async fn login(username: &str, password: &str) -> Result<Self> {
        let http = reqwest::Client::new();
        let body = format!(
            "grant_type=password&client_id={OAUTH_CLIENT_ID}&client_secret={OAUTH_CLIENT_SECRET}&username={}&password={}",
            url_encode(username),
            url_encode(password)
        );
        let resp = http
            .post("https://oauth.yandex.ru/token")
            .header(USER_AGENT, USER_AGENT_STR)
            .header("Content-Type", "application/x-www-form-urlencoded")
            .body(body)
            .send()
            .await?;
        let status = resp.status();
        let body: Value = resp.json().await?;
        if !status.is_success() {
            let msg = body
                .get("error_description")
                .or_else(|| body.get("error"))
                .and_then(|v| v.as_str())
                .unwrap_or("login failed");
            return Err(Error::Other(format!("oauth: {msg}")));
        }
        let token = body
            .get("access_token")
            .and_then(|v| v.as_str())
            .ok_or_else(|| Error::Other("oauth: no access_token in response".into()))?;
        Ok(Self::with_token(token))
    }

    async fn get_json<T: DeserializeOwned>(&self, url: &str) -> Result<T> {
        let resp = self
            .http
            .get(url)
            .headers(self.auth_headers())
            .send()
            .await?;
        let status = resp.status();
        let body = resp.text().await?;
        if !status.is_success() {
            return Err(Error::Status {
                url: url.to_string(),
                status,
                body: body.chars().take(200).collect(),
            });
        }
        Ok(serde_json::from_str(&body)?)
    }

    pub async fn track(&self, id: &str) -> Result<TrackInfo> {
        let url = format!("{API}/tracks/{id}");
        let value: Value = self.get_json(&url).await?;
        let track = value
            .pointer("/result/0")
            .cloned()
            .ok_or_else(|| Error::NotFound(url))?;
        let track: TrackInfo = serde_json::from_value(track)?;
        if track.id.is_empty() {
            return Err(Error::NotFound(format!("track id {id}")));
        }
        Ok(track)
    }

    pub async fn search_albums(&self, query: &str) -> Result<Vec<crate::model::AlbumRef>> {
        let url = format!(
            "{API}/search?text={}&type=album&page=0&nocorrect=false",
            url_encode(query)
        );
        let value: Value = self.get_json(&url).await?;
        let mut out = Vec::new();
        let push = |v: &Value| {
            let id = v.get("id").and_then(|i| i.as_u64())?;
            let title = v.get("title").and_then(|t| t.as_str())?.to_string();
            Some(crate::model::AlbumRef { id, title })
        };
        if let Some(best) = value.pointer("/result/best/result")
            && let Some(a) = push(best)
        {
            out.push(a);
        }
        if let Some(list) = value
            .pointer("/result/albums/results")
            .and_then(|r| r.as_array())
        {
            for v in list {
                if let Some(a) = push(v)
                    && !out.iter().any(|x| x.id == a.id)
                {
                    out.push(a);
                }
            }
        }
        Ok(out)
    }

    pub async fn resolve(&self, input: &str) -> Result<Resource> {
        if let Some(id) = parse_track_url(input) {
            let track = self.track(&id).await?;
            return Ok(Resource::Track(track));
        }
        if let Some(id) = parse_album_url(input) {
            return self.album(id).await;
        }
        if input.chars().all(|c| c.is_ascii_digit()) && !input.is_empty() {
            let track = self.track(input).await?;
            return Ok(Resource::Track(track));
        }
        Err(Error::NotFound(input.to_string()))
    }

    pub async fn album(&self, id: u64) -> Result<Resource> {
        let url = format!("{API}/albums/{id}/with-tracks");
        let value: Value = self.get_json(&url).await?;
        let result = value
            .get("result")
            .cloned()
            .ok_or_else(|| Error::NotFound(url.clone()))?;
        let title = result
            .get("title")
            .and_then(|v| v.as_str())
            .unwrap_or("album")
            .to_string();
        let volumes = result
            .get("volumes")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();
        let mut tracks = Vec::new();
        for vol in volumes {
            for t in vol.as_array().into_iter().flatten() {
                if let Ok(track) = serde_json::from_value::<TrackInfo>(t.clone())
                    && !track.id.is_empty()
                {
                    tracks.push(track);
                }
            }
        }
        Ok(Resource::Album { id, title, tracks })
    }

    pub async fn download_info(&self, track_id: &str) -> Result<Vec<DownloadInfoEntry>> {
        let url = format!("{API}/tracks/{track_id}/download-info");
        let value: Value = self.get_json(&url).await?;
        let entries = value
            .get("result")
            .and_then(|r| r.as_array())
            .cloned()
            .unwrap_or_default();
        let mut list = Vec::new();
        for e in entries {
            if let Ok(entry) = serde_json::from_value::<DownloadInfoEntry>(e) {
                list.push(entry);
            }
        }
        Ok(list)
    }

    fn best_entry(entries: &[DownloadInfoEntry]) -> Option<&DownloadInfoEntry> {
        entries
            .iter()
            .filter(|e| !e.preview)
            .max_by_key(|e| e.bitrate_in_kbps)
            .or_else(|| entries.iter().max_by_key(|e| e.bitrate_in_kbps))
    }

    fn best_mp3_entry(entries: &[DownloadInfoEntry]) -> Option<&DownloadInfoEntry> {
        let mp3 = |e: &&DownloadInfoEntry| e.codec.eq_ignore_ascii_case("mp3");
        entries
            .iter()
            .filter(|e| mp3(e) && !e.preview)
            .max_by_key(|e| e.bitrate_in_kbps)
            .or_else(|| entries.iter().filter(mp3).max_by_key(|e| e.bitrate_in_kbps))
            .or_else(|| Self::best_entry(entries))
    }

    async fn signed_url(&self, entry: &DownloadInfoEntry) -> Result<String> {
        if entry.direct && !entry.url.is_empty() {
            return Ok(entry.url.clone());
        }
        if entry.download_info_url.is_empty() {
            return Err(Error::NoStream("entry has no download_info_url".into()));
        }
        let resp = self.http.get(&entry.download_info_url).send().await?;
        if !resp.status().is_success() {
            return Err(Error::Status {
                url: entry.download_info_url.clone(),
                status: resp.status(),
                body: String::new(),
            });
        }
        let xml = resp.text().await?;
        let (host, path, ts, s) = parse_download_info_xml(&xml)?;
        let sign_input = format!("{SIGN_SALT}{}{s}", &path[1..]);
        let sign = format!("{:x}", md5::compute(sign_input.as_bytes()));
        let url = format!("https://{host}/get-mp3/{sign}/{ts}{path}");
        Ok(url)
    }

    pub async fn stream_url(&self, track_id: &str) -> Result<StreamUrl> {
        let entries = self.download_info(track_id).await?;
        let entry = Self::best_mp3_entry(&entries)
            .ok_or_else(|| Error::NoStream(format!("track {track_id}")))?;
        let url = self.signed_url(entry).await?;
        Ok(StreamUrl {
            url,
            preview: entry.preview,
            bitrate_kbps: entry.bitrate_in_kbps,
        })
    }

    pub async fn download(&self, track: &TrackInfo, out_dir: &Path) -> Result<crate::Downloaded> {
        if !track.available {
            return Err(Error::NoStream(format!("track {} unavailable", track.id)));
        }
        let entries = self.download_info(&track.id).await?;
        let entry = Self::best_entry(&entries)
            .ok_or_else(|| Error::NoStream(format!("track {}", track.id)))?;
        let url = self.signed_url(entry).await?;
        let stem = crate::model::track_stem(track);
        let ext = match entry.codec.as_str() {
            "mp3" => "mp3",
            "aac" => "m4a",
            _ => "mp3",
        };
        let path = out_dir.join(format!("{stem}.{ext}"));
        let bytes = self.stream_to_file(&url, &path).await?;
        Ok(crate::Downloaded {
            track: track.clone(),
            path,
            container: ext.to_string(),
            bytes,
            duration_ms: track.duration_ms,
            preview: entry.preview,
        })
    }

    async fn stream_to_file(&self, url: &str, path: &Path) -> Result<u64> {
        if let Some(parent) = path.parent() {
            tokio::fs::create_dir_all(parent).await?;
        }
        let resp = self.http.get(url).send().await?;
        let status = resp.status();
        if !status.is_success() {
            let body = resp.text().await.unwrap_or_default();
            return Err(Error::Status {
                url: url.to_string(),
                status,
                body: body.chars().take(200).collect(),
            });
        }
        let mut file = tokio::fs::File::create(path).await?;
        let mut stream = resp.bytes_stream();
        let mut total = 0u64;
        while let Some(chunk) = stream.next().await {
            let chunk = chunk?;
            file.write_all(&chunk).await?;
            total += chunk.len() as u64;
        }
        file.flush().await?;
        Ok(total)
    }

    pub async fn check_token(&self) -> Result<String> {
        let url = format!("{API}/account/status");
        let value: Value = self.get_json(&url).await?;
        let login = value
            .pointer("/result/account/login")
            .and_then(|v| v.as_str())
            .unwrap_or("unknown")
            .to_string();
        Ok(login)
    }

    pub fn token(&self) -> &str {
        self.token.as_deref().unwrap_or("")
    }
}

fn url_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            _ => {
                out.push('%');
                out.push_str(&format!("{b:02X}"));
            }
        }
    }
    out
}

pub fn parse_track_url(input: &str) -> Option<String> {
    let input = input.trim().trim_end_matches('/');
    let re = [
        "music.yandex.ru/track/",
        "music.yandex.ru/album/",
        "music.yandex.com/track/",
        "music.yandex.com/album/",
    ];
    for marker in re {
        if let Some(idx) = input.find(marker) {
            let rest = &input[idx + marker.len()..];
            if marker.ends_with("track/") {
                let id: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
                if !id.is_empty() {
                    return Some(id);
                }
            } else {
                if let Some(t_idx) = rest.find("/track/") {
                    let id: String = rest[t_idx + 7..]
                        .chars()
                        .take_while(|c| c.is_ascii_digit())
                        .collect();
                    if !id.is_empty() {
                        return Some(id);
                    }
                }
            }
        }
    }
    None
}

pub fn parse_album_url(input: &str) -> Option<u64> {
    let input = input.trim().trim_end_matches('/');
    for marker in ["music.yandex.ru/album/", "music.yandex.com/album/"] {
        if let Some(idx) = input.find(marker) {
            let rest = &input[idx + marker.len()..];
            if rest.contains("/track/") {
                continue; // it's a track URL
            }
            let id: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
            if let Ok(id) = id.parse() {
                return Some(id);
            }
        }
    }
    None
}

fn parse_download_info_xml(xml: &str) -> Result<(String, String, String, String)> {
    fn tag(xml: &str, name: &str) -> Result<String> {
        let open = format!("<{name}>");
        let close = format!("</{name}>");
        let start = xml
            .find(&open)
            .ok_or_else(|| Error::Sign(format!("missing <{name}>")))?
            + open.len();
        let end = xml[start..]
            .find(&close)
            .ok_or_else(|| Error::Sign(format!("unclosed <{name}>")))?
            + start;
        Ok(xml[start..end].to_string())
    }
    let host = tag(xml, "host")?;
    let path = tag(xml, "path")?;
    let ts = tag(xml, "ts")?;
    let s = tag(xml, "s")?;
    Ok((host, path, ts, s))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_track_url() {
        assert_eq!(
            parse_track_url("https://music.yandex.ru/track/100878385"),
            Some("100878385".into())
        );
        assert_eq!(
            parse_track_url("https://music.yandex.ru/album/123/track/456"),
            Some("456".into())
        );
        assert_eq!(parse_track_url("https://music.yandex.ru/track/"), None);
    }

    #[test]
    fn parses_album_url() {
        assert_eq!(
            parse_album_url("https://music.yandex.ru/album/123"),
            Some(123)
        );
        assert_eq!(
            parse_album_url("https://music.yandex.ru/album/123/track/456"),
            None
        );
    }

    #[test]
    fn parses_download_info_xml() {
        let xml = r#"<download-info><host>api.music.yandex.net</host><path>/abc</path><ts>1a2b3c</ts><s>sig</s></download-info>"#;
        let (h, p, t, s) = parse_download_info_xml(xml).unwrap();
        assert_eq!(h, "api.music.yandex.net");
        assert_eq!(p, "/abc");
        assert_eq!(t, "1a2b3c");
        assert_eq!(s, "sig");
    }

    #[test]
    fn best_mp3_entry_prefers_mp3_over_lossless() {
        let mk = |codec: &str, kbps: u32, preview: bool| DownloadInfoEntry {
            codec: codec.into(),
            bitrate_in_kbps: kbps,
            preview,
            direct: false,
            download_info_url: String::new(),
            url: String::new(),
        };
        let entries = vec![
            mk("flac", 1411, false),
            mk("mp3", 320, false),
            mk("mp3", 128, false),
        ];
        let picked = YandexMusic::best_mp3_entry(&entries).unwrap();
        assert_eq!(picked.codec, "mp3");
        assert_eq!(picked.bitrate_in_kbps, 320);
    }
}
