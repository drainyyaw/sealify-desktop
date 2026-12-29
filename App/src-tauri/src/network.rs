use crate::{
    catalog::{self, Catalog, Provider, media_host},
    feeds::Feeds,
    library::{self, DISK_ERROR},
    soundcloud::SearchClient,
    storage::PendingFile,
};
use futures_util::{StreamExt, stream};
use reqwest::{
    Client, StatusCode, Url,
    header::{CONTENT_RANGE, CONTENT_TYPE, LOCATION, RANGE},
};
use sealify_core::{CLIP_MS, Clip, Playback, Player, Prepared, Transition};
use std::{
    collections::VecDeque,
    io::{self, Read, Seek, SeekFrom, Write},
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
use tauri::{AppHandle, Manager, State};
use tokio::{runtime::Handle, sync::OnceCell};

const HEAD: u64 = 64 * 1024;
const BLOCK: u64 = 512 * 1024;
const PARALLEL: usize = 3;
const READY_LIMIT: usize = 10;
const READY_TTL: Duration = Duration::from_secs(180);
static PRELOADS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(2);
static EXTRA_BLOCK: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(1);
const NETWORK: &str = "Не удалось загрузить аудио. Повторите попытку.";
const INVALID: &str = "Источник не вернул ожидаемый фрагмент MP3.";
const STOPPED: &str = "Загрузка отменена";

fn cdn(url: &Url) -> bool {
    url.scheme() == "https"
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
        && url
            .host_str()
            .is_some_and(|name| name.ends_with(".sndcdn.com"))
}

fn check_range(value: &str, start: u64, count: u64) -> Option<(usize, u64)> {
    let (range, length) = value.strip_prefix("bytes ")?.split_once('/')?;
    let (first, last) = range.split_once('-')?;
    let length = length.parse::<u64>().ok()?;
    let last = last.parse::<u64>().ok()?;
    if first.parse::<u64>().ok()? != start
        || start >= length
        || length > 4_294_967_296
        || last != (length - 1).min(start + count - 1)
    {
        return None;
    }
    Some(((last - start + 1) as usize, length))
}

struct Part {
    bytes: Vec<u8>,
    length: u64,
    url: Url,
    offset: u64,
}

fn audio_offset(bytes: &[u8], length: u64) -> u64 {
    if bytes.len() < 10
        || !bytes.starts_with(b"ID3")
        || !(2..=4).contains(&bytes[3])
        || bytes[6..10].iter().any(|byte| *byte >= 128)
    {
        return 0;
    }
    let tag_size = bytes[6..10]
        .iter()
        .fold(0u64, |n, byte| n * 128 + u64::from(*byte));
    let footer = if bytes[3] == 4 && bytes[5] & 0x10 != 0 {
        10
    } else {
        0
    };
    let start = 10 + tag_size + footer;
    if start >= length || start < HEAD {
        0
    } else {
        start
    }
}

fn mp3_content_type(origin: Option<Provider>, value: &str) -> bool {
    let mime = value.split(';').next().unwrap_or_default().trim();
    ["audio/mpeg", "audio/mp3", "audio/x-mp3"]
        .iter()
        .any(|ty| mime.eq_ignore_ascii_case(ty))
        || origin == Some(Provider::Yandex) && mime.eq_ignore_ascii_case("application/octet-stream")
}

async fn fetch(client: &Client, mut url: Url, start: u64, count: u64) -> Result<Part, String> {
    let origin = media_host(&url);
    for _ in 0..4 {
        let mut response = client
            .get(url.clone())
            .header(RANGE, format!("bytes={start}-{}", start + count - 1))
            .send()
            .await
            .map_err(|_| NETWORK)?;
        if response.status().is_redirection() {
            url = response
                .headers()
                .get(LOCATION)
                .and_then(|s| s.to_str().ok())
                .and_then(|s| url.join(s).ok())
                .filter(|next| match origin {
                    Some(service) => media_host(next) == Some(service),
                    None => cdn(next),
                })
                .ok_or(INVALID)?;
            continue;
        }
        match response.status() {
            StatusCode::FORBIDDEN | StatusCode::UNAUTHORIZED => {
                return Err("Сервис ограничил доступ к MP3. Откройте трек на сайте.".into());
            }
            StatusCode::TOO_MANY_REQUESTS => {
                return Err("Лимит запросов исчерпан. Попробуйте позже.".into());
            }
            _ => {}
        }
        if !matches!(response.status(), StatusCode::PARTIAL_CONTENT)
            || !response
                .headers()
                .get(CONTENT_TYPE)
                .and_then(|s| s.to_str().ok())
                .is_some_and(|s| mp3_content_type(origin, s))
        {
            return Err(INVALID.into());
        }
        let (size, length) = response
            .headers()
            .get(CONTENT_RANGE)
            .and_then(|s| s.to_str().ok())
            .and_then(|range| check_range(range, start, count))
            .ok_or(INVALID)?;
        let mut bytes = Vec::with_capacity(size);
        while let Some(chunk) = response.chunk().await.map_err(|_| NETWORK)? {
            if bytes.len() + chunk.len() > size {
                return Err(INVALID.into());
            }
            bytes.extend_from_slice(&chunk);
        }
        if bytes.len() != size {
            return Err(NETWORK.into());
        }
        return Ok(Part {
            bytes,
            length,
            url,
            offset: start,
        });
    }
    Err(INVALID.into())
}

pub(crate) async fn supports_ranges(client: &Client, source: &str) -> bool {
    let Ok(url) = Url::parse(source) else {
        return false;
    };
    if media_host(&url).is_none() {
        return false;
    }
    matches!(
        tokio::time::timeout(Duration::from_secs(4), fetch(client, url, 0, 1024)).await,
        Ok(Ok(_))
    )
}

type Bytes = Arc<Vec<u8>>;
type BlockSlot = Arc<OnceCell<Bytes>>;

pub(crate) struct Media {
    original: Url,
    prefix: Vec<u8>,
    head: Part,
    blocks: Mutex<VecDeque<(u64, BlockSlot)>>,
    partial: Mutex<Option<PathBuf>>,
    committed: Mutex<Option<(PathBuf, std::time::SystemTime)>>,
    writer: tokio::sync::Mutex<()>,
}

impl Media {
    async fn open(client: &Client, original: Url) -> Result<Self, String> {
        let first = fetch(client, original.clone(), 0, HEAD).await?;
        let start = audio_offset(&first.bytes, first.length);
        let (prefix, head) = if start == 0 {
            (Vec::new(), first)
        } else {
            let audio = fetch(client, first.url, start, HEAD).await?;
            if audio.length != first.length {
                return Err(INVALID.into());
            }
            (first.bytes, audio)
        };
        Ok(Self {
            original,
            prefix,
            head,
            blocks: Mutex::default(),
            partial: Mutex::default(),
            committed: Mutex::default(),
            writer: tokio::sync::Mutex::new(()),
        })
    }

    fn length(&self) -> u64 {
        self.head.length - self.head.offset
    }

    fn aligned(&self, pos: u64) -> u64 {
        let first = self.head.bytes.len() as u64;
        first + (pos - first) / BLOCK * BLOCK
    }

    async fn range(&self, client: &Client, physical: u64, count: u64) -> Result<Vec<u8>, String> {
        let part = match fetch(client, self.head.url.clone(), physical, count).await {
            Ok(part) => part,
            Err(error) if self.head.url == self.original => return Err(error),
            Err(_) => fetch(client, self.original.clone(), physical, count).await?,
        };
        if part.length != self.head.length {
            return Err(INVALID.into());
        }
        Ok(part.bytes)
    }

    async fn block(&self, client: &Client, start: u64) -> Result<Bytes, String> {
        let slot = {
            let mut cache = self.blocks.lock().map_err(|_| NETWORK)?;
            let slot = cache
                .iter()
                .position(|(at, _)| *at == start)
                .and_then(|i| cache.remove(i))
                .map(|(_, slot)| slot)
                .unwrap_or_default();
            cache.push_front((start, slot.clone()));
            while cache.len() > PARALLEL + 2 {
                let Some(i) = cache
                    .iter()
                    .rposition(|(_, slot)| Arc::strong_count(slot) == 1)
                else {
                    break;
                };
                cache.remove(i);
            }
            slot
        };
        slot.get_or_try_init(|| async {
            self.range(client, self.head.offset + start, BLOCK)
                .await
                .map(Arc::new)
        })
        .await
        .cloned()
    }

    fn read_saved(
        &self,
        path: &std::path::Path,
        start: u64,
        alternate: Option<&str>,
    ) -> Option<Bytes> {
        let physical = self.head.offset + start;
        let size = (self.length() - start).min(BLOCK);
        let mut file = if let Ok(file) = std::fs::File::open(path) {
            if self.original.host_str() == Some("feeds.soundcloud.com") {
                let saved = self.committed.lock().ok()?;
                let (owned, modified) = saved.as_ref()?;
                if owned != path || file.metadata().ok()?.modified().ok()? != *modified {
                    return None;
                }
            }
            let same_source = match alternate {
                Some(page) => library::matches_copy(path.parent()?, page),
                None => !path.with_file_name("source.json").exists(),
            };
            if !same_source || file.metadata().ok()?.len() != self.head.length {
                return None;
            }
            file
        } else {
            let partial = self.partial.lock().ok()?.clone()?;
            let file = std::fs::File::open(partial).ok()?;
            if file.metadata().ok()?.len() < physical + size {
                return None;
            }
            file
        };
        file.seek(SeekFrom::Start(physical)).ok()?;
        let mut data = vec![0; size as usize];
        file.read_exact(&mut data).ok()?;
        Some(Arc::new(data))
    }

    async fn write_to(
        &self,
        client: &Client,
        temp: &mut PendingFile,
        progress: Option<&tauri::ipc::Channel<u8>>,
    ) -> Result<(), String> {
        let file = temp.writer();
        file.write_all(&self.prefix).map_err(|_| DISK_ERROR)?;
        let mut pos = self.prefix.len() as u64;
        while pos < self.head.offset {
            let data = self
                .range(client, pos, (self.head.offset - pos).min(BLOCK))
                .await?;
            file.write_all(&data).map_err(|_| DISK_ERROR)?;
            pos += data.len() as u64;
        }
        file.write_all(&self.head.bytes).map_err(|_| DISK_ERROR)?;
        let mut written = self.head.offset + self.head.bytes.len() as u64;
        let mut last = 0;
        let offsets = (self.head.bytes.len() as u64..self.length()).step_by(BLOCK as usize);
        let mut pending = stream::iter(offsets)
            .map(|at| self.block(client, at))
            .buffered(PARALLEL);
        while let Some(data) = pending.next().await {
            let data = data?;
            file.write_all(&data).map_err(|_| DISK_ERROR)?;
            written += data.len() as u64;
            let percent = (written * 100 / self.head.length).min(99) as u8;
            if let Some(channel) = progress
                && percent != last
            {
                let _ = channel.send(percent);
                last = percent;
            }
        }
        if file.stream_position().map_err(|_| DISK_ERROR)? != self.head.length {
            return Err(INVALID.into());
        }
        Ok(())
    }
}

struct Cached {
    source: String,
    created: Instant,
    head: OnceCell<Arc<Media>>,
}

#[derive(Clone, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArchiveCopy {
    page: String,
    duration_ms: u64,
}

