use crate::{
    feeds::Feeds,
    soundcloud::{SearchClient, track_link},
};
use futures_util::{
    future::{AbortHandle, abortable},
    stream::{self, StreamExt},
};
use reqwest::{StatusCode, Url};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::{HashMap, VecDeque},
    sync::Mutex,
    time::{Duration, Instant},
};
use tauri::State;

pub mod alternatives;
pub mod artist;
pub mod cover;
pub mod editions;
pub mod music;
mod providers;
#[cfg(test)]
mod tests;

const INVALID: &str = "Некорректная ссылка на запись.";
const MISSING: &str = "Источник не предоставил доступный аудиофайл.";
const BAD_RESPONSE: &str = "Сервис вернул некорректные данные.";
pub(crate) const OFFLINE: &str = "Нет ответа от сервиса. Проверьте подключение.";
const LIMITED: &str = "Лимит запросов исчерпан. Попробуйте позже.";
const DENIED: &str = "Сервис ограничил доступ. Откройте запись на сайте.";
pub const PUBLIC_MARK: &str = "https://creativecommons.org/publicdomain/mark/1.0/";

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Provider {
    Hearthis,
    Archive,
    Ccmixter,
    Openverse,
    Jamendo,
    Audius,
    Audiomack,
    Apple,
    Spotify,
    Deezer,
    Youtube,
    Yandex,
    Vk,
    Ytmusic,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Info {
    pub provider: Provider,
    pub downloadable: bool,
    pub license: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub playlist: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Record {
    pub url: String,
    pub title: String,
    pub artist: String,
    pub duration_ms: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plays: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub popularity: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub album_title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub album_position: Option<[usize; 2]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub isrc: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub upc: Option<String>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub from_filename: bool,
    pub artwork: Option<String>,
    pub catalog: Info,
    #[serde(skip)]
    stream: Option<String>,
    #[serde(skip)]
    download: Option<String>,
}

fn component(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 256
        && !matches!(s, "." | "..")
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_' | b'.' | b'~'))
}
fn digits(s: &str) -> bool {
    !s.is_empty() && s.len() <= 20 && s.bytes().all(|c| c.is_ascii_digit())
}
fn uuid(s: &str) -> bool {
    s.len() == 36
        && s.bytes().enumerate().all(|(i, b)| {
            if [8, 13, 18, 23].contains(&i) {
                b == b'-'
            } else {
                b.is_ascii_hexdigit()
            }
        })
}
fn clean(url: &Url) -> bool {
    url.scheme() == "https"
        && url.username().is_empty()
        && url.password().is_none()
        && url.port().is_none()
        && url.fragment().is_none()
}

pub fn provider(page: &str) -> Option<Provider> {
    if page.len() > 2048 {
        return None;
    }
    let u = Url::parse(page).ok()?;
    if !clean(&u)
        || u.as_str() != page
        || u.path().contains("//")
        || (u.query().is_some()
            && !matches!(
                u.host_str(),
                Some("music.apple.com" | "www.youtube.com" | "music.youtube.com")
            ))
    {
        return None;
    }
    let parts: Vec<_> = u.path().trim_matches('/').split('/').collect();
    match (u.host_str()?, parts.as_slice()) {
        ("music.yandex.ru", ["album", id] | ["track", id] | ["artist", id]) if digits(id) => {
            Some(Provider::Yandex)
        }
        ("music.yandex.ru", ["album", album, "track", track]) if digits(album) && digits(track) => {
            Some(Provider::Yandex)
        }
        ("music.yandex.ru", ["users", user, "playlists", id]) if component(user) && digits(id) => {
            Some(Provider::Yandex)
        }
        ("music.yandex.ru", ["playlists", id]) if uuid(id.strip_prefix("ps.").unwrap_or(id)) => {
            Some(Provider::Yandex)
        }
        ("vk.ru", ["music", "playlist", id]) if music::vk_id(id) => Some(Provider::Vk),
        ("vk.ru", [audio]) if audio.strip_prefix("audio").is_some_and(music::vk_id) => {
            Some(Provider::Vk)
        }
        ("vk.ru", ["music", "song", id]) if music::key(id, 6, 160) => Some(Provider::Vk),
        ("music.youtube.com", ["watch"])
            if u.query()
                .and_then(|q| q.strip_prefix("v="))
                .is_some_and(|s| music::key(s, 11, 11)) =>
        {
            Some(Provider::Ytmusic)
        }
        ("music.youtube.com", ["playlist"])
            if u.query()
                .and_then(|q| q.strip_prefix("list="))
                .is_some_and(|s| music::key(s, 10, 100)) =>
        {
            Some(Provider::Ytmusic)
        }
        ("hearthis.at", [a, s]) if component(a) && component(s) && !page.ends_with('/') => {
            Some(Provider::Hearthis)
        }
        ("archive.org", ["details", id, file])
            if component(id)
                && file.to_lowercase().ends_with(".mp3")
                && !file.to_ascii_lowercase().contains("%2f")
                && !file.to_ascii_lowercase().contains("%5c")
                && !page.ends_with('/') =>
        {
            Some(Provider::Archive)
        }
        ("ccmixter.org", ["files", user, id]) if component(user) && digits(id) => {
            Some(Provider::Ccmixter)
        }
        ("openverse.org", ["audio", id]) if uuid(id) => Some(Provider::Openverse),
        ("www.jamendo.com", ["track", id]) if digits(id) => Some(Provider::Jamendo),
        ("audius.co", [a, s]) if component(a) && component(s) => Some(Provider::Audius),
        ("audiomack.com", [user, "song" | "album" | "playlist", slug])
            if component(user) && component(slug) =>
        {
            Some(Provider::Audiomack)
        }
        ("open.spotify.com", ["track" | "album" | "playlist", id])
            if id.len() == 22 && id.bytes().all(|b| b.is_ascii_alphanumeric()) =>
        {
            Some(Provider::Spotify)
        }
        ("www.deezer.com", ["track" | "album" | "playlist", id]) if digits(id) => {
            Some(Provider::Deezer)
        }
        ("www.youtube.com", ["watch"])
            if u.query()
                .and_then(|q| q.strip_prefix("v="))
                .is_some_and(|id| {
                    id.len() == 11
                        && id
                            .bytes()
                            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
                }) =>
        {
            Some(Provider::Youtube)
        }
        ("music.apple.com", [cc, "album" | "song", slug, id])
            if cc.len() == 2
                && component(cc)
                && !slug.is_empty()
                && digits(id)
                && u.query()
                    .is_none_or(|q| q.strip_prefix("i=").is_some_and(digits)) =>
        {
            Some(Provider::Apple)
        }
        _ => None,
    }
}

pub fn valid_page(url: &str) -> bool {
    url.len() <= 2048
        && (provider(url).is_some()
            || matches!(track_link(url),Some((canonical,_)) if canonical==url))
}

pub fn archive_collection(url: &str) -> bool {
    url.strip_prefix("https://archive.org/details/")
        .is_some_and(component)
}

pub fn artwork(url: &str) -> bool {
    url.len() <= 2048
        && Url::parse(url).is_ok_and(|u| {
            clean(&u)
                && match u.host_str() {
                    Some("i.scdn.co") => u.query().is_none() && u.path().starts_with("/image/"),
                    Some("avatars.yandex.net") => {
                        u.query().is_none() && u.path().starts_with("/get-music-content/")
                    }
                    Some("cdn-images.dzcdn.net") => {
                        u.query().is_none() && u.path().starts_with("/images/cover/")
                    }
                    Some("i.ytimg.com") => u.query().is_none() && u.path().starts_with("/vi/"),
                    Some(
                        "i1.sndcdn.com"
                        | "img.hearthis.at"
                        | "archive.org"
                        | "i.audiomack.com"
                        | "usercontent.jamendo.com"
                        | "is1-ssl.mzstatic.com"
                        | "is2-ssl.mzstatic.com"
                        | "is3-ssl.mzstatic.com"
                        | "is4-ssl.mzstatic.com"
                        | "is5-ssl.mzstatic.com",
                    ) => true,
                    _ => false,
                }
        })
}

pub fn license(url: &str) -> bool {
    url.strip_prefix("https://creativecommons.org/")
        .is_some_and(|s| {
            let parts: Vec<_> = s.trim_end_matches('/').split('/').collect();
            matches!(
                parts.as_slice(),
                [
                    "licenses",
                    "by" | "by-sa" | "by-nd" | "by-nc" | "by-nc-sa" | "by-nc-nd",
                    "2.0" | "2.5" | "3.0" | "4.0"
                ] | ["publicdomain", "zero", "1.0"]
            )
        })
}

pub fn media_host(url: &Url) -> Option<Provider> {
    if !clean(url) {
        return None;
    }
    let host = url.host_str()?;
    match host {
        "hearthis.app" | "hearthis.at" => Some(Provider::Hearthis),
        _ if host
            .strip_suffix(".hearthis.at")
            .and_then(|n| n.strip_prefix("stream"))
            .is_some_and(digits) =>
        {
            Some(Provider::Hearthis)
        }
        "archive.org" => Some(Provider::Archive),
        _ if host.ends_with(".archive.org") && url.path().contains("/items/") => {
            Some(Provider::Archive)
        }
        "ccmixter.org" | "www.ccmixter.org" if url.path().starts_with("/content/") => {
            Some(Provider::Ccmixter)
        }
        _ if host.ends_with(".storage.jamendo.com")
            || host.ends_with(".jamendo.com") && host.starts_with("mp3") =>
        {
            Some(Provider::Jamendo)
        }
        "api.audius.co" => Some(Provider::Audius),
        _ if host.ends_with(".audius.co") || host.ends_with(".openaudio.org") => {
            Some(Provider::Audius)
        }
        "api.music.yandex.net" if url.path().starts_with("/get-mp3/") => Some(Provider::Yandex),
        _ if host == "strm.yandex.net" || host.ends_with(".strm.yandex.net") => {
            Some(Provider::Yandex)
        }
        "upload.wikimedia.org" if url.path().starts_with("/wikipedia/commons/") => {
            Some(Provider::Openverse)
        }
        _ => None,
    }
}

#[derive(Default)]
pub struct Catalog {
    records: Mutex<VecDeque<(Instant, Record)>>,
    artists: artist::Directory,
    pending: Mutex<HashMap<(u32, Provider), AbortHandle>>,
    cooldown: Mutex<HashMap<Provider, Instant>>,
}

impl Catalog {
    fn remember(&self, rows: &[Record]) {
        let Ok(mut cache) = self.records.lock() else {
            return;
        };
        for row in rows {
            cache.retain(|(_, old)| old.url != row.url);
            cache.push_front((Instant::now(), row.clone()));
        }
        cache.truncate(384);
    }

    fn cached(&self, page: &str) -> Option<Record> {
        self.records
            .lock()
            .ok()?
            .iter()
            .find(|(at, row)| row.url == page && at.elapsed() < Duration::from_secs(300))
            .map(|(_, row)| row.clone())
    }

    async fn json(
        &self,
        client: &SearchClient,
        service: Provider,
        url: Url,
    ) -> Result<Value, String> {
        self.request_json(client, service, client.http()?.get(url))
            .await
    }

    async fn request_json(
        &self,
        client: &SearchClient,
        service: Provider,
        request: reqwest::RequestBuilder,
    ) -> Result<Value, String> {
        if self
            .cooldown
            .lock()
            .map_err(|_| OFFLINE)?
            .get(&service)
            .is_some_and(|end| *end > Instant::now())
        {
            return Err(LIMITED.into());
        }
        let mut r = request.send().await.map_err(|_| OFFLINE)?;
        if service == Provider::Audius
            && r.url().path() == "/v1/resolve"
            && r.status().is_redirection()
        {
            let target = r
                .headers()
                .get(reqwest::header::LOCATION)
                .and_then(|s| r.url().join(s.to_str().ok()?).ok())
                .filter(|u| {
                    clean(u)
                        && u.host_str() == Some("api.audius.co")
                        && u.path().strip_prefix("/v1/tracks/").is_some_and(component)
                })
                .ok_or(BAD_RESPONSE)?;
            r = client
                .http()?
                .get(target)
                .send()
                .await
                .map_err(|_| OFFLINE)?;
        }
        match r.status() {
            StatusCode::OK => {}
            StatusCode::TOO_MANY_REQUESTS => {
                let seconds = r
                    .headers()
                    .get("retry-after")
                    .and_then(|h| h.to_str().ok()?.parse::<u64>().ok())
                    .unwrap_or(60)
                    .clamp(1, 86400);
                self.cooldown
                    .lock()
                    .map_err(|_| OFFLINE)?
                    .insert(service, Instant::now() + Duration::from_secs(seconds));
                return Err(LIMITED.into());
            }
            StatusCode::FORBIDDEN | StatusCode::UNAUTHORIZED => return Err(DENIED.into()),
            StatusCode::NOT_FOUND => return Err(MISSING.into()),
            _ => return Err(format!("Сервис вернул ошибку {}.", r.status().as_u16())),
        }
        let mut data = Vec::new();
        while let Some(chunk) = r.chunk().await.map_err(|_| OFFLINE)? {
            if data.len() + chunk.len() > 2 * 1024 * 1024 {
                return Err(BAD_RESPONSE.into());
            }
            data.extend_from_slice(&chunk);
        }
        serde_json::from_slice(&data).map_err(|_| BAD_RESPONSE.into())
    }

    async fn resolve(&self, client: &SearchClient, page: &str) -> Result<Record, String> {
        let source = provider(page).ok_or(INVALID)?;
        if let Some(row) = self.cached(page) {
            return Ok(row);
        }
        let rows = self.fetch(client, source, "", Some(page)).await?;
        self.remember(&rows);
        rows.into_iter()
            .find(|row| row.url == page)
            .ok_or_else(|| MISSING.to_owned())
    }

    pub(crate) async fn permitted_copy(
        &self,
        client: &SearchClient,
        page: &str,
        duration_ms: Option<u64>,
    ) -> Result<(String, Record), String> {
        if !matches!(
            provider(page),
            Some(Provider::Archive | Provider::Hearthis | Provider::Ccmixter)
        ) {
            return Err(INVALID.into());
        }
        let row = self.resolve(client, page).await?;
        Self::checked_copy(row, duration_ms)
    }

    fn checked_copy(mut row: Record, duration_ms: Option<u64>) -> Result<(String, Record), String> {
        if !duration_ms
            .zip(row.duration_ms)
            .is_some_and(|(wanted, actual)| {
                wanted > 0 && actual > 0 && wanted.abs_diff(actual) <= 1500
            })
        {
            return Err(MISSING.into());
        }
        let source = row.download.take().ok_or(DENIED)?;
        Ok((source, row))
    }

    pub async fn source(
        &self,
        client: &SearchClient,
        feeds: &Feeds,
        page: &str,
        download: bool,
    ) -> Result<String, String> {
        if page.starts_with("https://soundcloud.com/") {
            return feeds.source(client, page).await;
        }
        if matches!(
            provider(page),
            Some(
                Provider::Vk
                    | Provider::Ytmusic
                    | Provider::Youtube
                    | Provider::Deezer
                    | Provider::Spotify
                    | Provider::Apple
                    | Provider::Audiomack
            )
        ) {
            return Err(DENIED.into());
        }
        if provider(page) == Some(Provider::Yandex) {
            return crate::account::yandex::stream_for_page(page)
                .await
                .map_err(str::to_owned);
        }
        let rec = self.resolve(client, page).await?;
        if download {
            rec.download
                .ok_or_else(|| "Источник не разрешил сохранение файла.".to_owned())
        } else {
            rec.stream.ok_or_else(|| MISSING.to_owned())
        }
    }
}

#[tauri::command]
pub async fn catalog_search(
    client: State<'_, SearchClient>,
    catalog: State<'_, Catalog>,
    source: Provider,
    query: String,
    request_id: u32,
    related_artist: Option<bool>,
) -> Result<Vec<Record>, String> {
    let query = query.trim();
    if query.is_empty() || query.chars().count() > 200 {
        return Err("Введите от 1 до 200 символов.".into());
    }
    let work = async {
        if related_artist == Some(true) {
            if source != Provider::Deezer || query.contains(['/', '\\', ':', '@']) {
                return Err(INVALID.to_owned());
            }
            return music::albums::similar_artists(&catalog, &client, query).await;
        }
        let rows = catalog.fetch(&client, source, query, None).await?;
        if !matches!(
            source,
            Provider::Ccmixter | Provider::Audius | Provider::Jamendo | Provider::Openverse
        ) {
            return Ok::<_, String>(rows);
        }
        let http = client.http()?;
        let mut checks = stream::iter(rows)
            .map(|row: Record| async move {
                let stream = row.stream.as_deref()?;
                crate::network::supports_ranges(http, stream)
                    .await
                    .then_some(row)
            })
            .buffered(2);
        let mut verified = Vec::new();
        while let Some(result) = checks.next().await {
            if let Some(row) = result {
                verified.push(row);
            }
        }
        Ok(verified)
    };
    let (job, handle) = abortable(work);
    {
        let mut pending = catalog.pending.lock().map_err(|_| OFFLINE)?;
        if pending.len() >= 24 || pending.contains_key(&(request_id, source)) {
            return Err(LIMITED.into());
        }
        pending.insert((request_id, source), handle);
    }
    let result = tokio::time::timeout(Duration::from_secs(12), job).await;
    catalog
        .pending
        .lock()
        .map_err(|_| OFFLINE)?
        .remove(&(request_id, source));
    let rows = result
        .map_err(|_| "Каталог не ответил вовремя. Повторите поиск.")?
        .unwrap_or_else(|_| Ok(Vec::new()))?;
    catalog.remember(&rows);
    Ok(rows)
}

#[tauri::command]
pub fn cancel_catalog(catalog: State<'_, Catalog>, request_id: u32) {
    if let Ok(mut pending) = catalog.pending.lock() {
        pending.retain(|(id, _), handle| {
            if *id == request_id {
                handle.abort();
                false
            } else {
                true
            }
        });
    }
}

#[tauri::command]
pub async fn catalog_link(
    client: State<'_, SearchClient>,
    catalog: State<'_, Catalog>,
    url: String,
) -> Result<Vec<Record>, String> {
    if let Some(source) = provider(&url)
        && (matches!(
            source,
            Provider::Yandex
                | Provider::Ytmusic
                | Provider::Vk
                | Provider::Youtube
                | Provider::Spotify
        ) || source == Provider::Deezer && url.contains("/playlist/"))
    {
        return Ok(catalog.music_page(&client, source, &url).await?.tracks);
    }
    if provider(&url) == Some(Provider::Deezer) && !url.contains("/playlist/") {
        return catalog.deezer_link(&client, &url).await;
    }
    if provider(&url) == Some(Provider::Audiomack) && url.contains("/album/") {
        return Ok(catalog.audiomack_album(&client, &url).await?.tracks);
    }
    if provider(&url) == Some(Provider::Apple) {
        let rows = catalog
            .fetch(&client, Provider::Apple, "", Some(&url))
            .await?;
        catalog.remember(&rows);
        return Ok(rows);
    }
    if let Some(id) = url
        .strip_prefix("https://archive.org/details/")
        .filter(|id| component(id))
    {
        let rows = catalog.archive_item(&client, id).await?;
        catalog.remember(&rows);
        return Ok(rows);
    }
    Ok(vec![catalog.resolve(&client, &url).await?])
}
