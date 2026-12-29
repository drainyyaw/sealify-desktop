//! # Example
//!
//! ```no_run
//! use vk_music::VkMusic;
//!
//! # async fn run() -> Result<(), vk_music::Error> {
//! let vk = VkMusic::login("user@example.com", "password").await?;
//! let tracks = vk.search("daft punk").await?;
//! println!("{} results", tracks.len());
//! # Ok(())
//! # }
//! ```

pub mod error;

use std::path::Path;

pub use error::{Error, Result};

const OAUTH: &str = "https://oauth.vk.com/token";
const API: &str = "https://api.vk.com/method";
const API_VERSION: &str = "5.131";
const USER_AGENT: &str = "VKAndroidApp/7.0-12345 (Android 13; SDK 33; arm64-v8a)";

const CLIENT_ID: &str = "2274003";
const CLIENT_SECRET: &str = "hHbZxrka2uZ6jB1inYsH";
const SCOPE: &str = "audio,offline";

#[derive(Debug, Clone)]
pub struct Audio {
    pub id: i64,
    pub owner_id: i64,
    pub artist: String,
    pub title: String,
    pub duration_s: u64,
    pub url: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Playlist {
    pub id: i64,
    pub owner_id: i64,
    pub title: String,
    pub audios: Vec<Audio>,
}

#[derive(Debug, Clone)]
pub struct Downloaded {
    pub audio: Audio,
    pub path: std::path::PathBuf,
    pub container: String,
    pub bytes: u64,
}

pub struct VkMusic {
    http: reqwest::Client,
    token: String,
}

impl VkMusic {
    fn http_client() -> Result<reqwest::Client> {
        let mut headers = reqwest::header::HeaderMap::new();
        headers.insert(
            reqwest::header::USER_AGENT,
            reqwest::header::HeaderValue::from_static(USER_AGENT),
        );
        Ok(reqwest::Client::builder()
            .default_headers(headers)
            .redirect(reqwest::redirect::Policy::limited(10))
            .timeout(std::time::Duration::from_secs(45))
            .build()?)
    }

    pub fn with_token(token: impl Into<String>) -> Result<Self> {
        Ok(Self {
            http: Self::http_client()?,
            token: token.into(),
        })
    }

    pub async fn login(username: &str, password: &str) -> Result<Self> {
        Self::login_inner(username, password, None).await
    }

    pub async fn login_2fa(username: &str, password: &str, code: &str) -> Result<Self> {
        Self::login_inner(username, password, Some(code)).await
    }

    async fn login_inner(username: &str, password: &str, code: Option<&str>) -> Result<Self> {
        let http = Self::http_client()?;
        let mut url = format!(
            "{OAUTH}?grant_type=password&client_id={CLIENT_ID}&client_secret={CLIENT_SECRET}\
             &username={}&password={}&scope={}&v={API_VERSION}&2fa_supported=1",
            url_encode(username),
            url_encode(password),
            url_encode(SCOPE),
        );
        if let Some(code) = code {
            url.push_str(&format!("&code={}", url_encode(code)));
        }
        let resp = http.get(&url).send().await?;
        let status = resp.status();
        let body = resp.text().await?;
        let data: serde_json::Value = serde_json::from_str(&body).map_err(|_| Error::Status {
            url: url.clone(),
            status,
            body: body.chars().take(200).collect(),
        })?;
        if let Some(token) = data["access_token"].as_str() {
            return Ok(Self {
                http,
                token: token.to_string(),
            });
        }
        let err = data["error"].as_str().unwrap_or("unknown");
        let descr = data["error_description"].as_str().unwrap_or(err);
        if err == "need_validation" || data["validation_type"].is_string() {
            return Err(Error::TwoFactorRequired {
                validation_type: data["validation_type"]
                    .as_str()
                    .unwrap_or("2fa")
                    .to_string(),
                phone_mask: data["phone_mask"].as_str().map(str::to_owned),
            });
        }
        Err(Error::AuthFailed(descr.to_string()))
    }