impl ArchiveCopy {
    fn item(&self, bookmark: &str) -> Result<&str, String> {
        let item = self.page.rsplit_once('/').ok_or(INVALID)?.0;
        if !catalog::valid_page(bookmark)
            || !(bookmark.starts_with("https://soundcloud.com/")
                || catalog::provider(bookmark) == Some(Provider::Apple) && bookmark.contains("?i="))
            || !catalog::archive_collection(item)
            || catalog::provider(&self.page) != Some(Provider::Archive)
            || !(1..=86_400_000).contains(&self.duration_ms)
        {
            return Err(INVALID.into());
        }
        Ok(item)
    }
}

struct Primed {
    bookmark: String,
    alternate: Option<ArchiveCopy>,
    media: std::sync::Weak<Media>,
    created: Instant,
    decoder: Prepared,
    failed: Arc<AtomicBool>,
}

struct CachedClip {
    token: u64,
    clip: Clip,
    offset_ms: u64,
    archive: bool,
}

#[derive(Default)]
pub struct Network {
    clips: Mutex<VecDeque<CachedClip>>,
    stem_jobs: Mutex<Vec<(u64, Arc<AtomicBool>)>>,
    #[cfg(test)]
    prime_hits: std::sync::atomic::AtomicUsize,
    cache: Mutex<VecDeque<Arc<Cached>>>,
    ready: Mutex<VecDeque<Primed>>,
    pending: Mutex<Pending>,
    failure: Mutex<Option<Arc<AtomicBool>>>,
}

struct StreamRef {
    page: String,
    media: std::sync::Weak<Media>,
}

#[derive(Default)]
struct Pending {
    generation: u64,
    ready: Option<(Prepared, Duration, Arc<AtomicBool>)>,
    prepared_stream: Option<StreamRef>,
    playing_stream: Option<StreamRef>,
    archive: bool,
    binding: Option<std::sync::Weak<()>>,
}

