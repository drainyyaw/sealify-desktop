use crate::DownloadOptions;
use crate::error::{Error, Result};
use crate::mp4;
use futures_util::{StreamExt, stream::FuturesOrdered};
use std::io::{Seek, Write};
use std::{
    collections::VecDeque,
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};
use tokio::sync::{OnceCell, Semaphore};

const MAX_PARALLEL: usize = 4;
const SEGMENT_LIMIT: usize = 4 * 1024 * 1024;
const CACHE_BYTES: usize = 8 * 1024 * 1024;
const CACHE_TTL: Duration = Duration::from_secs(90);

type Version = [u8; 32];

struct Slot {
    version: Version,
    index: usize,
    created: Instant,
    data: OnceCell<Vec<u8>>,
}

pub struct StreamCache {
    slots: Mutex<VecDeque<Arc<Slot>>>,
    cooldown: Mutex<Option<Instant>>,
    permits: Semaphore,
}

impl Default for StreamCache {
    fn default() -> Self {
        Self {
            slots: Mutex::default(),
            cooldown: Mutex::default(),
            permits: Semaphore::new(6),
        }
    }
}

impl StreamCache {
    fn slot(&self, version: Version, index: usize) -> Arc<Slot> {
        let mut slots = self.slots.lock().unwrap();
        slots.retain(|s| {
            (s.created.elapsed() < CACHE_TTL && s.data.get().is_some()) || Arc::strong_count(s) > 1
        });
        let slot = slots
            .iter()
            .position(|s| s.index == index && s.version == version)
            .and_then(|at| slots.remove(at))
            .unwrap_or_else(|| {
                Arc::new(Slot {
                    version,
                    index,
                    created: Instant::now(),
                    data: OnceCell::new(),
                })
            });
        slots.push_front(slot.clone());
        slot
    }

    fn trim(&self) {
        let mut left = CACHE_BYTES;
        let mut count = 0;
        self.slots.lock().unwrap().retain(|slot| {
            let Some(data) = slot.data.get() else {
                return Arc::strong_count(slot) > 1;
            };
            if count >= 128 || data.capacity() > left {
                return false;
            }
            left -= data.capacity();
            count += 1;
            true
        });
    }

    async fn fetch(
        &self,
        http: &reqwest::Client,
        url: &str,
        limit: usize,
        width: &AtomicUsize,
        progress: Option<&crate::ProgressFn>,
        mut file: Option<&mut std::fs::File>,
    ) -> Result<Vec<u8>> {
        let mut last = 0;
        for attempt in 0..3 {
            let _permit = self
                .permits
                .acquire()
                .await
                .map_err(|_| Error::Other("closed transfer queue".into()))?;
            loop {
                let delay = self
                    .cooldown
                    .lock()
                    .unwrap()
                    .and_then(|t| t.checked_duration_since(Instant::now()));
                let Some(delay) = delay else { break };
                if delay > Duration::from_secs(30) {
                    return Err(Error::Other("rate limited".into()));
                }
                tokio::time::sleep(delay).await;
            }
            let result = async {
                let mut response = http.get(url).send().await?;
                let status = response.status();
                if status == reqwest::StatusCode::TOO_MANY_REQUESTS
                    || status == reqwest::StatusCode::SERVICE_UNAVAILABLE
                        && response
                            .headers()
                            .contains_key(reqwest::header::RETRY_AFTER)
                {
                    let seconds = response
                        .headers()
                        .get(reqwest::header::RETRY_AFTER)
                        .and_then(|h| h.to_str().ok())
                        .and_then(|s| s.parse::<u64>().ok())
                        .unwrap_or(10);
                    let until = Instant::now()
                        .checked_add(Duration::from_secs(seconds))
                        .ok_or_else(|| Error::Fragment("invalid Retry-After".into()))?;
                    let mut cooldown = self.cooldown.lock().unwrap();
                    *cooldown = (*cooldown).max(Some(until));
                }
                response.error_for_status_ref()?;
                let length = response.content_length().unwrap_or(0);
                if length > limit as u64 {
                    return Err(Error::Fragment("audio response too large".into()));
                }
                let mut bytes = Vec::with_capacity(if file.is_some() {
                    16
                } else {
                    (length as usize).min(SEGMENT_LIMIT)
                });
                let mut received = 0usize;
                if let Some(out) = file.as_mut() {
                    out.rewind()?;
                    out.set_len(0)?;
                }
                while let Some(chunk) = response.chunk().await? {
                    received += chunk.len();
                    if received > limit {
                        return Err(Error::Fragment("audio response too large".into()));
                    }
                    if let Some(out) = file.as_mut() {
                        out.write_all(&chunk)?;
                        bytes.extend_from_slice(&chunk[..(16 - bytes.len()).min(chunk.len())]);
                    } else {
                        bytes.extend_from_slice(&chunk);
                    }
                    if let Some(report) = progress
                        && length > 0
                    {
                        let pct = (received as u64 * 95 / length).min(95) as u8;
                        if pct > last {
                            report(pct);
                            last = pct;
                        }
                    }
                }
                if bytes.is_empty() {
                    return Err(Error::Fragment("empty response".into()));
                }
                Ok(bytes)
            }
            .await;
            drop(_permit);
            match result {
                Err(Error::Http(err))
                    if attempt < 2
                        && (err.is_connect()
                            || err.is_timeout()
                            || err.is_body()
                            || err.is_request()
                            || err.status().is_some_and(|s| {
                                s.is_server_error() || matches!(s.as_u16(), 408 | 429)
                            })) =>
                {
                    width.fetch_min(
                        (width.load(Ordering::Relaxed) / 2).max(1),
                        Ordering::Relaxed,
                    );
                    tokio::time::sleep(Duration::from_millis(120 << attempt)).await;
                }
                other => return other,
            }
        }
        unreachable!()
    }

