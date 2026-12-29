//! # Example
//!
//! ```no_run
//! use deezer_dl::Deezer;
//!
//! # async fn run() -> Result<(), deezer_dl::Error> {
//! let dz = Deezer::anonymous()?;
//! let track = dz.track("3135556").await?;
//! println!("{} — {}", track.artist, track.title);
//! # Ok(())
//! # }
//! ```

pub mod error;

use std::path::Path;

pub use error::{Error, Result};

use serde::Deserialize;

const API: &str = "https://api.deezer.com";
const GW: &str = "https://www.deezer.com/ajax/gw-light.php";
const MEDIA: &str = "https://media.deezer.com/v1/get_url";
const USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

#[derive(Debug, Clone)]
pub struct Track {
    pub id: u64,
    pub title: String,
    pub artist: String,
    pub album: Option<String>,
    pub duration_s: u64,
    pub preview_url: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Playlist {
    pub id: u64,
    pub title: String,
    pub tracks: Vec<Track>,
}

#[derive(Debug, Clone)]
pub struct Downloaded {
    pub track: Track,
    pub path: std::path::PathBuf,
    pub container: String,
    pub bytes: u64,
}

#[derive(Deserialize)]
struct GwResponse {
    results: Option<serde_json::Value>,
}

#[derive(Deserialize)]
struct UserData {
    #[serde(rename = "checkForm")]
    check_form: Option<String>,
    #[serde(rename = "USER")]
    user: Option<UserInfo>,
}

#[derive(Deserialize)]
struct UserInfo {
    license_token: Option<String>,
}

pub struct Deezer {
    http: reqwest::Client,
    arl: Option<String>,
}

impl Deezer {
    pub fn anonymous() -> Result<Self> {
        Self::build(None)
    }

    pub fn with_arl(arl: impl Into<String>) -> Result<Self> {
        Self::build(Some(arl.into()))
    }

    fn build(arl: Option<String>) -> Result<Self> {
        let mut headers = reqwest::header::HeaderMap::new();
        headers.insert(
            reqwest::header::USER_AGENT,
            reqwest::header::HeaderValue::from_static(USER_AGENT),
        );
        let mut builder = reqwest::Client::builder()
            .default_headers(headers)
            .cookie_store(true)
            .redirect(reqwest::redirect::Policy::limited(10))
            .timeout(std::time::Duration::from_secs(45));
        if let Some(arl) = &arl {
            let cookie = format!("arl={arl}; Domain=.deezer.com");
            builder = builder.cookie_store(true);
            let jar = reqwest::cookie::Jar::default();
            jar.add_cookie_str(
                &cookie,
                &reqwest::Url::parse("https://www.deezer.com").unwrap(),
            );
            builder = builder.cookie_provider(std::sync::Arc::new(jar));
        }
        let http = builder.build()?;
        Ok(Self { http, arl })
    }

    fn authed(&self) -> bool {
        self.arl.is_some()
    }