impl Network {
    pub fn cancel_stems(&self) {
        if let Ok(jobs) = self.stem_jobs.lock() {
            for (_, flag) in jobs.iter() {
                flag.store(true, Ordering::Relaxed);
            }
        }
    }

    fn excerpt(&self, app: &AppHandle, id: u64) -> Option<(u64, Clip)> {
        self.clips
            .lock()
            .ok()?
            .iter()
            .find(|c| c.token == id && (!c.archive || library::archive_enabled(app)))
            .map(|c| (c.offset_ms, c.clip.clone()))
    }

    pub fn bind_stems(&self, app: &AppHandle, plan: &mut Transition) {
        plan.bind_clips(|id| self.excerpt(app, id));
    }

    #[cfg(test)]
    pub fn prime_hits(&self) -> usize {
        self.prime_hits.load(Ordering::Relaxed)
    }
    fn publisher(&self, page: &str) -> Option<Arc<Media>> {
        if !page.starts_with("https://soundcloud.com/") {
            return None;
        }
        let playing = {
            let pending = self.pending.lock().ok()?;
            pending
                .playing_stream
                .iter()
                .chain(&pending.prepared_stream)
                .find(|r| r.page == page)
                .and_then(|r| r.media.upgrade())
        };
        playing
            .or_else(|| {
                self.ready
                    .lock()
                    .ok()?
                    .iter()
                    .find(|r| {
                        r.bookmark == page
                            && r.alternate.is_none()
                            && r.created.elapsed() < READY_TTL
                    })?
                    .media
                    .upgrade()
            })
            .filter(|m| {
                m.original
                    .as_str()
                    .starts_with("https://feeds.soundcloud.com/stream/")
            })
    }

    pub(crate) fn has_publisher_media(&self, page: &str) -> bool {
        self.publisher(page).is_some()
    }

    pub(crate) fn publisher_media(&self, page: &str, source: &str) -> Option<Arc<Media>> {
        self.publisher(page)
            .filter(|m| m.original.as_str() == source)
    }

    #[cfg(test)]
    pub async fn download(
        &self,
        client: &Client,
        source: String,
        dir: PathBuf,
        progress: Option<tauri::ipc::Channel<u8>>,
    ) -> Result<(), String> {
        self.download_with_stop(client, source, dir, progress, Arc::default())
            .await
    }

    pub async fn download_with_stop(
        &self,
        client: &Client,
        source: String,
        dir: PathBuf,
        progress: Option<tauri::ipc::Channel<u8>>,
        stop: Arc<library::transfers::Stop>,
    ) -> Result<(), String> {
        let media = stop.wait(self.head(client, source)).await??;
        self.save_media(client, media, dir, progress, stop).await
    }

    pub(crate) async fn save_media(
        &self,
        client: &Client,
        media: Arc<Media>,
        dir: PathBuf,
        progress: Option<tauri::ipc::Channel<u8>>,
        stop: Arc<library::transfers::Stop>,
    ) -> Result<(), String> {
        let runtime = Handle::current();
        let client = client.clone();
        tauri::async_runtime::spawn_blocking(move || {
            let _guard = runtime.block_on(stop.wait(media.writer.lock()))?;
            if library::audio_file(&dir).is_some() {
                return Ok(());
            }
            let mut temp = PendingFile::new(&dir).map_err(|_| DISK_ERROR)?;
            *media.partial.lock().map_err(|_| DISK_ERROR)? = Some(temp.path().to_owned());
            let result = runtime
                .block_on(stop.wait(media.write_to(&client, &mut temp, progress.as_ref())))
                .and_then(|r| r)
                .and_then(|()| {
                    Prepared::open(temp.path(), Duration::ZERO)?;
                    stop.check()?;
                    let path = dir.join("audio.mp3");
                    temp.commit(&path).map_err(|_| DISK_ERROR.to_owned())?;
                    if let Ok(modified) = std::fs::metadata(&path).and_then(|m| m.modified())
                        && let Ok(mut committed) = media.committed.lock()
                    {
                        *committed = Some((path, modified));
                    }
                    Ok(())
                });
            *media.partial.lock().map_err(|_| DISK_ERROR)? = None;
            result
        })
        .await
        .map_err(|_| DISK_ERROR)?
    }

    async fn head(&self, client: &Client, source: String) -> Result<Arc<Media>, String> {
        let row = {
            let mut cache = self.cache.lock().map_err(|_| NETWORK)?;
            cache.retain(|item| item.created.elapsed() < Duration::from_secs(240));
            let row = cache
                .iter()
                .position(|item| item.source == source)
                .and_then(|pos| cache.remove(pos))
                .unwrap_or_else(|| {
                    Arc::new(Cached {
                        source,
                        created: Instant::now(),
                        head: OnceCell::new(),
                    })
                });
            cache.push_front(row.clone());
            cache.truncate(READY_LIMIT + 2);
            row
        };
        row.head
            .get_or_try_init(|| async {
                let url = Url::parse(&row.source).map_err(|_| INVALID)?;
                Media::open(client, url).await.map(Arc::new)
            })
            .await
            .cloned()
    }

    fn take(&self, url: &str, alternate: Option<&ArchiveCopy>) -> Option<Primed> {
        let mut ready = self.ready.lock().ok()?;
        ready.retain(|entry| entry.created.elapsed() < READY_TTL);
        let index = ready
            .iter()
            .position(|entry| entry.bookmark == url && entry.alternate.as_ref() == alternate)?;
        ready.remove(index)
    }

    fn publish(&self, entry: Primed) -> Result<(), String> {
        let mut ready = self.ready.lock().map_err(|_| NETWORK)?;
        ready.retain(|other| {
            other.bookmark != entry.bookmark && other.created.elapsed() < READY_TTL
        });
        ready.push_front(entry);
        ready.truncate(READY_LIMIT);
        Ok(())
    }

    pub fn clear_archive(&self) {
        if let Ok(mut ready) = self.ready.lock() {
            ready.retain(|entry| entry.alternate.is_none());
        }
    }

    pub fn stop(&self) {
        if let Ok(mut pending) = self.pending.lock() {
            pending.generation += 1;
            pending.ready = None;
            pending.prepared_stream = None;
            pending.playing_stream = None;
        }
        if let Ok(mut failed) = self.failure.lock() {
            *failed = None;
        }
    }

    pub fn failed(&self) -> bool {
        self.failure
            .lock()
            .is_ok_and(|value| value.as_ref().is_some_and(|v| v.load(Ordering::Relaxed)))
    }

