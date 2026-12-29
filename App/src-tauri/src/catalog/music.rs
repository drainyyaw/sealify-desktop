use super::{
    editions::{AlbumHint, Edition},
    providers::{endpoint, text},
    *,
};
use dom_query::Document;

pub mod albums;
pub mod popularity;
mod spotify;
pub(crate) mod spotify_window;
mod vk;
pub mod yandex;
mod youtube;

const NO_LIST: &str =
    "Сервис не вернул открытый треклист. Проверьте ссылку и доступность публикации.";
const MAX_ROWS: usize = 100;

#[derive(Serialize)]
pub(crate) struct PlaylistPage {
    pub title: Option<String>,
    pub total: Option<u64>,
    pub next: Option<usize>,
    pub tracks: Vec<Record>,
}

#[tauri::command]
pub async fn playlist_page(
    app: tauri::AppHandle,
    client: State<'_, SearchClient>,
    catalog: State<'_, Catalog>,
    url: String,
    page: usize,
    connected: bool,
) -> Result<PlaylistPage, String> {
    if page >= crate::library::playlists::MAX_TRACKS / MAX_ROWS || url.ends_with('/') {
        return Err(INVALID.into());
    }
    let link = Url::parse(&url).map_err(|_| INVALID)?;
    match provider(&url) {
        Some(Provider::Yandex) if link.path().contains("/playlists/") => {
            yandex::import_page(&catalog, &client, &link, page, connected).await
        }
        Some(Provider::Spotify) if link.path().starts_with("/playlist/") => {
            let id = link.path().strip_prefix("/playlist/").ok_or(INVALID)?;
            if page != 0 {
                return Err(INVALID.into());
            }
            match spotify::playlist(&client, id).await {
                Ok(list) => Ok(list),
                Err(_) => match spotify_window::playlist(&app, id).await {
                    Ok(list) => Ok(list),
                    Err(e) => match crate::account::spotify_token() {
                        Some(token) => spotify::playlist_api(&client, id, &token).await,
                        None => Err(e),
                    },
                },
            }
        }
        _ => Err(INVALID.into()),
    }
}

#[derive(Serialize)]
pub struct MusicPage {
    provider: Provider,
    title: String,
    artist: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    artwork: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    date: Option<String>,
    total: Option<u64>,
    collection: bool,
    #[serde(rename = "widgetPage", skip_serializing_if = "Option::is_none")]
    widget_page: Option<String>,
    pub(super) tracks: Vec<Record>,
}

impl MusicPage {
    fn single(row: Record) -> Self {
        Self {
            provider: row.catalog.provider,
            title: row.title.clone(),
            artist: Some(row.artist.clone()),
            artwork: row.artwork.clone(),
            date: None,
            total: Some(1),
            collection: false,
            widget_page: None,
            tracks: vec![row],
        }
    }
    fn album(data: Edition) -> Self {
        Self {
            provider: data.provider,
            title: data.title,
            artist: Some(data.artist),
            artwork: data.artwork,
            date: (!data.date.is_empty()).then_some(data.date),
            total: Some(data.tracks.len() as u64),
            collection: true,
            widget_page: None,
            tracks: data.tracks,
        }
    }
}

pub(super) fn key(s: &str, min: usize, max: usize) -> bool {
    (min..=max).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
}
pub(super) fn vk_id(s: &str) -> bool {
    s.split_once('_')
        .is_some_and(|(owner, id)| digits(owner.strip_prefix('-').unwrap_or(owner)) && digits(id))
}
fn clock(s: &str) -> Option<u64> {
    let mut parts = s.trim().split(':');
    let mut n = parts.next()?.parse::<u64>().ok()?;
    let mut count = 0;
    for field in parts {
        let value = field.parse::<u64>().ok()?;
        if field.len() != 2 || value >= 60 || n > 1440 {
            return None;
        }
        n = n * 60 + value;
        count += 1;
    }
    ((1..=2).contains(&count) && (1..=86400).contains(&n)).then(|| n * 1000)
}
fn meta(doc: &Document, field: &str) -> Option<String> {
    let value = doc
        .select(&format!("meta[property='og:{field}']"))
        .attr("content")?;
    let s = value.trim();
    (!s.is_empty() && s.len() <= 2048).then(|| s.to_owned())
}

async fn html(client: &SearchClient, url: Url, limit: usize) -> Result<String, String> {
    let response = client.http()?.get(url).send().await.map_err(|_| OFFLINE)?;
    html_response(response, limit).await
}

async fn html_response(mut response: reqwest::Response, limit: usize) -> Result<String, String> {
    match response.status() {
        StatusCode::OK => {}
        StatusCode::TOO_MANY_REQUESTS => return Err(LIMITED.into()),
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => return Err(DENIED.into()),
        _ => return Err(NO_LIST.into()),
    }
    let cp1251 = response
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.to_ascii_lowercase().contains("windows-1251"));
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| OFFLINE)? {
        if bytes.len() + chunk.len() > limit {
            return Err(BAD_RESPONSE.into());
        }
        bytes.extend_from_slice(&chunk);
    }
    if cp1251 {
        return Ok(encoding_rs::WINDOWS_1251.decode(&bytes).0.into_owned());
    }
    String::from_utf8(bytes).map_err(|_| BAD_RESPONSE.into())
}