    async fn get_json(&self, url: &str) -> Result<serde_json::Value> {
        let resp = self.http.get(url).send().await?;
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

    async fn session(&self) -> Result<(String, Option<String>)> {
        let url = format!("{GW}?method=deezer.getUserData&input=3&api_version=1.0&api_token=null");
        let resp = self.http.get(&url).send().await?;
        let status = resp.status();
        let body = resp.text().await?;
        if !status.is_success() {
            return Err(Error::Status {
                url,
                status,
                body: body.chars().take(200).collect(),
            });
        }
        let data: GwResponse = serde_json::from_str(&body)?;
        let results = data
            .results
            .ok_or_else(|| Error::Other("no results".into()))?;
        let user: UserData = serde_json::from_value(results)?;
        let csrf = user
            .check_form
            .ok_or_else(|| Error::Other("no CSRF token".into()))?;
        let license = user
            .user
            .and_then(|u| u.license_token)
            .filter(|s| !s.is_empty());
        Ok((csrf, license))
    }

    pub async fn track(&self, id: &str) -> Result<Track> {
        let url = format!("{API}/track/{id}");
        let data = self.get_json(&url).await?;
        if data.get("error").is_some() {
            return Err(Error::NotFound(format!("track id {id}")));
        }
        let title = data["title"]
            .as_str()
            .unwrap_or_default()
            .trim()
            .to_string();
        let artist = data["artist"]["name"]
            .as_str()
            .unwrap_or_default()
            .trim()
            .to_string();
        if title.is_empty() || artist.is_empty() {
            return Err(Error::NotFound(format!("track id {id}")));
        }
        Ok(Track {
            id: data["id"].as_u64().unwrap_or_default(),
            title,
            artist,
            album: data["album"]["title"].as_str().map(str::to_owned),
            duration_s: data["duration"].as_u64().unwrap_or_default(),
            preview_url: data["preview"].as_str().map(str::to_owned),
        })
    }

    pub async fn playlist(&self, id: &str) -> Result<Playlist> {
        let url = format!("{API}/playlist/{id}?limit=500");
        let data = self.get_json(&url).await?;
        if data.get("error").is_some() {
            return Err(Error::NotFound(format!("playlist id {id}")));
        }
        let title = data["title"]
            .as_str()
            .unwrap_or_default()
            .trim()
            .to_string();
        let tracks = data["tracks"]["data"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|t| {
                let id = t["id"].as_u64()?;
                Some(Track {
                    id,
                    title: t["title"].as_str()?.trim().to_string(),
                    artist: t["artist"]["name"].as_str()?.trim().to_string(),
                    album: t["album"]["title"].as_str().map(str::to_owned),
                    duration_s: t["duration"].as_u64().unwrap_or_default(),
                    preview_url: t["preview"].as_str().map(str::to_owned),
                })
            })
            .collect();
        Ok(Playlist {
            id: data["id"].as_u64().unwrap_or_default(),
            title,
            tracks,
        })
    }

    pub async fn album(&self, id: &str) -> Result<Playlist> {
        let url = format!("{API}/album/{id}/tracks?limit=500");
        let data = self.get_json(&url).await?;
        let tracks = data["data"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|t| {
                let id = t["id"].as_u64()?;
                Some(Track {
                    id,
                    title: t["title"].as_str()?.trim().to_string(),
                    artist: t["artist"]["name"].as_str()?.trim().to_string(),
                    album: t["album"]["title"].as_str().map(str::to_owned),
                    duration_s: t["duration"].as_u64().unwrap_or_default(),
                    preview_url: t["preview"].as_str().map(str::to_owned),
                })
            })
            .collect();
        let title_url = format!("{API}/album/{id}");
        let meta = self.get_json(&title_url).await?;
        let title = meta["title"]
            .as_str()
            .unwrap_or_default()
            .trim()
            .to_string();
        Ok(Playlist {
            id: data["id"].as_u64().unwrap_or_default(),
            title,
            tracks,
        })
    }

    pub async fn search(&self, query: &str) -> Result<Vec<Track>> {
        let url = format!("{API}/search/track?q={}&limit=20", url_encode(query));
        let data = self.get_json(&url).await?;
        let tracks = data["data"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|t| {
                let id = t["id"].as_u64()?;
                Some(Track {
                    id,
                    title: t["title"].as_str()?.trim().to_string(),
                    artist: t["artist"]["name"].as_str()?.trim().to_string(),
                    album: t["album"]["title"].as_str().map(str::to_owned),
                    duration_s: t["duration"].as_u64().unwrap_or_default(),
                    preview_url: t["preview"].as_str().map(str::to_owned),
                })
            })
            .collect();
        Ok(tracks)
    }

    pub async fn resolve(&self, url: &str) -> Result<Resource> {
        if let Some(id) = parse_track_url(url) {
            return Ok(Resource::Track(self.track(&id).await?));
        }
        if let Some(id) = parse_playlist_url(url) {
            return Ok(Resource::Playlist(self.playlist(&id).await?));
        }
        if let Some(id) = parse_album_url(url) {
            return Ok(Resource::Playlist(self.album(&id).await?));
        }
        Err(Error::NotFound(url.to_string()))
    }

    pub async fn download(&self, track: &Track, out_dir: &Path) -> Result<Downloaded> {
        if !self.authed() {
            return self.download_via_youtube(track, out_dir).await;
        }
        let (csrf, license) = self.session().await?;
        let license = license.ok_or(Error::AccountRequired)?;
        let token = self.song_get_data(&csrf, track.id).await?;
        let url = self.get_url(&license, &token).await?;
        let enc = self.stream_to_bytes(&url).await?;
        let key = decrypt_key(track.id);
        let plain = crate::decrypt::decrypt(&enc, &key)?;
        let path = out_dir.join(format!(
            "{} - {}.mp3",
            sanitize(&track.artist),
            sanitize(&track.title)
        ));
        let bytes = plain.len() as u64;
        std::fs::write(&path, &plain)?;
        Ok(Downloaded {
            track: track.clone(),
            path,
            container: "mp3".into(),
            bytes,
        })
    }

    async fn download_via_youtube(&self, track: &Track, out_dir: &Path) -> Result<Downloaded> {
        match self.download_via_soundcloud(track, out_dir).await {
            Ok(done) => Ok(done),
            Err(_) => self.download_via_youtube_only(track, out_dir).await,
        }
    }

    async fn download_via_soundcloud(&self, track: &Track, out_dir: &Path) -> Result<Downloaded> {
        let sc = soundcloud_dl::SoundCloud::new()
            .await
            .map_err(|e| Error::Other(format!("soundcloud init: {e}")))?;
        let query = format!("{} {}", track.artist, track.title);
        let hits = sc
            .search(&query, 10)
            .await
            .map_err(|e| Error::Other(format!("soundcloud search: {e}")))?;
        let expected_ms = track.duration_s * 1000;
        let hit = hits
            .iter()
            .filter(|t| {
                !matches!(t.policy.as_str(), "BLOCK" | "SNIP")
                    && t.media.is_some()
                    && (expected_ms == 0 || t.duration.abs_diff(expected_ms) <= 3000)
            })
            .filter_map(|t| {
                let uploader = t
                    .user
                    .as_ref()
                    .map(|u| u.username.as_str())
                    .unwrap_or_default();
                let score = score_candidate(&track.artist, &track.title, uploader, &t.title);
                (score >= 2).then_some((score, t))
            })
            .max_by_key(|(score, _)| *score)
            .map(|(_, t)| t)
            .ok_or_else(|| Error::NoStream(format!("no soundcloud match for {query}")))?;
        let opts = soundcloud_dl::DownloadOptions::default();
        let done = sc
            .download(hit, out_dir, &opts)
            .await
            .map_err(|e| Error::Other(format!("soundcloud download: {e}")))?;
        Ok(Downloaded {
            track: track.clone(),
            path: done.path,
            container: done.container,
            bytes: done.bytes,
        })
    }

    async fn download_via_youtube_only(&self, track: &Track, out_dir: &Path) -> Result<Downloaded> {
        let yt = youtube_dl::Youtube::new();
        let query = format!("{} {}", track.artist, track.title);
        let hits = yt
            .search(&query)
            .await
            .map_err(|e| Error::Other(format!("youtube search: {e}")))?;
        let hit = hits
            .iter()
            .filter(|h| {
                h.duration_s
                    .is_some_and(|d| d.abs_diff(track.duration_s) <= 3)
            })
            .filter_map(|h| {
                let score = score_candidate(&track.artist, &track.title, &h.author, &h.title);
                (score >= 2).then_some((score, h))
            })
            .max_by_key(|(score, _)| *score)
            .map(|(_, h)| h)
            .ok_or_else(|| Error::NoStream(format!("no youtube match for {query}")))?;
        let watch = format!("https://www.youtube.com/watch?v={}", hit.id);
        let info = yt
            .resolve(&watch)
            .await
            .map_err(|e| Error::Other(format!("youtube resolve: {e}")))?;
        let audio = yt
            .download_audio(&info, None)
            .await
            .map_err(|e| Error::Other(format!("youtube download: {e}")))?;
        let path = out_dir.join(format!(
            "{} - {}.{}",
            sanitize(&track.artist),
            sanitize(&track.title),
            audio.container
        ));
        if let Some(parent) = path.parent() {
            tokio::fs::create_dir_all(parent).await?;
        }
        let bytes = audio.bytes.len() as u64;
        tokio::fs::write(&path, &audio.bytes).await?;
        Ok(Downloaded {
            track: track.clone(),
            path,
            container: audio.container,
            bytes,
        })
    }

    async fn song_get_data(&self, csrf: &str, track_id: u64) -> Result<String> {
        let url = format!(
            "{GW}?method=song.getData&input=3&api_version=1.0&api_token={}",
            url_encode(csrf)
        );
        let body = serde_json::json!({"sng_id": track_id.to_string()});
        let data: serde_json::Value = self
            .http
            .post(&url)
            .json(&body)
            .send()
            .await?
            .json()
            .await?;
        if let Some(err) = data
            .get("error")
            .and_then(|e| e.as_str())
            .filter(|s| !s.is_empty())
        {
            return Err(Error::Other(format!("song.getData: {err}")));
        }
        let token = data["results"]["TRACK_TOKEN"]
            .as_str()
            .ok_or_else(|| Error::NoStream(format!("track {track_id}")))?;
        Ok(token.to_string())
    }

    async fn get_url(&self, license: &str, track_token: &str) -> Result<String> {
        let body = serde_json::json!({
            "license_token": license,
            "media": [{"type": "FULL", "formats": [{"cipher": {"type": "BF_CBC_STRIPE"}, "format": "MP3_128"}]}],
            "track_tokens": [track_token],
        });
        let data: serde_json::Value = self
            .http
            .post(MEDIA)
            .json(&body)
            .send()
            .await?
            .json()
            .await?;
        if let Some(errs) = data
            .get("errors")
            .and_then(|e| e.as_array())
            .filter(|a| !a.is_empty())
        {
            let msg = errs[0]["message"].as_str().unwrap_or("unknown");
            return Err(Error::Other(format!("get_url: {msg}")));
        }
        let url = data["data"][0]["media"][0]["sources"][0]["url"]
            .as_str()
            .ok_or_else(|| Error::NoStream("no media source".into()))?;
        Ok(url.to_string())
    }

    pub async fn download_preview(&self, track: &Track, out_dir: &Path) -> Result<Downloaded> {
        let Some(url) = track.preview_url.clone() else {
            return Err(Error::NoStream(format!(
                "track {} has no preview",
                track.id
            )));
        };
        let path = out_dir.join(format!(
            "{} - {} (preview).mp3",
            sanitize(&track.artist),
            sanitize(&track.title)
        ));
        let bytes = self.stream_to_file(&url, &path).await?;
        Ok(Downloaded {
            track: track.clone(),
            path,
            container: "mp3".into(),
            bytes,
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
        while let Some(chunk) = futures_util::StreamExt::next(&mut stream).await {
            let chunk = chunk?;
            tokio::io::AsyncWriteExt::write_all(&mut file, &chunk).await?;
            total += chunk.len() as u64;
        }
        Ok(total)
    }

    async fn stream_to_bytes(&self, url: &str) -> Result<Vec<u8>> {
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
        let bytes = resp.bytes().await?;
        Ok(bytes.to_vec())
    }
}

#[derive(Debug, Clone)]
pub enum Resource {
    Track(Track),
    Playlist(Playlist),
}

pub fn parse_track_url(input: &str) -> Option<String> {
    let input = input.trim().trim_end_matches('/');
    let rest = input
        .strip_prefix("https://www.deezer.com/track/")
        .or_else(|| input.strip_prefix("https://deezer.com/track/"))?;
    let id: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    (!id.is_empty()).then_some(id)
}

pub fn parse_playlist_url(input: &str) -> Option<String> {
    let input = input.trim().trim_end_matches('/');
    let rest = input
        .strip_prefix("https://www.deezer.com/playlist/")
        .or_else(|| input.strip_prefix("https://deezer.com/playlist/"))?;
    let id: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    (!id.is_empty()).then_some(id)
}

pub fn parse_album_url(input: &str) -> Option<String> {
    let input = input.trim().trim_end_matches('/');
    let rest = input
        .strip_prefix("https://www.deezer.com/album/")
        .or_else(|| input.strip_prefix("https://deezer.com/album/"))?;
    let id: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    (!id.is_empty()).then_some(id)
}

pub fn sanitize(name: &str) -> String {
    let mut out: String = name
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => ' ',
            c if c.is_control() => ' ',
            c => c,
        })
        .collect();
    while out.contains("  ") {
        out = out.replace("  ", " ");
    }
    let mut out = out.trim().trim_matches('.').to_string();
    if out.is_empty() {
        out = "track".to_string();
    }
    let max = 160;
    if out.len() > max {
        out.truncate(max);
    }
    out.trim_end_matches([' ', '.']).to_string()
}

fn decrypt_key(track_id: u64) -> Vec<u8> {
    let digest = format!("{:x}", md5::compute(track_id.to_string().as_bytes()));
    let bytes = digest.as_bytes();
    const SALT: &[u8] = b"g4el58wc0zvf9na1";
    let mut key = Vec::with_capacity(16);
    for i in 0..16 {
        key.push(bytes[i] ^ bytes[i + 16] ^ SALT[i]);
    }
    key
}

fn score_candidate(
    query_artist: &str,
    query_title: &str,
    cand_uploader: &str,
    cand_title: &str,
) -> i32 {
    let q_title = base_title(query_title);
    let c_title = base_title(cand_title);
    if q_title.is_empty() || c_title.is_empty() {
        return i32::MIN;
    }
    let mut score = 0i32;
    if c_title == q_title {
        score += 3;
    } else if c_title.contains(&q_title) || q_title.contains(&c_title) {
        score += 2;
    } else {
        return i32::MIN;
    }
    let q_artist = normalize(query_artist);
    let c_uploader = normalize(cand_uploader);
    let c_full = normalize(cand_title);
    if !q_artist.is_empty()
        && (c_uploader.contains(&q_artist)
            || q_artist.contains(&c_uploader) && !c_uploader.is_empty()
            || c_full.contains(&q_artist))
    {
        score += 2;
    }
    const VERSION_WORDS: &[&str] = &[
        "remix",
        "bootleg",
        "edit",
        "cover",
        "live",
        "sped up",
        "slowed",
        "nightcore",
        "remaster",
        "remastered",
        "karaoke",
        "instrumental",
        "acoustic",
        "rework",
        "flip",
        "mashup",
    ];
    for word in VERSION_WORDS {
        if c_full.contains(word) && !normalize(query_title).contains(word) {
            score -= 4;
        }
    }
    score
}

fn base_title(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut depth = 0u32;
    for c in s.chars() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth = depth.saturating_sub(1),
            c if depth == 0 => out.push(c),
            _ => {}
        }
    }
    normalize(&out)
}

