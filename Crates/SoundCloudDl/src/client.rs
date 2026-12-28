use crate::error::{Error, Result};
use crate::model::{Resource, TrackInfo};
use crate::{DownloadOptions, Downloaded};
use futures_util::{StreamExt, stream};

use reqwest::header::{ACCEPT, USER_AGENT};
use serde_json::Value;
use std::path::Path;
use std::{
    collections::VecDeque,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tokio::sync::OnceCell;

const API_BASE: &str = "https://api-v2.soundcloud.com";
const SITE: &str = "https://soundcloud.com/";
const WEB_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) \
                      AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

const DEFAULT_TIMEOUT_SECS: u64 = 45;

pub struct SoundCloud {
    http: reqwest::Client,
    client_id: String,
    tracks: TrackCache,
    streams: crate::hls::StreamCache,
}

#[derive(Default)]
struct TrackCache(Mutex<VecDeque<Arc<CachedTrack>>>);

struct CachedTrack {
    key: String,
    created: Instant,
    info: OnceCell<TrackInfo>,
}

impl TrackCache {
    fn slot(&self, key: &str) -> Arc<CachedTrack> {
        let mut rows = self.0.lock().unwrap();
        rows.retain(|row| row.created.elapsed() < Duration::from_secs(120));
        let row = rows
            .iter()
            .position(|row| row.key == key)
            .and_then(|i| rows.remove(i))
            .unwrap_or_else(|| {
                Arc::new(CachedTrack {
                    key: key.to_owned(),
                    created: Instant::now(),
                    info: OnceCell::new(),
                })
            });
        rows.push_front(row.clone());
        rows.truncate(128);
        row
    }

    fn remember(&self, info: &TrackInfo) {
        if info.id == 0 || info.permalink_url.is_empty() || info.media.is_none() {
            return;
        }
        let slot = self.slot(&info.permalink_url);
        let _ = slot.info.set(info.clone());
    }

    fn invalidate(&self, id: u64) {
        self.0
            .lock()
            .unwrap()
            .retain(|r| !r.info.get().is_some_and(|t| t.id == id));
    }
}

impl SoundCloud {
    pub async fn new() -> Result<Self> {
        Self::with_client_id(None).await
    }