    pub(crate) fn lyrics_reader(
        &self,
        page: &str,
        client: &Client,
        failed: Arc<AtomicBool>,
    ) -> Option<(impl Read + Seek + Send + Sync + use<>, u64)> {
        let media = {
            let pending = self.pending.lock().ok()?;
            let playing = pending.playing_stream.as_ref()?;
            if playing.page != page {
                return None;
            }
            playing.media.upgrade()?
        };
        let length = media.length();
        if length > 32 * 1024 * 1024 {
            return None;
        }
        Some((AudioReader::new(client.clone(), media, failed), length))
    }
}

struct AudioReader {
    download: Option<PathBuf>,
    alternate: Option<String>,
    client: Client,
    runtime: Handle,
    media: Arc<Media>,
    pos: u64,
    start: u64,
    block: Bytes,
    failed: Arc<AtomicBool>,
}

impl AudioReader {
    fn new(client: Client, media: Arc<Media>, failed: Arc<AtomicBool>) -> Self {
        Self {
            download: None,
            alternate: None,
            client,
            runtime: Handle::current(),
            media,
            pos: 0,
            start: 0,
            block: Arc::default(),
            failed,
        }
    }
    fn refill(&mut self) -> io::Result<()> {
        let start = self.media.aligned(self.pos);
        self.block = match self.download.as_deref().and_then(|path| {
            self.media
                .read_saved(path, start, self.alternate.as_deref())
        }) {
            Some(data) => data,
            None => self
                .runtime
                .block_on(self.media.block(&self.client, start))
                .map_err(io::Error::other)?,
        };
        self.start = start;
        Ok(())
    }
}

impl Read for AudioReader {
    fn read(&mut self, dst: &mut [u8]) -> io::Result<usize> {
        if self.pos >= self.media.length() || dst.is_empty() {
            return Ok(0);
        }
        let src = if self.pos < self.media.head.bytes.len() as u64 {
            &self.media.head.bytes[self.pos as usize..]
        } else {
            if !(self.start..self.start + self.block.len() as u64).contains(&self.pos)
                && let Err(error) = self.refill()
            {
                self.failed.store(true, Ordering::Relaxed);
                return Err(error);
            }
            &self.block[(self.pos - self.start) as usize..]
        };
        let n = src.len().min(dst.len());
        dst[..n].copy_from_slice(&src[..n]);
        self.pos += n as u64;
        Ok(n)
    }
}

impl Seek for AudioReader {
    fn seek(&mut self, offset: SeekFrom) -> io::Result<u64> {
        let next = match offset {
            SeekFrom::Start(n) => Some(n),
            SeekFrom::Current(n) => self.pos.checked_add_signed(n),
            SeekFrom::End(n) => self.media.length().checked_add_signed(n),
        }
        .ok_or_else(|| io::Error::other(INVALID))?;
        self.pos = next;
        Ok(next)
    }
}

async fn resolve_media(
    app: &AppHandle,
    url: &str,
    alternate: Option<&ArchiveCopy>,
) -> Result<Arc<Media>, String> {
    let client = app.state::<SearchClient>();
    let catalog = app.state::<Catalog>();
    let source = if let Some(copy) = alternate {
        if !library::archive_enabled(app) {
            return Err(STOPPED.into());
        }
        let (source, _) = catalog
            .confirmed_copy(&client, copy.item(url)?, &copy.page, Some(copy.duration_ms))
            .await?;
        if !library::archive_enabled(app) {
            return Err(STOPPED.into());
        }
        source
    } else {
        catalog
            .source(&client, &app.state::<Feeds>(), url, false)
            .await?
    };
    app.state::<Network>().head(client.http()?, source).await
}

fn reader_for(
    app: &AppHandle,
    url: &str,
    alternate: Option<&ArchiveCopy>,
    media: Arc<Media>,
    failed: Arc<AtomicBool>,
) -> Result<AudioReader, String> {
    let mut reader = AudioReader::new(app.state::<SearchClient>().http()?.clone(), media, failed);
    if alternate.is_some()
        || url.starts_with("https://soundcloud.com/")
        || url.starts_with("https://archive.org/")
        || url.starts_with("https://ccmixter.org/")
    {
        reader.download = Some(library::folder(app, url)?.join("audio.mp3"));
        reader.alternate = alternate.map(|copy| copy.page.clone());
    }
    Ok(reader)
}

async fn decode(reader: AudioReader, offset: Duration, prime: bool) -> Result<Prepared, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let length = reader.media.length();
        let mut track = Prepared::network(reader, length, offset)?;
        if prime {
            track.prime();
        }
        Ok(track)
    })
    .await
    .map_err(|_| INVALID)?
}

#[tauri::command]
pub async fn warm_audio(
    app: AppHandle,
    url: String,
    cache_more: Option<bool>,
    alternate: Option<ArchiveCopy>,
    audio: State<'_, Network>,
) -> Result<(), String> {
    let dir = library::folder(&app, &url)?;
    if library::audio_file(&dir).is_some() {
        return Ok(());
    }
    let _permit = PRELOADS.acquire().await.map_err(|_| STOPPED)?;
    let media = match resolve_media(&app, &url, alternate.as_ref()).await {
        Err(e) if e == NETWORK || e == catalog::OFFLINE => {
            resolve_media(&app, &url, alternate.as_ref()).await?
        }
        other => other?,
    };
    let failed = Arc::new(AtomicBool::new(false));
    let reader = reader_for(
        &app,
        &url,
        alternate.as_ref(),
        media.clone(),
        failed.clone(),
    )?;
    let client = reader.client.clone();
    let decoder = decode(reader, Duration::ZERO, true).await?;
    if failed.load(Ordering::Relaxed) || (alternate.is_some() && !library::archive_enabled(&app)) {
        return Err(STOPPED.into());
    }
    audio.publish(Primed {
        bookmark: url,
        alternate,
        media: Arc::downgrade(&media),
        created: Instant::now(),
        decoder,
        failed,
    })?;
    if cache_more == Some(true)
        && media.length() > HEAD
        && let Ok(permit) = EXTRA_BLOCK.try_acquire()
    {
        tauri::async_runtime::spawn(async move {
            let _permit = permit;
            let _ = tokio::time::timeout(Duration::from_secs(4), media.block(&client, HEAD)).await;
        });
    }
    Ok(())
}