    async fn segment(
        &self,
        http: &reqwest::Client,
        version: Version,
        index: usize,
        url: &str,
        width: &AtomicUsize,
    ) -> Result<Arc<Slot>> {
        let slot = self.slot(version, index);
        let result = slot
            .data
            .get_or_try_init(|| self.fetch(http, url, SEGMENT_LIMIT, width, None, None))
            .await;
        self.trim();
        result?;
        Ok(slot)
    }

    fn discard(&self, slot: &Arc<Slot>) {
        self.slots.lock().unwrap().retain(|s| !Arc::ptr_eq(s, slot));
    }
}

pub struct StreamDownload {
    pub bytes: Vec<u8>,
    pub container: String,
    pub duration_ms: u64,
}

pub async fn download_stream(
    http: &reqwest::Client,
    playlist_url: &str,
    transcoding: &crate::model::Transcoding,
    opts: &DownloadOptions,
    progress: Option<&crate::ProgressFn>,
) -> Result<StreamDownload> {
    StreamCache::default()
        .download(http, playlist_url, transcoding, opts, progress)
        .await
}

impl StreamCache {
    pub async fn download(
        &self,
        http: &reqwest::Client,
        playlist_url: &str,
        transcoding: &crate::model::Transcoding,
        _opts: &DownloadOptions,
        progress: Option<&crate::ProgressFn>,
    ) -> Result<StreamDownload> {
        self.transfer(http, playlist_url, transcoding, progress, None)
            .await
    }

    pub(crate) async fn transfer(
        &self,
        http: &reqwest::Client,
        playlist_url: &str,
        transcoding: &crate::model::Transcoding,
        progress: Option<&crate::ProgressFn>,
        file: Option<&mut std::fs::File>,
    ) -> Result<StreamDownload> {
        let width = AtomicUsize::new(MAX_PARALLEL);
        let protocol = transcoding
            .format
            .as_ref()
            .map(|f| f.protocol.as_str())
            .unwrap_or("hls");

        if transcoding.snipped || !matches!(protocol, "hls" | "progressive") {
            return Err(Error::NoStream("unsupported stream".into()));
        }
        if protocol == "progressive" {
            let bytes = self
                .fetch(
                    http,
                    playlist_url,
                    512 * 1024 * 1024,
                    &width,
                    progress,
                    file,
                )
                .await?;
            let container = if bytes.get(4..8) == Some(b"ftyp") {
                "m4a"
            } else if bytes.starts_with(b"ID3")
                || bytes.len() >= 2 && bytes[0] == 0xff && bytes[1] & 0xe0 == 0xe0
            {
                "mp3"
            } else {
                return Err(Error::Fragment("unsupported progressive audio".into()));
            };
            return Ok(StreamDownload {
                bytes,
                container: container.to_string(),
                duration_ms: transcoding.duration,
            });
        }
        let playlist = self
            .fetch(http, playlist_url, 2 * 1024 * 1024, &width, None, None)
            .await?;
        let playlist =
            std::str::from_utf8(&playlist).map_err(|_| Error::Playlist("invalid UTF-8".into()))?;
        let (init, segments) = parse_media_playlist(playlist, playlist_url)?;
        let count = segments.len();
        use sha2::{Digest, Sha256};
        let mut digest = Sha256::new();
        for field in [
            transcoding.url.as_str(),
            &transcoding.preset,
            playlist_url,
            playlist,
        ] {
            digest.update((field.len() as u64).to_be_bytes());
            digest.update(field);
        }
        let version = Version::from(digest.finalize());
        let init = self.segment(http, version, 0, &init, &width).await?;
        let mut mux =
            mp4::Remuxer::new(init.data.get().unwrap()).inspect_err(|_| self.discard(&init))?;
        if let Some(file) = file {
            mux.write_to(file)?;
        }
        let mut pending = FuturesOrdered::new();
        let mut next = 1;
        for completed in 1..=count {
            while next <= count && pending.len() < width.load(Ordering::Relaxed) {
                pending.push_back(self.segment(http, version, next, &segments[next - 1], &width));
                next += 1;
            }
            let slot = pending.next().await.unwrap()?;
            mux.push(slot.data.get().unwrap()).inspect_err(|err| {
                if matches!(err, Error::Mux(_)) {
                    self.discard(&slot)
                }
            })?;
            if let Some(progress) = progress {
                progress((5 + completed * 90 / count) as u8);
            }
        }
        let mux = mux.finish()?;
        Ok(StreamDownload {
            bytes: mux.bytes,
            container: "m4a".into(),
            duration_ms: mux.duration_ms,
        })
    }
}