    pub async fn with_client_id(client_id: Option<&str>) -> Result<Self> {
        let http = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(DEFAULT_TIMEOUT_SECS))
            .user_agent(WEB_UA)
            .build()?;
        let id = match client_id
            .map(str::to_owned)
            .or_else(|| std::env::var("SC_CLIENT_ID").ok())
        {
            Some(id) if !id.is_empty() => id,
            _ => scrape_client_id(&http).await?,
        };
        Ok(Self {
            http,
            client_id: id,
            tracks: TrackCache::default(),
            streams: Default::default(),
        })
    }

    pub fn client_id(&self) -> &str {
        &self.client_id
    }

    pub async fn resolve_track(&self, url: &str) -> Result<TrackInfo> {
        let slot = self.tracks.slot(url);
        let info = slot
            .info
            .get_or_try_init(|| async {
                match self.resolve(url).await? {
                    Resource::Track(track) => Ok(track),
                    Resource::Playlist(_) | Resource::User { .. } => {
                        Err(Error::NotFound(format!("expected a track: {url}")))
                    }
                }
            })
            .await?;
        if url != info.permalink_url {
            self.tracks.remember(info);
        }
        Ok(info.clone())
    }

    pub async fn resolve_tracks(&self, url: &str) -> Result<Vec<TrackInfo>> {
        let tracks = match self.resolve(url).await? {
            Resource::Track(track) => vec![track],
            Resource::Playlist(playlist) => {
                stream::iter(playlist.tracks)
                    .map(|raw| async move {
                        let track = serde_json::from_value::<TrackInfo>(raw).ok()?;
                        if track.id == 0 {
                            return None;
                        }
                        if track.media.is_some() && !track.permalink_url.is_empty() {
                            return Some(track);
                        }
                        let slot = self.tracks.slot(&format!("id:{}", track.id));
                        slot.info
                            .get_or_try_init(|| self.track_by_id(track.id))
                            .await
                            .ok()
                            .cloned()
                    })
                    .buffered(3)
                    .filter_map(std::future::ready)
                    .collect()
                    .await
            }
            Resource::User { id, .. } => self.user_tracks(id).await?,
        };
        for track in &tracks {
            self.tracks.remember(track);
        }
        Ok(tracks)
    }

    pub async fn track_by_id(&self, id: u64) -> Result<TrackInfo> {
        let url = format!("{API_BASE}/tracks/{id}?client_id={}", self.client_id);
        let json: Value = self.get_json(&url).await?;
        let track: TrackInfo = serde_json::from_value(json)?;
        Ok(track)
    }

    pub async fn search(&self, query: &str, limit: u32) -> Result<Vec<TrackInfo>> {
        let url = format!(
            "{API_BASE}/search/tracks?q={}&limit={limit}&client_id={}",
            url::encode_url(query),
            self.client_id
        );
        let json: Value = self.get_json(&url).await?;
        let mut out = Vec::new();
        if let Some(collection) = json.get("collection").and_then(|c| c.as_array()) {
            for item in collection {
                if let Ok(track) = serde_json::from_value::<TrackInfo>(item.clone())
                    && track.id != 0
                {
                    out.push(track);
                }
            }
        }
        for track in &out {
            self.tracks.remember(track);
        }
        Ok(out)
    }

    pub async fn user_tracks(&self, user_id: u64) -> Result<Vec<TrackInfo>> {
        let mut out = Vec::new();
        let mut url = Some(format!(
            "{API_BASE}/users/{user_id}/tracks?limit=200&linked_partitioning=1&client_id={}",
            self.client_id
        ));
        while let Some(next) = url.take() {
            let json: Value = self.get_json(&next).await?;
            if let Some(collection) = json.get("collection").and_then(|c| c.as_array()) {
                for item in collection {
                    if let Ok(track) = serde_json::from_value::<TrackInfo>(item.clone()) {
                        out.push(track);
                    }
                }
            }
            if let Some(next_href) = json.get("next_href").and_then(|v| v.as_str()) {
                if !next_href.is_empty() {
                    let mut next = next_href.to_string();
                    if !next.contains("client_id") {
                        let sep = if next.contains('?') { '&' } else { '?' };
                        next.push_str(&format!("{sep}client_id={}", self.client_id));
                    }
                    url = Some(next);
                }
            }
        }
        Ok(out)
    }

    pub async fn download(
        &self,
        track: &TrackInfo,
        out_dir: &Path,
        opts: &DownloadOptions,
    ) -> Result<Downloaded> {
        self.download_with_progress(track, out_dir, opts, None)
            .await
    }

    pub async fn download_with_progress(
        &self,
        track: &TrackInfo,
        out_dir: &Path,
        opts: &DownloadOptions,
        progress: Option<&crate::ProgressFn>,
    ) -> Result<Downloaded> {
        std::fs::create_dir_all(out_dir)?;
        let track = self.current(track).await?;
        let audio = self.download_current(&track, progress, None).await?;

        let stem = crate::track_stem(&track);
        let container = match audio.container.as_str() {
            "aac" | "mp4a" => "m4a",
            other => other,
        };
        let path = unique_path(out_dir, &stem, container);
        std::fs::write(&path, &audio.bytes)?;

        if opts.save_json {
            let json_path = path.with_extension("json");
            let json = serde_json::to_string_pretty(&track)?;
            std::fs::write(json_path, json)?;
        }

        if let Some(report) = progress {
            report(100);
        }
        Ok(Downloaded {
            track: track.clone(),
            path,
            container: container.to_string(),
            bytes: audio.bytes.len() as u64,
            duration_ms: audio.duration_ms,
        })
    }

    pub async fn download_audio(
        &self,
        track: &TrackInfo,
        _opts: &DownloadOptions,
        progress: Option<&crate::ProgressFn>,
    ) -> Result<crate::hls::StreamDownload> {
        let track = self.current(track).await?;
        self.download_current(&track, progress, None).await
    }

    pub async fn download_into(
        &self,
        track: &TrackInfo,
        file: &mut std::fs::File,
        progress: Option<&crate::ProgressFn>,
    ) -> Result<String> {
        let track = self.current(track).await?;
        let result = self.download_current(&track, progress, Some(file)).await?;
        Ok(result.container)
    }

    async fn current(&self, track: &TrackInfo) -> Result<TrackInfo> {
        if let Some(fresh) = self.tracks.slot(&track.permalink_url).info.get()
            && fresh.id == track.id
            && fresh.media.is_some()
        {
            return Ok(fresh.clone());
        }
        self.refresh(track).await
    }

    async fn download_current(
        &self,
        track: &TrackInfo,
        progress: Option<&crate::ProgressFn>,
        mut file: Option<&mut std::fs::File>,
    ) -> Result<crate::hls::StreamDownload> {
        if matches!(track.policy.as_str(), "BLOCK" | "SNIP") {
            return Err(Error::NoStream(track.permalink_url.clone()));
        }
        let mut choices: Vec<_> = track
            .media
            .iter()
            .flat_map(|m| &m.transcodings)
            .filter(|t| rank(t) > 0 && full_length(track.duration, t.duration))
            .collect();
        choices.sort_by_key(|t| std::cmp::Reverse(rank(t)));
        let mut failure = Error::NoStream(track.permalink_url.clone());
        for pick in choices.into_iter().take(3) {
            let result = async {
                let signed = self.sign_stream_url(pick).await?;
                let audio = self
                    .streams
                    .transfer(&self.http, &signed, pick, progress, file.as_deref_mut())
                    .await?;
                if !full_length(track.duration, audio.duration_ms) {
                    return Err(Error::Fragment("unexpected stream duration".into()));
                }
                Ok(audio)
            }
            .await;
            match result {
                Ok(audio) => return Ok(audio),
                Err(
                    err @ (Error::Playlist(_)
                    | Error::Mux(_)
                    | Error::Fragment(_)
                    | Error::NotFound(_)),
                ) => failure = err,
                Err(Error::Http(e)) if e.status() == Some(reqwest::StatusCode::NOT_FOUND) => {
                    failure = Error::Http(e)
                }
                Err(error) => {
                    self.tracks.invalidate(track.id);
                    return Err(error);
                }
            }
        }
        self.tracks.invalidate(track.id);
        Err(failure)
    }

    pub async fn refresh(&self, track: &TrackInfo) -> Result<TrackInfo> {
        let url = format!(
            "{API_BASE}/tracks/{}?client_id={}",
            track.id, self.client_id
        );
        let json: Value = self.get_json(&url).await?;
        let mut fresh: TrackInfo = serde_json::from_value(json)?;
        self.tracks.invalidate(track.id);
        if fresh.media.is_none() && !fresh.permalink_url.is_empty() {
            fresh = self.resolve_track(&fresh.permalink_url).await?;
        }
        if fresh.id != track.id {
            return Err(Error::NotFound(track.permalink_url.clone()));
        }
        self.tracks.remember(&fresh);
        Ok(fresh)
    }

    async fn sign_stream_url(&self, t: &crate::model::Transcoding) -> Result<String> {
        let url = if t.url.contains("client_id") {
            t.url.clone()
        } else {
            let sep = if t.url.contains('?') { '&' } else { '?' };
            format!("{}{sep}client_id={}", t.url, self.client_id)
        };
        let json: Value = self.get_json(&url).await?;
        json.get("url")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
            .ok_or_else(|| Error::Other("transcoding returned no stream url".into()))
    }

    async fn get_json(&self, url: &str) -> Result<Value> {
        let mut client_id = self.client_id.clone();
        let mut url = url.to_string();
        for attempt in 0..3 {
            let resp = self
                .http
                .get(&url)
                .header(USER_AGENT, WEB_UA)
                .header(ACCEPT, "application/json")
                .send()
                .await?;
            let status = resp.status();
            if status == reqwest::StatusCode::UNAUTHORIZED
                || status == reqwest::StatusCode::FORBIDDEN
            {
                if attempt == 0 {
                    if let Ok(fresh) = scrape_client_id(&self.http).await {
                        if fresh != client_id {
                            client_id = fresh;
                            url = replace_client_id(&url, &client_id);
                            continue;
                        }
                    }
                }
                return Err(Error::ClientId);
            }
            if status == reqwest::StatusCode::TOO_MANY_REQUESTS {
                let wait = resp
                    .headers()
                    .get(reqwest::header::RETRY_AFTER)
                    .and_then(|v| v.to_str().ok())
                    .and_then(|s| s.parse::<u64>().ok())
                    .unwrap_or(10);
                tokio::time::sleep(std::time::Duration::from_secs(wait)).await;
                continue;
            }
            if status == reqwest::StatusCode::NOT_FOUND {
                return Err(Error::NotFound(url.to_string()));
            }
            let body = resp.text().await.unwrap_or_default();
            if !status.is_success() {
                return Err(Error::Status {
                    url: url.to_string(),
                    status,
                    body,
                });
            }
            let value: Value = serde_json::from_str(&body)?;
            return Ok(value);
        }
        Err(Error::Other("exhausted retries".into()))
    }

    async fn resolve(&self, url: &str) -> Result<Resource> {
        let resolved = format!(
            "{API_BASE}/resolve?url={}&client_id={}",
            url::encode_url(url),
            self.client_id
        );
        let json: Value = self.get_json(&resolved).await?;
        crate::model::parse_resource(json)
    }
}