    async fn call(&self, method: &str, params: &[(&str, String)]) -> Result<serde_json::Value> {
        let mut url = format!(
            "{API}/{method}?access_token={}&v={API_VERSION}",
            url_encode(&self.token)
        );
        for (k, v) in params {
            url.push_str(&format!("&{k}={}", url_encode(v)));
        }
        let resp = self.http.get(&url).send().await?;
        let status = resp.status();
        let body = resp.text().await?;
        if !status.is_success() {
            return Err(Error::Status {
                url: format!("{API}/{method}"),
                status,
                body: body.chars().take(200).collect(),
            });
        }
        let data: serde_json::Value = serde_json::from_str(&body)?;
        if let Some(err) = data.get("error") {
            let code = err["error_code"].as_i64().unwrap_or_default();
            let msg = err["error_msg"].as_str().unwrap_or("unknown").to_string();
            if code == 14 {
                return Err(Error::CaptchaRequired {
                    captcha_sid: err["captcha_sid"].as_str().unwrap_or_default().to_string(),
                    captcha_img: err["captcha_img"].as_str().unwrap_or_default().to_string(),
                });
            }
            return Err(Error::Api { code, message: msg });
        }
        Ok(data["response"].clone())
    }

    pub async fn search(&self, query: &str) -> Result<Vec<Audio>> {
        let resp = self
            .call(
                "audio.search",
                &[
                    ("q", query.to_string()),
                    ("count", "50".to_string()),
                    ("auto_complete", "1".to_string()),
                ],
            )
            .await?;
        Ok(parse_audios(&resp["items"]))
    }

    pub async fn audios(&self, owner_id: i64) -> Result<Vec<Audio>> {
        let resp = self
            .call(
                "audio.get",
                &[
                    ("owner_id", owner_id.to_string()),
                    ("count", "500".to_string()),
                ],
            )
            .await?;
        Ok(parse_audios(&resp["items"]))
    }

    pub async fn playlist(&self, owner_id: i64, playlist_id: i64) -> Result<Playlist> {
        let meta = self
            .call(
                "audio.getPlaylistById",
                &[
                    ("owner_id", owner_id.to_string()),
                    ("playlist_id", playlist_id.to_string()),
                ],
            )
            .await?;
        let title = meta["title"]
            .as_str()
            .unwrap_or_default()
            .trim()
            .to_string();
        let resp = self
            .call(
                "audio.get",
                &[
                    ("owner_id", owner_id.to_string()),
                    ("album_id", playlist_id.to_string()),
                    ("count", "500".to_string()),
                ],
            )
            .await?;
        Ok(Playlist {
            id: playlist_id,
            owner_id,
            title,
            audios: parse_audios(&resp["items"]),
        })
    }

    pub async fn resolve(&self, url: &str) -> Result<Resource> {
        let url = url.trim().trim_end_matches('/');
        if let Some((owner, id)) = parse_playlist_url(url) {
            return Ok(Resource::Playlist(self.playlist(owner, id).await?));
        }
        if let Some(owner) = parse_audios_url(url) {
            return Ok(Resource::Audios(self.audios(owner).await?));
        }
        if let Some((owner, id)) = parse_audio_url(url) {
            let resp = self
                .call("audio.getById", &[("audios", format!("{owner}_{id}"))])
                .await?;
            let mut audios = parse_audios(&resp);
            if let Some(audio) = audios.pop() {
                return Ok(Resource::Audio(audio));
            }
        }
        Err(Error::Other(format!("unrecognized vk url: {url}")))
    }

    pub async fn download(&self, audio: &Audio, out_dir: &Path) -> Result<Downloaded> {
        let url = audio
            .url
            .clone()
            .filter(|u| !u.is_empty())
            .ok_or_else(|| Error::NoStream(format!("{} - {}", audio.artist, audio.title)))?;
        let name = format!("{} - {}", sanitize(&audio.artist), sanitize(&audio.title));
        if url.contains(".m3u8") {
            let path = out_dir.join(format!("{name}.ts"));
            let bytes = self.download_hls(&url, &path).await?;
            return Ok(Downloaded {
                audio: audio.clone(),
                path,
                container: "mpegts".into(),
                bytes,
            });
        }
        let path = out_dir.join(format!("{name}.mp3"));
        let bytes = self.stream_to_file(&url, &path).await?;
        Ok(Downloaded {
            audio: audio.clone(),
            path,
            container: "mp3".into(),
            bytes,
        })
    }