#[tauri::command]
pub async fn load_audio(
    window: tauri::WebviewWindow,
    app: AppHandle,
    url: String,
    offset_ms: u64,
    alternate: Option<ArchiveCopy>,
    audio: State<'_, Network>,
) -> Result<u64, String> {
    if window.label() != "main" {
        return Err(STOPPED.into());
    }
    let generation = {
        let mut state = audio.pending.lock().map_err(|_| NETWORK)?;
        state.generation += 1;
        state.ready = None;
        state.prepared_stream = None;
        state.generation
    };
    let mut failed = Arc::new(AtomicBool::new(false));
    let offset = Duration::from_millis(offset_ms.min(86_400_000));
    let dir = library::folder(&app, &url)?;
    let file = library::audio_file(&dir);
    let archive = file.is_none() && alternate.is_some();
    let mut stream = None;
    let track = if let Some(file) = file {
        audio.take(&url, alternate.as_ref());
        tauri::async_runtime::spawn_blocking(move || Prepared::open(&file, offset))
            .await
            .map_err(|_| INVALID)??
    } else if offset.is_zero()
        && let Some(primed) = audio.take(&url, alternate.as_ref())
    {
        #[cfg(test)]
        audio.prime_hits.fetch_add(1, Ordering::Relaxed);
        failed = primed.failed;
        stream = Some(primed.media);
        primed.decoder
    } else {
        let media = resolve_media(&app, &url, alternate.as_ref()).await?;
        stream = Some(Arc::downgrade(&media));
        let reader = reader_for(&app, &url, alternate.as_ref(), media, failed.clone())?;
        if audio.pending.lock().map_err(|_| NETWORK)?.generation != generation {
            return Err(STOPPED.into());
        }
        decode(reader, offset, false).await?
    };
    let mut state = audio.pending.lock().map_err(|_| NETWORK)?;
    if state.generation != generation {
        return Err(STOPPED.into());
    }
    state.ready = Some((track, offset, failed));
    state.prepared_stream = stream.map(|media| StreamRef {
        page: alternate.map_or(url, |copy| copy.page),
        media,
    });
    state.archive = archive;
    state.binding = None;
    Ok(generation)
}

#[tauri::command]
pub async fn start_audio(
    app: AppHandle,
    ticket: u64,
    paused: bool,
    transition: Option<Transition>,
    audio: State<'_, Network>,
    player: State<'_, Mutex<Player>>,
) -> Result<Playback, String> {
    let mut transition = transition;
    if let Some(plan) = transition.as_mut() {
        audio.bind_stems(&app, plan);
    }
    let mut player = player.lock().map_err(|_| NETWORK)?;
    let mut state = audio.pending.lock().map_err(|_| NETWORK)?;
    if state.generation != ticket
        || state.archive && !library::archive_enabled(&app)
        || state
            .binding
            .as_ref()
            .is_some_and(|lease| lease.strong_count() == 0)
    {
        return Err(STOPPED.into());
    }
    let (track, offset, failed) = state.ready.take().ok_or(STOPPED)?;
    *audio.failure.lock().map_err(|_| NETWORK)? = Some(failed);
    let playback = player.mix_network(track, offset, paused, transition)?;
    state.playing_stream = state.prepared_stream.take();
    Ok(playback)
}

#[derive(serde::Deserialize)]
#[serde(untagged)]
pub enum ClipSource {
    Local {
        index: usize,
    },
    Remote {
        url: String,
        alternate: Option<ArchiveCopy>,
    },
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipData {
    token: u64,
    levels: Vec<f32>,
    duration_ms: Option<u64>,
}

#[tauri::command]
pub async fn flow_clip(
    app: AppHandle,
    player: State<'_, Mutex<Player>>,
    audio: State<'_, Network>,
    source: ClipSource,
    offset_ms: u64,
) -> Result<ClipData, String> {
    static JOBS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(2);
    static SEQUENCE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let _permit = JOBS.acquire().await.map_err(|_| STOPPED)?;
    let mut archive = false;
    let offset = Duration::from_millis(offset_ms.min(86_400_000));
    let file = match &source {
        ClipSource::Local { index } => Some(
            player
                .lock()
                .map_err(|_| NETWORK)?
                .clip_path(*index)
                .ok_or("Трек недоступен")?,
        ),
        ClipSource::Remote { url, .. } => library::audio_file(&library::folder(&app, url)?),
    };
    let failed = Arc::new(AtomicBool::new(false));
    let reader = if let (None, ClipSource::Remote { url, alternate }) = (&file, &source) {
        archive = alternate.is_some();
        let media = resolve_media(&app, url, alternate.as_ref()).await?;
        Some(reader_for(
            &app,
            url,
            alternate.as_ref(),
            media,
            failed.clone(),
        )?)
    } else {
        None
    };
    let (clip, levels, duration_ms) = tauri::async_runtime::spawn_blocking(move || {
        let track = if let Some(path) = file {
            Prepared::open(&path, offset)?
        } else {
            let reader = reader.ok_or(INVALID)?;
            let len = reader.media.length();
            Prepared::network(reader, len, offset)?
        };
        let duration = track.duration.map(|d| d.as_millis() as u64);
        let clip = track.flow_clip();
        let levels = clip.levels();
        Ok::<_, String>((clip, levels, duration))
    })
    .await
    .map_err(|_| INVALID)??;
    if failed.load(Ordering::Relaxed)
        || levels.is_empty()
        || (archive && !library::archive_enabled(&app))
    {
        return Err(INVALID.into());
    }
    let token = SEQUENCE.fetch_add(1, Ordering::Relaxed);
    let mut clips = audio.clips.lock().map_err(|_| NETWORK)?;
    clips.push_front(CachedClip {
        token,
        clip,
        archive,
        offset_ms: offset.as_millis() as u64,
    });
    clips.truncate(8);
    Ok(ClipData {
        token,
        levels,
        duration_ms,
    })
}

#[tauri::command]
pub async fn flow_beat(
    app: AppHandle,
    audio: State<'_, Network>,
    token: u64,
    plan: Transition,
) -> Result<(), &'static str> {
    static JOBS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(1);
    let permit = JOBS.acquire().await.map_err(|_| STOPPED)?;
    let (_, clip) = audio.excerpt(&app, token).ok_or(STOPPED)?;
    tauri::async_runtime::spawn_blocking(move || {
        let _permit = permit;
        clip.prepare_beat(&plan)
    })
    .await
    .map_err(|_| "Не удалось обработать темп фрагмента.")?
}

#[tauri::command]
pub fn cancel_flow_stems(audio: State<'_, Network>, job: u64) {
    if let Ok(jobs) = audio.stem_jobs.lock()
        && let Some((_, flag)) = jobs.iter().find(|(id, _)| *id == job)
    {
        flag.store(true, Ordering::Relaxed);
    }
}