fn full_length(expected: u64, actual: u64) -> bool {
    expected == 0 || actual == 0 || expected.abs_diff(actual) <= 2000
}

fn rank(t: &crate::model::Transcoding) -> u8 {
    let Some(f) = &t.format else { return 0 };
    if t.snipped || t.url.is_empty() || t.preset == "abr_sq" {
        return 0;
    }
    match f.protocol.as_str() {
        "hls" | "progressive"
            if t.preset.starts_with("aac") || f.mime_type.starts_with("audio/mp4") =>
        {
            match t.preset.as_str() {
                "aac_256k" => 50,
                "aac_160k" => 40,
                "aac_64k" => 10,
                _ => 20,
            }
        }
        "progressive" if t.preset.starts_with("mp3") || f.mime_type.starts_with("audio/mpeg") => 30,
        _ => 0,
    }
}

fn replace_client_id(url: &str, id: &str) -> String {
    match url.split_once("client_id=") {
        Some((head, tail)) => {
            let _tail_after_value = match tail.find('&') {
                Some(i) => &tail[i..],
                None => "",
            };
            format!("{head}client_id={id}{_tail_after_value}")
        }
        None => {
            let sep = if url.contains('?') { '&' } else { '?' };
            format!("{url}{sep}client_id={id}")
        }
    }
}