fn normalize(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut space = false;
    for c in s.chars().flat_map(char::to_lowercase) {
        if c.is_alphanumeric() {
            if space && !out.is_empty() {
                out.push(' ');
            }
            space = false;
            out.push(c);
        } else {
            space = true;
        }
    }
    out
}

fn url_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => {
                out.push('%');
                out.push_str(&format!("{b:02X}"));
            }
        }
    }
    out
}

pub mod decrypt;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_track_url() {
        assert_eq!(
            parse_track_url("https://www.deezer.com/track/3135556"),
            Some("3135556".into())
        );
        assert_eq!(
            parse_track_url("https://deezer.com/track/3135556"),
            Some("3135556".into())
        );
        assert_eq!(parse_track_url("https://www.deezer.com/track/"), None);
        assert_eq!(parse_track_url("https://www.deezer.com/album/1"), None);
    }

    #[test]
    fn parses_playlist_and_album() {
        assert_eq!(
            parse_playlist_url("https://www.deezer.com/playlist/3155776842"),
            Some("3155776842".into())
        );
        assert_eq!(
            parse_album_url("https://www.deezer.com/album/697194953"),
            Some("697194953".into())
        );
    }

    #[test]
    fn scoring_rejects_remixes_and_accepts_originals() {
        let good = score_candidate(
            "Daft Punk",
            "One More Time",
            "Daft Punk",
            "Daft Punk - One More Time (Official Video)",
        );
        assert!(good >= 4, "{good}");
        let remix = score_candidate(
            "Daft Punk",
            "Harder, Better, Faster, Stronger",
            "Far Out",
            "Daft Punk - Harder, Better, Faster, Stronger (Far Out Remix)",
        );
        assert!(remix < 2, "{remix}");
        let wanted = score_candidate(
            "Daft Punk",
            "Harder Better Faster Stronger (Far Out Remix)",
            "Far Out",
            "Daft Punk - Harder, Better, Faster, Stronger (Far Out Remix)",
        );
        assert!(wanted >= 2, "{wanted}");
        let other = score_candidate("A", "Song", "B", "Another thing entirely");
        assert_eq!(other, i32::MIN);
    }

    #[test]
    fn sanitize_strips_windows_unsafe() {
        assert_eq!(sanitize(r#"a<>:"/\|?*b"#), "a b");
    }

    #[test]
    fn key_derivation_is_deterministic() {
        let a = decrypt_key(3135556);
        let b = decrypt_key(3135556);
        assert_eq!(a, b);
        assert_eq!(a.len(), 16);
    }
}