    async fn download_hls(&self, url: &str, path: &Path) -> Result<u64> {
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
        let base = url
            .rsplit_once('/')
            .map(|(b, _)| format!("{b}/"))
            .unwrap_or_default();
        let mut segments = Vec::new();
        for line in body.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if line.starts_with("http://") || line.starts_with("https://") {
                segments.push(line.to_string());
            } else {
                segments.push(format!("{base}{line}"));
            }
        }
        if segments.is_empty() {
            return Err(Error::NoStream(format!("empty hls playlist: {url}")));
        }
        if let Some(parent) = path.parent() {
            tokio::fs::create_dir_all(parent).await?;
        }
        let mut file = tokio::fs::File::create(path).await?;
        let mut total = 0u64;
        for seg in segments {
            let resp = self.http.get(&seg).send().await?;
            let status = resp.status();
            if !status.is_success() {
                return Err(Error::Status {
                    url: seg,
                    status,
                    body: String::new(),
                });
            }
            let bytes = resp.bytes().await?;
            tokio::io::AsyncWriteExt::write_all(&mut file, &bytes).await?;
            total += bytes.len() as u64;
        }
        Ok(total)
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
}

#[derive(Debug, Clone)]
pub enum Resource {
    Audio(Audio),
    Audios(Vec<Audio>),
    Playlist(Playlist),
}

fn parse_audios(items: &serde_json::Value) -> Vec<Audio> {
    items
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|a| {
            Some(Audio {
                id: a["id"].as_i64()?,
                owner_id: a["owner_id"].as_i64()?,
                artist: a["artist"].as_str().unwrap_or_default().trim().to_string(),
                title: a["title"].as_str().unwrap_or_default().trim().to_string(),
                duration_s: a["duration"].as_u64().unwrap_or_default(),
                url: a["url"]
                    .as_str()
                    .filter(|u| !u.is_empty())
                    .map(str::to_owned),
            })
        })
        .collect()
}

pub fn parse_audios_url(input: &str) -> Option<i64> {
    let rest = input
        .strip_prefix("https://vk.com/audios")
        .or_else(|| input.strip_prefix("https://m.vk.com/audios"))?;
    let id: String = rest
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '-')
        .collect();
    id.parse().ok()
}

pub fn parse_audio_url(input: &str) -> Option<(i64, i64)> {
    let rest = input
        .strip_prefix("https://vk.com/audio/")
        .or_else(|| input.strip_prefix("https://m.vk.com/audio/"))?;
    let (owner, id) = rest.split_once('_')?;
    let owner: String = owner
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '-')
        .collect();
    let id: String = id.chars().take_while(|c| c.is_ascii_digit()).collect();
    Some((owner.parse().ok()?, id.parse().ok()?))
}

pub fn parse_playlist_url(input: &str) -> Option<(i64, i64)> {
    let rest = input
        .strip_prefix("https://vk.com/music/playlist/")
        .or_else(|| input.strip_prefix("https://m.vk.com/music/playlist/"))
        .or_else(|| input.strip_prefix("https://vk.com/audio_playlist"))?;
    let (owner, id) = rest.split_once('_')?;
    let owner: String = owner
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '-')
        .collect();
    let id: String = id.chars().take_while(|c| c.is_ascii_digit()).collect();
    Some((owner.parse().ok()?, id.parse().ok()?))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_audios_url() {
        assert_eq!(
            parse_audios_url("https://vk.com/audios37663148"),
            Some(37663148)
        );
        assert_eq!(
            parse_audios_url("https://vk.com/audios-123456"),
            Some(-123456)
        );
        assert_eq!(parse_audios_url("https://vk.com/audio/1_2"), None);
    }

    #[test]
    fn parses_audio_url() {
        assert_eq!(
            parse_audio_url("https://vk.com/audio/37663148_456239017"),
            Some((37663148, 456239017))
        );
        assert_eq!(
            parse_audio_url("https://vk.com/audio/-2001234567_1234567"),
            Some((-2001234567, 1234567))
        );
    }

    #[test]
    fn parses_playlist_url() {
        assert_eq!(
            parse_playlist_url("https://vk.com/music/playlist/37663148_42"),
            Some((37663148, 42))
        );
        assert_eq!(
            parse_playlist_url("https://vk.com/audio_playlist-123_99"),
            Some((-123, 99))
        );
    }

    #[test]
    fn parses_items_json() {
        let items = serde_json::json!([
            {"id": 1, "owner_id": 2, "artist": "A", "title": "T", "duration": 180, "url": "https://x/y.mp3"},
            {"id": 2, "owner_id": 2, "artist": "B", "title": "U", "duration": 90, "url": ""},
        ]);
        let audios = parse_audios(&items);
        assert_eq!(audios.len(), 2);
        assert_eq!(audios[0].url.as_deref(), Some("https://x/y.mp3"));
        assert!(audios[1].url.is_none());
    }

    #[test]
    fn sanitize_strips_windows_unsafe() {
        assert_eq!(sanitize(r#"a<>: "/\|?*b"#), "a b");
    }
}