fn unique_path(dir: &Path, stem: &str, ext: &str) -> std::path::PathBuf {
    let base = dir.join(format!("{stem}.{ext}"));
    if !base.exists() {
        return base;
    }
    let mut i = 1u32;
    loop {
        let p = dir.join(format!("{stem} ({i}).{ext}"));
        if !p.exists() {
            return p;
        }
        i += 1;
    }
}

async fn scrape_client_id(http: &reqwest::Client) -> Result<String> {
    let html = http
        .get(SITE)
        .header(USER_AGENT, WEB_UA)
        .send()
        .await?
        .text()
        .await?;
    let mut urls = Vec::new();
    let mut rest = html.as_str();
    while let Some(pos) = rest.find("src=\"") {
        let tail = &rest[pos + 5..];
        if let Some(end) = tail.find('"') {
            let src = &tail[..end];
            if src.starts_with("https://a-v2.sndcdn.com") {
                urls.push(src.to_string());
            }
        }
        rest = tail;
    }
    urls.reverse();
    for url in urls {
        let text = http
            .get(&url)
            .header(USER_AGENT, WEB_UA)
            .send()
            .await?
            .text()
            .await?;
        if let Some(id) = extract_client_id(&text) {
            return Ok(id);
        }
    }
    Err(Error::ClientId)
}