#[tauri::command]
pub async fn flow_stems(
    app: AppHandle,
    audio: State<'_, Network>,
    token: u64,
    job: u64,
) -> Result<[Vec<f32>; 2], String> {
    static JOBS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(1);
    let flag = Arc::new(AtomicBool::new(false));
    {
        let mut jobs = audio.stem_jobs.lock().map_err(|_| NETWORK)?;
        if jobs.len() >= 8 || jobs.iter().any(|(id, _)| *id == job) {
            return Err(STOPPED.into());
        }
        jobs.push((job, flag.clone()));
    }
    let result = async {
        let _permit = JOBS.acquire().await.map_err(|_| STOPPED)?;
        if flag.load(Ordering::Relaxed) {
            return Err(STOPPED.into());
        }
        let (_, mut clip) = audio
            .excerpt(&app, token)
            .ok_or("Фрагмент устарел. Откройте редактор заново.")?;
        let (clip, levels) = tauri::async_runtime::spawn_blocking(move || {
            if let Some(levels) = clip.stem_levels() {
                return Ok((clip, levels));
            }
            crate::stems::split(&mut clip, || flag.load(Ordering::Relaxed))?;
            let levels = clip.stem_levels().ok_or(INVALID)?;
            Ok::<_, String>((clip, levels))
        })
        .await
        .map_err(|_| INVALID)??;
        let mut clips = audio.clips.lock().map_err(|_| NETWORK)?;
        let cached = clips
            .iter_mut()
            .find(|c| c.token == token && (!c.archive || library::archive_enabled(&app)))
            .ok_or(STOPPED)?;
        cached.clip = clip;
        Ok(levels)
    }
    .await;
    audio
        .stem_jobs
        .lock()
        .map_err(|_| NETWORK)?
        .retain(|(id, _)| *id != job);
    result
}

#[derive(serde::Deserialize)]
pub struct Preview {
    first: u64,
    second: u64,
    start: u64,
    cue: u64,
    plan: Transition,
}