impl Catalog {
    pub(super) async fn music_page(
        &self,
        client: &SearchClient,
        source: Provider,
        page: &str,
    ) -> Result<MusicPage, String> {
        if provider(page) != Some(source) {
            return Err(INVALID.into());
        }
        let url = Url::parse(page).map_err(|_| INVALID)?;
        match source {
            Provider::Yandex => yandex::page(self, client, &url).await,
            Provider::Vk => vk::page(client, &url).await,
            Provider::Ytmusic => youtube::page(client, &url).await,
            Provider::Youtube => youtube::watch(client, &url).await.map(MusicPage::single),
            Provider::Spotify if url.path().starts_with("/track/") => {
                spotify::page(client, &url).await
            }
            Provider::Deezer if url.path().starts_with("/playlist/") => {
                let id = url.path().trim_start_matches("/playlist/");
                let data = self
                    .json(
                        client,
                        source,
                        endpoint(
                            &format!("https://api.deezer.com/playlist/{id}"),
                            &[("limit", "100")],
                        ),
                    )
                    .await?;
                deezer_playlist(&data, id)
            }
            _ => Err(INVALID.into()),
        }
    }
    pub(super) async fn music_search(
        &self,
        client: &SearchClient,
        source: Provider,
        term: &str,
    ) -> Result<Vec<Record>, String> {
        if term.is_empty() {
            return Err(INVALID.into());
        }
        match source {
            Provider::Yandex => yandex::search(self, client, term).await,
            Provider::Ytmusic => youtube::search(client, term).await,
            Provider::Vk => Err("Вставьте публичную ссылку VK Музыки на плейлист или трек.".into()),
            _ => Err(INVALID.into()),
        }
    }
    pub(super) async fn music_edition(
        &self,
        client: &SearchClient,
        source: Provider,
        artist: &str,
        title: &str,
        hint: Option<&AlbumHint>,
    ) -> Result<Edition, String> {
        match source {
            Provider::Yandex => yandex::edition(self, client, artist, title, hint).await,
            Provider::Ytmusic => youtube::edition(client, artist, title).await,
            _ => Err(INVALID.into()),
        }
    }
}

fn deezer_playlist(data: &Value, id: &str) -> Result<MusicPage, String> {
    if data["public"] != true || data["id"].as_u64().map(|n| n.to_string()).as_deref() != Some(id) {
        return Err(NO_LIST.into());
    }
    let tracks: Vec<_> = data["tracks"]["data"]
        .as_array()
        .ok_or(NO_LIST)?
        .iter()
        .take(MAX_ROWS)
        .filter_map(editions::deezer_track)
        .collect();
    if tracks.is_empty() {
        return Err(NO_LIST.into());
    }
    Ok(MusicPage {
        provider: Provider::Deezer,
        title: text(&data["title"])
            .ok_or(NO_LIST)?
            .chars()
            .take(250)
            .collect(),
        artist: None,
        artwork: None,
        date: None,
        collection: true,
        widget_page: None,
        total: data["nb_tracks"].as_u64(),
        tracks,
    })
}