fn extract_client_id(js: &str) -> Option<String> {
    let needle = "client_id:\"";
    let mut rest = js;
    while let Some(pos) = rest.find(needle) {
        let tail = &rest[pos + needle.len()..];
        if let Some(end) = tail.find('"') {
            let id = &tail[..end];
            if id.len() == 32 && id.chars().all(|c| c.is_ascii_alphanumeric()) {
                return Some(id.to_string());
            }
        }
        rest = tail;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_client_id_from_bundle() {
        let id = "abc1230123456789012345678901abcd";
        assert_eq!(id.len(), 32);
        let js = format!(r#"a({{client_id:"{id}",x:1}})"#);
        assert_eq!(extract_client_id(&js), Some(id.to_string()));
    }

    #[test]
    fn rejects_short_or_nonalnum() {
        assert!(extract_client_id(r#"client_id:"short""#).is_none());
        assert!(extract_client_id(r#"client_id:"not-alphanumeric""#).is_none());
    }

    #[test]
    fn ranks_160k_ahead_of_96k() {
        let a = crate::model::Transcoding {
            url: "x".into(),
            preset: "aac_160k".into(),
            duration: 1,
            snipped: false,
            quality: "sq".into(),
            format: Some(crate::model::TranscodingFormat {
                protocol: "hls".into(),
                mime_type: "audio/mp4; codecs=\"mp4a.40.2\"".into(),
            }),
        };
        let b = crate::model::Transcoding {
            url: "x".into(),
            preset: "aac_96k".into(),
            duration: 1,
            snipped: false,
            quality: "sq".into(),
            format: Some(crate::model::TranscodingFormat {
                protocol: "hls".into(),
                mime_type: "audio/mp4; codecs=\"mp4a.40.2\"".into(),
            }),
        };
        assert!(rank(&a) > rank(&b));
    }

    #[test]
    fn encrypted_or_snipped_ranks_zero() {
        let a = crate::model::Transcoding {
            url: "x".into(),
            preset: "aac_160k".into(),
            duration: 1,
            snipped: false,
            quality: "sq".into(),
            format: Some(crate::model::TranscodingFormat {
                protocol: "cbc-encrypted-hls".into(),
                mime_type: String::new(),
            }),
        };
        assert_eq!(rank(&a), 0);
    }

    #[test]
    fn quality_outweighs_protocol_and_previews_are_excluded() {
        let mut audio: crate::model::Transcoding = serde_json::from_value(serde_json::json!({
            "url":"https://example.invalid/track", "preset":"aac_160k", "format":{"protocol":"hls","mime_type":"audio/mp4"}
        })).unwrap();
        let mut direct = audio.clone();
        direct.preset = "mp3_128k".into();
        let f = direct.format.as_mut().unwrap();
        f.protocol = "progressive".into();
        f.mime_type = "audio/mpeg".into();
        assert!(rank(&audio) > rank(&direct));
        audio.snipped = true;
        assert_eq!(rank(&audio), 0);
        assert!(!full_length(230000, 30000));
        assert!(full_length(29000, 29000));
    }

    #[tokio::test]
    async fn complete_api_row_is_reused_until_invalidated() {
        let sc = SoundCloud::with_client_id(Some("test")).await.unwrap();
        let track: TrackInfo = serde_json::from_value(serde_json::json!({
            "id":12,"permalink_url":"https://soundcloud.com/band/demo","media":{"transcodings":[]}
        }))
        .unwrap();
        assert_eq!(track.permalink_url, "https://soundcloud.com/band/demo");
        sc.tracks.remember(&track);
        let hit = sc.resolve_track(&track.permalink_url).await.unwrap();
        assert_eq!(sc.current(&hit).await.unwrap().id, 12);
        sc.tracks.invalidate(12);
        assert!(sc.tracks.slot(&track.permalink_url).info.get().is_none());
    }
}

mod url {
    pub fn encode_url(value: &str) -> String {
        let mut out = String::new();
        for c in value.chars() {
            match c {
                'a'..='z' | 'A'..='Z' | '0'..='9' | '-' | '_' | '.' | '~' => out.push(c),
                ':' => out.push_str("%3A"),
                '/' => out.push_str("%2F"),
                other => {
                    let mut buf = [0u8; 4];
                    for &b in other.encode_utf8(&mut buf).as_bytes() {
                        out.push_str(&format!("%{b:02X}"));
                    }
                }
            }
        }
        out
    }
}