#[tauri::command]
pub fn flow_preview(
    app: AppHandle,
    player: State<'_, Mutex<Player>>,
    audio: State<'_, Network>,
    preview: Option<Preview>,
) -> Result<(), String> {
    let mut player = player.lock().map_err(|_| NETWORK)?;
    let Some(p) = preview else {
        player.stop_preview();
        return Ok(());
    };
    if p.start >= CLIP_MS || p.cue >= CLIP_MS {
        return Err(INVALID.into());
    }
    let get = |id| {
        audio
            .excerpt(&app, id)
            .map(|(_, clip)| clip)
            .ok_or("Фрагмент устарел. Откройте редактор заново.")
    };
    player.preview(&get(p.first)?, &get(p.second)?, p.start, p.cue, p.plan)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lyrics_reader_is_bound_to_active_media_and_has_an_independent_cursor() {
        let network = Network::default();
        let page = "https://music.yandex.ru/album/42/track/123";
        let url = Url::parse("https://example.invalid/test.mp3").unwrap();
        let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../src/Assets/Screamer/Screamer.mp3");
        let bytes = std::fs::read(&fixture).unwrap();
        let media = Arc::new(Media {
            original: url.clone(),
            prefix: vec![],
            head: Part {
                length: bytes.len() as u64,
                bytes,
                url,
                offset: 0,
            },
            blocks: Mutex::default(),
            partial: Mutex::default(),
            committed: Mutex::default(),
            writer: tokio::sync::Mutex::new(()),
        });
        let client = Client::new();
        let reader = |id: &str| {
            tauri::async_runtime::block_on(async {
                network.lyrics_reader(id, &client, Arc::new(AtomicBool::new(false)))
            })
        };
        assert!(reader(page).is_none());
        network.pending.lock().unwrap().playing_stream = Some(StreamRef {
            page: page.into(),
            media: Arc::downgrade(&media),
        });
        assert!(reader("https://music.yandex.ru/track/124").is_none());
        let (input, length) = reader(page).unwrap();
        let (rate, samples) = sealify_core::vocal_stream(input, length).unwrap();
        let (file_rate, local) = sealify_core::vocal_samples(&fixture).unwrap();
        let samples: Vec<_> = samples.collect();
        let local: Vec<_> = local.collect();
        assert_eq!(rate, file_rate);
        assert_eq!(samples.len(), local.len());
        assert!((7.0..7.5).contains(&(samples.len() as f64 / f64::from(rate))));
        assert!(samples == local);
        assert_eq!(reader(page).unwrap().0.stream_position().unwrap(), 0);
        network.stop();
        assert!(reader(page).is_none());
    }

    #[test]
    fn publisher_cache_requires_the_page_and_the_same_enclosure() {
        let network = Network::default();
        let page = "https://soundcloud.com/demo/track";
        let source = "https://feeds.soundcloud.com/stream/demo.mp3";
        let url = Url::parse(source).unwrap();
        let media = Arc::new(Media {
            original: url.clone(),
            prefix: vec![],
            head: Part {
                length: 3,
                bytes: vec![1, 2, 3],
                url,
                offset: 0,
            },
            blocks: Mutex::default(),
            partial: Mutex::default(),
            committed: Mutex::default(),
            writer: tokio::sync::Mutex::new(()),
        });
        network.pending.lock().unwrap().playing_stream = Some(StreamRef {
            page: page.into(),
            media: Arc::downgrade(&media),
        });
        assert!(Arc::ptr_eq(
            &media,
            &network.publisher_media(page, source).unwrap()
        ));
        assert!(
            network
                .publisher_media(page, "https://feeds.soundcloud.com/stream/other.mp3")
                .is_none()
        );
        assert!(
            network
                .publisher_media("https://soundcloud.com/demo/other", source)
                .is_none()
        );
        let path = std::env::temp_dir().join(format!(
            "sealify-unrelated-{:x}.mp3",
            getrandom::u64().unwrap()
        ));
        std::fs::write(&path, [4, 5, 6]).unwrap();
        assert!(media.read_saved(&path, 0, None).is_none());
        std::fs::remove_file(path).unwrap();
        network.stop();
        assert!(!network.has_publisher_media(page));
    }

    #[test]
    fn archive_preload_requires_a_public_item_and_original_bookmark() {
        let bookmark = "https://soundcloud.com/demo/title";
        let copy = ArchiveCopy {
            page: "https://archive.org/details/demo/title.mp3".into(),
            duration_ms: 141000,
        };
        assert_eq!(
            copy.item(bookmark).unwrap(),
            "https://archive.org/details/demo"
        );
        assert!(
            copy.item("https://music.apple.com/us/album/demo/123?i=456")
                .is_ok()
        );
        assert!(
            copy.item("https://music.apple.com/us/album/demo/123")
                .is_err()
        );
        assert!(copy.item("https://music.yandex.ru/track/123").is_err());
        assert!(copy.item("https://soundcloud.com/demo").is_err());
        for page in [
            "https://archive.org/download/demo/title.mp3",
            "https://archive.org/details/demo",
            "https://example.org/details/demo/title.mp3",
        ] {
            assert!(
                ArchiveCopy {
                    page: page.into(),
                    ..copy.clone()
                }
                .item(bookmark)
                .is_err()
            );
        }
        assert!(
            ArchiveCopy {
                duration_ms: 0,
                ..copy
            }
            .item(bookmark)
            .is_err()
        );
    }

    #[test]
    fn decoder_and_download_share_ranges_and_preserve_id3() {
        use std::{
            fs,
            io::{BufRead, BufReader},
            net::TcpListener,
            thread,
        };
        let mut data: Vec<_> = (0..(2 * HEAD + 3 * BLOCK + 47))
            .map(|i| (i % 251) as u8)
            .collect();
        data[..10].copy_from_slice(b"ID3\x04\0\0\0\x04\0\0");
        let data = Arc::new(data);
        let file = data.clone();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = Url::parse(&format!(
            "http://{}/test.mp3",
            listener.local_addr().unwrap()
        ))
        .unwrap();
        let server = thread::spawn(move || {
            let mut spans = Vec::new();
            for request in listener.incoming() {
                let mut socket = request.unwrap();
                let mut input = BufReader::new(&socket);
                let mut range = None;
                loop {
                    let mut line = String::new();
                    input.read_line(&mut line).unwrap();
                    if line.trim().is_empty() {
                        break;
                    }
                    if let Some(limits) = line
                        .trim()
                        .to_ascii_lowercase()
                        .strip_prefix("range: bytes=")
                    {
                        let (first, last) = limits.split_once('-').unwrap();
                        range = Some((
                            first.parse::<usize>().unwrap(),
                            last.parse::<usize>().unwrap(),
                        ));
                    }
                }
                let Some((first, last)) = range else {
                    break;
                };
                let end = (last + 1).min(file.len());
                spans.push((first, end));
                write!(socket, "HTTP/1.1 206 Partial Content\r\nContent-Type: audio/mpeg\r\nContent-Range: bytes {first}-{}/{}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",end-1,file.len(),end-first).unwrap();
                socket.write_all(&file[first..end]).unwrap();
            }
            spans
        });
        let dir =
            std::env::temp_dir().join(format!("sealify-transfer-{:x}", getrandom::u64().unwrap()));
        let mut temp = PendingFile::new(&dir).unwrap();
        let client = Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(5))
            .build()
            .unwrap();
        tauri::async_runtime::block_on(async {
            let media = Media::open(&client, url.clone()).await.unwrap();
            assert_eq!(media.head.offset, HEAD + 10);
            assert_eq!(media.aligned(HEAD + 41), HEAD);
            *media.partial.lock().unwrap() = Some(temp.path().to_owned());
            assert!(
                media
                    .read_saved(&dir.join("audio.mp3"), HEAD, None)
                    .is_none()
            );
            let read = media.block(&client, HEAD);
            let save = media.write_to(&client, &mut temp, None);
            let (block, result) = futures_util::future::join(read, save).await;
            result.unwrap();
            let copied = media
                .read_saved(&dir.join("audio.mp3"), HEAD, None)
                .unwrap();
            assert_eq!(block.unwrap(), copied);
            let alternate = dir.join("audio.mp3");
            fs::write(&alternate, vec![0; data.len()]).unwrap();
            fs::write(dir.join("source.json"), b"{}").unwrap();
            assert!(media.read_saved(&alternate, HEAD, None).is_none());
            let page = "https://archive.org/details/test/song.mp3";
            let row = serde_json::json!({"url":page,"title":"Song","artist":"Test",
                "catalog":{"provider":"archive","downloadable":false,"license":catalog::PUBLIC_MARK}});
            fs::write(dir.join("source.json"), row.to_string()).unwrap();
            assert!(media.read_saved(&alternate, HEAD, Some(page)).is_some());
            assert!(
                media
                    .read_saved(
                        &alternate,
                        HEAD,
                        Some("https://archive.org/details/test/other.mp3")
                    )
                    .is_none()
            );
            fs::remove_file(alternate).unwrap();
            fs::remove_file(dir.join("source.json")).unwrap();
        });
        drop(std::net::TcpStream::connect(url.socket_addrs(|| None).unwrap()[0]).unwrap());
        let mut spans = server.join().unwrap();
        spans.sort_unstable();
        let mut total = 0;
        for (start, end) in &spans {
            assert_eq!(*start, total, "gap or duplicate request");
            total = *end;
        }
        assert_eq!(total, data.len());
        assert_eq!(fs::read(temp.path()).unwrap(), *data);
        println!(
            "Shared read + save: {total} bytes served, {} bytes written, {} ranges",
            data.len(),
            spans.len()
        );
        drop(temp);
        fs::remove_dir(dir).unwrap();
    }
    #[test]
    fn skip_large_id3_art_only_with_a_valid_size() {
        let id3 = b"ID3\x04\0\0\0\x04\0\0";
        assert_eq!(audio_offset(id3, 1_000_000), 65546);
        assert_eq!(audio_offset(id3, 100), 0);
        assert_eq!(audio_offset(b"ID3\x04\0\0\0\x80\0\0", 1_000_000), 0);
        assert_eq!(audio_offset(b"ID3", 1_000_000), 0);
        assert_eq!(audio_offset(b"ID3\x04\0\x10\0\x04\0\0", 1_000_000), 65556);
    }
    #[test]
    fn range_and_redirect_boundaries() {
        assert!(cdn(&Url::parse("https://cf-media.sndcdn.com/test").unwrap()));
        for url in [
            "http://cf-media.sndcdn.com/a",
            "https://sndcdn.com.example.org/a",
            "https://localhost/a",
            "https://user@media.sndcdn.com/a",
        ] {
            assert!(!cdn(&Url::parse(url).unwrap()));
        }
        assert_eq!(check_range("bytes 40-49/50", 40, 32), Some((10, 50)));
        assert_eq!(check_range("bytes 0-31/50", 0, 32), Some((32, 50)));
        assert_eq!(check_range("bytes 0-49/50", 0, 32), None);
        assert_eq!(check_range("bytes 31-45/50", 32, 14), None);
        assert_eq!(check_range("bytes 0-0/0", 0, 1), None);
    }

    #[test]
    fn yandex_binary_mp3_ranges_are_provider_scoped() {
        let cdn = Url::parse("https://strm-m9-159.strm.yandex.net/audio").unwrap();
        let origin = media_host(&cdn);
        assert_eq!(origin, Some(Provider::Yandex));
        assert!(mp3_content_type(origin, "application/octet-stream"));
        assert!(mp3_content_type(
            origin,
            "Application/Octet-Stream; charset=binary"
        ));
        assert!(mp3_content_type(origin, "audio/mpeg"));
        assert_eq!(
            check_range("bytes 0-65535/7991379", 0, HEAD),
            Some((65536, 7991379))
        );
        assert_eq!(
            check_range("bytes 65536-589823/7991379", HEAD, BLOCK),
            Some((524288, 7991379))
        );
        assert!(check_range("bytes 0-65535/7991379", HEAD, BLOCK).is_none());
        for mime in [
            "text/html",
            "application/json",
            "application/octet-stream-x",
            "audio/flac",
            "",
        ] {
            assert!(!mp3_content_type(origin, mime));
        }
        for other in [None, Some(Provider::Archive), Some(Provider::Hearthis)] {
            assert!(!mp3_content_type(other, "application/octet-stream"));
            assert!(mp3_content_type(other, "audio/mpeg; charset=binary"));
        }
    }

    #[test]
    #[ignore = "live Yandex preview stream, muted Windows playback"]
    fn yandex_head_fetch_chain() {
        let client = SearchClient::default();
        let http = client.http().unwrap().clone();
        tauri::async_runtime::block_on(async {
            let ym = yandex_music_dl::YandexMusic::anonymous();
            let stream = ym.stream_url("100878385").await.unwrap();
            assert!(stream.preview, "anonymous access is preview-only");
            let url = Url::parse(&stream.url).unwrap();
            assert_eq!(media_host(&url), Some(Provider::Yandex));
            let first = fetch(&http, url.clone(), 0, HEAD).await.unwrap();
            assert!(first.bytes.len() as u64 == HEAD);
            let start = audio_offset(&first.bytes, first.length);
            if start != 0 {
                let audio = fetch(&http, first.url.clone(), start, HEAD).await.unwrap();
                assert_eq!(audio.length, first.length);
            }
            let media = Media::open(&http, url).await.unwrap();
            let expect = (media.length() - HEAD).min(BLOCK) as usize;
            let block = media.block(&http, HEAD).await.unwrap();
            assert_eq!(block.len(), expect, "block at HEAD");
        });
    }

    #[test]
    #[ignore = "live HearThis and Internet Archive MP3s, muted Windows playback"]
    fn catalog_playback_and_offline_replay() {
        use sealify_core::Action;
        let client = SearchClient::default();
        let catalog = Catalog::default();
        let feeds = Feeds::default();
        let cache = Network::default();
        let mut player = Player::default();
        player.control(Action::Volume(0)).unwrap();
        for page in [
            "https://hearthis.at/trap-savage/doingme",
            "https://archive.org/details/hollow-psalms/01%20-%20Generation%20Epitaph.mp3",
        ] {
            let dir =
                std::env::temp_dir().join(format!("sealify-mp3-{:x}", getrandom::u64().unwrap()));
            let start = Instant::now();
            let (head, download) = tauri::async_runtime::block_on(async {
                let source = catalog.source(&client, &feeds, page, false).await.unwrap();
                let head = cache.head(client.http().unwrap(), source).await.unwrap();
                let download = catalog.source(&client, &feeds, page, true).await.unwrap();
                (head, download)
            });
            println!(
                "{page}: API + MP3 head {:?} ({} bytes total)",
                start.elapsed(),
                head.head.length
            );
            let failed = Arc::new(AtomicBool::new(false));
            let start = Instant::now();
            let reader = tauri::async_runtime::block_on(async {
                let source = catalog.source(&client, &feeds, page, false).await.unwrap();
                let hit = cache.head(client.http().unwrap(), source).await.unwrap();
                assert!(Arc::ptr_eq(&head, &hit));
                AudioReader::new(client.http().unwrap().clone(), hit, failed.clone())
            });
            let track = Prepared::network(reader, head.length(), Duration::ZERO).unwrap();
            assert!(
                player
                    .play_network(track, Duration::ZERO, false)
                    .unwrap()
                    .playing
            );
            while player.control(Action::Status).unwrap().position_ms == 0 {
                assert!(start.elapsed() < Duration::from_secs(4));
                std::thread::yield_now();
            }
            println!("{page}: prepared to advancing clock {:?}", start.elapsed());
            assert!(!failed.load(Ordering::Relaxed));
            player.control(Action::Stop).unwrap();
            tauri::async_runtime::block_on(cache.download(
                client.http().unwrap(),
                download,
                dir.clone(),
                None,
            ))
            .unwrap();
            let path = library::audio_file(&dir).unwrap();
            println!("Offline: {} bytes", path.metadata().unwrap().len());
            let offset = Duration::from_secs(5);
            let track = Prepared::open(&path, offset).unwrap();
            let status = player.play_network(track, offset, false).unwrap();
            assert!(status.playing && status.position_ms >= 5000);
            player.control(Action::Stop).unwrap();
            std::fs::remove_dir_all(dir).unwrap();
        }
    }

    #[test]
    #[ignore = "requires network access and a Windows audio device; output muted"]
    fn published_mp3_playback() {
        let client = SearchClient::default();
        let feeds = Feeds::default();
        let cache = Network::default();
        let (reader, total, failed) = tauri::async_runtime::block_on(async {
            let url = "https://soundcloud.com/odesza/hayden-james-something-about-you-odesza-remix";
            let source = feeds.source(&client, url).await.unwrap();
            let head = cache
                .head(client.http().unwrap(), source.clone())
                .await
                .unwrap();
            let second = cache
                .head(client.http().unwrap(), source.clone())
                .await
                .unwrap();
            assert!(Arc::ptr_eq(&head, &second));
            assert_eq!(head.head.bytes.len(), HEAD as usize);
            let failed = Arc::new(AtomicBool::new(false));
            let total = head.length();
            (
                AudioReader::new(client.http().unwrap().clone(), head, failed.clone()),
                total,
                failed,
            )
        });
        let mut player = Player::default();
        player.control(sealify_core::Action::Volume(0)).unwrap();
        let start = Instant::now();
        let track = Prepared::network(reader, total, Duration::ZERO).unwrap();
        let status = player.play_network(track, Duration::ZERO, false).unwrap();
        assert!(status.playing && status.duration_ms.unwrap() > 100_000);
        assert_eq!(status.levels.first().map(|(ms, _)| *ms), Some(0));
        while player
            .control(sealify_core::Action::Status)
            .unwrap()
            .position_ms
            == 0
        {
            assert!(start.elapsed() < Duration::from_secs(3));
            std::thread::yield_now();
        }
        println!(
            "MP3: {total} bytes, prepared head to advancing clock: {:?}",
            start.elapsed()
        );
        assert!(!failed.load(Ordering::Relaxed));
    }
}