#[tauri::command]
pub async fn music_link(
    client: State<'_, SearchClient>,
    catalog: State<'_, Catalog>,
    url: String,
) -> Result<MusicPage, String> {
    let source = provider(&url).ok_or(INVALID)?;
    tokio::time::timeout(
        Duration::from_secs(18),
        catalog.music_page(&client, source, &url),
    )
    .await
    .map_err(|_| OFFLINE)?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deezer_public_playlist_keeps_unavailable_credits_without_previews() {
        let mut data = serde_json::json!({"public":true,"id":42,"title":"List","nb_tracks":2,"tracks":{"data":[
            {"id":77,"title":"Song","duration":136,"artist":{"name":"Singer"},"album":{"title":"Album"},"readable":false,"preview":"ignored","isrc":"US-AAA-11-00001"}
        ]}});
        let page = deezer_playlist(&data, "42").unwrap();
        assert_eq!(page.total, Some(2));
        assert_eq!(page.tracks[0].isrc.as_deref(), Some("USAAA1100001"));
        assert!(page.tracks[0].stream.is_none() && page.tracks[0].download.is_none());
        assert!(!serde_json::to_string(&page).unwrap().contains("ignored"));
        assert!(deezer_playlist(&data, "12").is_err());
        data["public"] = false.into();
        assert!(deezer_playlist(&data, "42").is_err());
    }

    #[test]
    fn music_pages_only_accept_canonical_ids() {
        for (page, expected) in [
            (
                "https://music.yandex.ru/album/43964694/track/155796931",
                Provider::Yandex,
            ),
            (
                "https://music.yandex.ru/playlists/ps.4d7be3f1-4621-4a06-8d99-00336ef27d13",
                Provider::Yandex,
            ),
            (
                "https://music.yandex.ru/users/yamusic-daily/playlists/1036",
                Provider::Yandex,
            ),
            (
                "https://music.youtube.com/watch?v=BnPSlU0EimI",
                Provider::Ytmusic,
            ),
            (
                "https://music.youtube.com/playlist?list=OLAK5uy_mMfFzJ4YrA_0bH3-tXrGwXszIkrDvTaaw",
                Provider::Ytmusic,
            ),
            ("https://vk.ru/music/playlist/-147845620_5", Provider::Vk),
            ("https://vk.ru/audio-123_45", Provider::Vk),
        ] {
            assert_eq!(provider(page), Some(expected));
            assert_eq!(media_host(&Url::parse(page).unwrap()), None);
        }
        for page in [
            "https://vk.ru/audio-1_2_private",
            "https://vk.ru/music/playlist/-42_5?key=x",
            "https://vk.ru/other",
            "https://music.yandex.ru/album/name/track/12",
            "https://music.yandex.ru/album/42?token=x",
            "https://music.youtube.com/watch?v=BnPSlU0EimI&list=x",
            "https://music.youtube.com/playlist?list=bad",
            "https://www.youtube.com/watch?list=BnPSlU0EimI",
            "https://music.youtube.com.evil.example/watch?v=BnPSlU0EimI",
        ] {
            assert_eq!(provider(page), None, "{page}");
        }
        assert_eq!(clock("2:34"), Some(154000));
        assert_eq!(clock("2:95"), None);
        assert_eq!(clock("18446744073709551615"), None);
    }

    #[test]
    #[ignore = "live public catalogue metadata, no playback"]
    fn live_music_services() {
        tauri::async_runtime::block_on(async {
            let client = SearchClient::default();
            let catalog = Catalog::default();
            let mut failures = Vec::new();
            for (source, page, min) in [
                (Provider::Vk, "https://vk.ru/music/playlist/-147845620_5", 1),
                (
                    Provider::Deezer,
                    "https://www.deezer.com/playlist/908622995",
                    1,
                ),
                (
                    Provider::Youtube,
                    "https://www.youtube.com/watch?v=BnPSlU0EimI",
                    1,
                ),
                (
                    Provider::Yandex,
                    "https://music.yandex.ru/album/43964694/track/155796931",
                    1,
                ),
                (
                    Provider::Yandex,
                    "https://music.yandex.ru/album/43964694",
                    5,
                ),
                (
                    Provider::Yandex,
                    "https://music.yandex.ru/artist/25156486",
                    1,
                ),
                (
                    Provider::Yandex,
                    "https://music.yandex.ru/playlists/ps.4d7be3f1-4621-4a06-8d99-00336ef27d13",
                    1,
                ),
                (
                    Provider::Ytmusic,
                    "https://music.youtube.com/watch?v=BnPSlU0EimI",
                    1,
                ),
                (
                    Provider::Ytmusic,
                    "https://music.youtube.com/playlist?list=OLAK5uy_kAvJaj7D8seKE0iownsCOZExkhwHWBev0",
                    5,
                ),
            ] {
                match catalog.music_page(&client, source, page).await {
                    Ok(result) => {
                        println!(
                            "{source:?}: {} · {} rows, total {:?}",
                            result.title,
                            result.tracks.len(),
                            result.total
                        );
                        if result.tracks.len() < min {
                            failures.push(page);
                        }
                        assert!(result.tracks.iter().all(|t| !t.catalog.downloadable
                            && t.stream.is_none()
                            && t.download.is_none()
                            && provider(&t.url) == Some(source)));
                    }
                    Err(error) => {
                        println!("{source:?} {error}");
                        failures.push(page);
                    }
                }
            }
            for source in [Provider::Yandex, Provider::Ytmusic] {
                let rows = catalog
                    .music_search(&client, source, "bleood cryn innis coupe")
                    .await;
                println!("{source:?} search: {:?}", rows.as_ref().map(|r| r.len()));
                if !rows.is_ok_and(|r| {
                    r.iter()
                        .any(|t| t.title == "cryn innis coupe" && t.artist == "bleood")
                }) {
                    failures.push("search");
                }
                let album = catalog
                    .music_edition(&client, source, "bleood", "KILL YOUR IDOLS", None)
                    .await;
                println!(
                    "{source:?} edition: {:?}",
                    album.as_ref().map(|a| (&a.title, a.tracks.len()))
                );
                if !album.is_ok_and(|a| a.tracks.len() == 17 && a.tracks[13].title == "2k tip") {
                    failures.push("album");
                }
            }
            assert!(failures.is_empty(), "{failures:?}");
        });
    }
}