fn parse_media_playlist(playlist: &str, base: &str) -> Result<(String, Vec<String>)> {
    let mut init = None;
    let mut segments = Vec::new();
    if !playlist.trim_start().starts_with("#EXTM3U")
        || !playlist.lines().any(|line| line.trim() == "#EXT-X-ENDLIST")
    {
        return Err(Error::Playlist("expected a complete media playlist".into()));
    }
    for line in playlist.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with("#EXT-X-KEY:")
            || line.starts_with("#EXT-X-BYTERANGE:")
            || line.starts_with("#EXT-X-DISCONTINUITY")
            || line.starts_with("#EXT-X-STREAM-INF:")
        {
            return Err(Error::Playlist("unsupported HLS layout".into()));
        }
        if let Some(rest) = line.strip_prefix("#EXT-X-MAP:") {
            if init.is_some() || rest.contains("BYTERANGE=") {
                return Err(Error::Playlist("unsupported init segment".into()));
            }
            let uri = rest
                .strip_prefix("URI=\"")
                .and_then(|r| r.split_once('"'))
                .ok_or_else(|| Error::Playlist("missing map URI".into()))?
                .0;
            init = Some(resolve_uri(base, uri)?);
            continue;
        }
        if line.starts_with('#') {
            continue;
        }
        if segments.len() >= 10000 {
            return Err(Error::Playlist("too many segments".into()));
        }
        segments.push(resolve_uri(base, line)?);
    }

    let init = init.ok_or_else(|| Error::Playlist("no EXT-X-MAP (init) found".into()))?;
    if segments.is_empty() {
        return Err(Error::Playlist("no segments in playlist".into()));
    }
    Ok((init, segments))
}

fn resolve_uri(base: &str, uri: &str) -> Result<String> {
    let url = reqwest::Url::parse(base)
        .and_then(|url| url.join(uri))
        .map_err(|_| Error::Playlist("invalid URI".into()))?;
    if uri.is_empty()
        || !matches!(url.scheme(), "http" | "https")
        || (base.starts_with("https:") && url.scheme() != "https")
    {
        return Err(Error::Playlist("invalid media URL".into()));
    }
    Ok(url.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_incomplete_or_unsupported_playlists() {
        for extra in [
            "#EXT-X-KEY:METHOD=AES-128",
            "#EXT-X-BYTERANGE:100",
            "#EXT-X-DISCONTINUITY",
            "#EXT-X-MAP:URI=\"other.mp4\"",
        ] {
            let playlist = format!(
                "#EXTM3U\n#EXT-X-MAP:URI=\"init.mp4\"\n{extra}\n#EXTINF:1,\n1.m4s\n#EXT-X-ENDLIST"
            );
            assert!(parse_media_playlist(&playlist, "https://x/pl.m3u8").is_err());
        }
        assert!(
            parse_media_playlist(
                "#EXTM3U\n#EXT-X-MAP:URI=\"init.mp4\"\n#EXTINF:1,\n1.m4s",
                "https://x/pl.m3u8"
            )
            .is_err()
        );
    }

    #[test]
    fn cache_has_a_byte_budget_and_evicts_least_recently_used_first() {
        let cache = StreamCache::default();
        let version = [42; 32];
        for index in 0..2 {
            cache
                .slot(version, index)
                .data
                .set(vec![0; SEGMENT_LIMIT])
                .unwrap();
        }
        drop(cache.slot(version, 0));
        cache.slot(version, 2).data.set(vec![0; 1024]).unwrap();
        cache.trim();
        assert!(cache.slot(version, 0).data.get().is_some());
        assert!(cache.slot(version, 1).data.get().is_none());
    }

    #[test]
    fn parses_map_and_segments() {
        let playlist = r#"#EXTM3U
#EXT-X-MAP:URI="https://x/init.mp4?sig=1"
#EXTINF:10.0,
https://x/data000.m4s?sig=1
#EXTINF:10.0,
https://x/data001.m4s?sig=1
#EXT-X-ENDLIST
"#;
        let (init, segs) = parse_media_playlist(playlist, "https://x/pl.m3u8?sig=1").unwrap();
        assert_eq!(init, "https://x/init.mp4?sig=1");
        assert_eq!(segs.len(), 2);
        assert!(segs[0].starts_with("https://x/data000"));
    }

    #[test]
    fn resolves_relative_uri_against_base() {
        let uri = resolve_uri("https://host/path/pl.m3u8", "data000.m4s?sig=1").unwrap();
        assert_eq!(uri, "https://host/path/data000.m4s?sig=1");
        let uri = resolve_uri("https://host/path/pl.m3u8", "/abs/data000.m4s?sig=1").unwrap();
        assert_eq!(uri, "https://host/abs/data000.m4s?sig=1");
    }
}
