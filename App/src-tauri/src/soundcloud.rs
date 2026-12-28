use std::{
    collections::{HashMap, HashSet},
    sync::{Mutex, OnceLock},
    time::Duration,
};

use dom_query::Document;
use futures_util::future::{AbortHandle, abortable};
use reqwest::{Client, StatusCode, Url, redirect::Policy};
use serde::Serialize;

pub mod details;
pub mod sets;

const MAX_PAGE_SIZE: usize = 1024 * 1024;
const MAX_TRACKS: usize = 10;
const BAD_PAGE: &str =
    "Не удалось прочитать результаты SoundCloud. Попробуйте прямую ссылку на трек.";
pub(crate) const CONNECTION_ERROR: &str =
    "Не удалось подключиться к SoundCloud. Проверьте сеть и повторите поиск.";

#[derive(Default)]
pub struct SearchClient {
    client: OnceLock<Result<Client, String>>,
    active: Mutex<HashMap<u32, AbortHandle>>,
}

#[derive(Debug, Serialize, PartialEq)]
pub struct SearchHit {
    url: String,
    title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    artist: Option<String>,
    pub(crate) handle: String,
}

fn search_url(query: &str) -> Result<Url, String> {
    let query = query.trim();
    if query.is_empty() || query.chars().count() > 200 {
        return Err("Введите от 1 до 200 символов для поиска".into());
    }
    let mut url = Url::parse("https://m.soundcloud.com/search/sounds").unwrap();
    url.query_pairs_mut().append_pair("q", query);
    Ok(url)
}

pub(crate) fn track_link(href: &str) -> Option<(String, String)> {
    let base = Url::parse("https://soundcloud.com/").unwrap();
    let url = base.join(href).ok()?;
    if url.origin() != base.origin() || !url.username().is_empty() || url.password().is_some() {
        return None;
    }
    let mut path = url.path().trim_matches('/').split('/');
    let handle = path.next()?;
    let slug = path.next()?;
    if path.next().is_some()
        || handle.is_empty()
        || slug.is_empty()
        || matches!(
            handle,
            "search"
                | "discover"
                | "you"
                | "settings"
                | "stations"
                | "charts"
                | "pages"
                | "popular"
                | "stream"
                | "upload"
                | "connect"
        )
        || matches!(
            slug,
            "tracks"
                | "albums"
                | "reposts"
                | "sets"
                | "likes"
                | "followers"
                | "following"
                | "comments"
                | "popular-tracks"
        )
        || url.path().to_ascii_lowercase().contains("%2f")
    {
        return None;
    }
    Some((
        format!("https://soundcloud.com/{handle}/{slug}"),
        handle.to_owned(),
    ))
}

fn parse_results(html: &str) -> Result<Vec<SearchHit>, String> {
    let doc = Document::from(html);
    let tab = doc.select("#search-results-tabs-panel-Tracks");
    if !tab.is_empty() {
        let items = tab.select("a[data-testid='cell-entity-link'][href][aria-label]");
        if items.is_empty() && tab.select("h2").text().contains("nothing matches") {
            return Ok(Vec::new());
        }
        return headings(items, true);
    }
    let items = doc.select("noscript li h2 a[href]");
    if items.is_empty() && !doc.select("noscript a[href='/search/sounds']").is_empty() {
        return Ok(Vec::new());
    }
    headings(items, false)
}

fn headings(items: dom_query::Selection<'_>, mobile: bool) -> Result<Vec<SearchHit>, String> {
    let mut seen = HashSet::new();
    let mut tracks = Vec::new();
    for item in items.iter() {
        let Some((url, handle)) = item.attr("href").and_then(|href| track_link(&href)) else {
            continue;
        };
        let label = if mobile {
            item.attr("aria-label").unwrap_or_default().to_string()
        } else {
            item.text().to_string()
        };
        let title = label.split_whitespace().collect::<Vec<_>>().join(" ");
        if title.is_empty() || !seen.insert(url.clone()) {
            continue;
        }
        let artist = mobile
            .then(|| {
                item.select("[class*='CellSubtitle']")
                    .text()
                    .trim()
                    .chars()
                    .take(200)
                    .collect::<String>()
            })
            .filter(|name| !name.is_empty());
        tracks.push(SearchHit {
            url,
            title,
            artist,
            handle,
        });
        if tracks.len() == MAX_TRACKS {
            break;
        }
    }
    if tracks.is_empty() {
        return Err(BAD_PAGE.into());
    }
    Ok(tracks)
}

fn recommended_url(track: &str) -> Result<Url, String> {
    let (canonical, _) = track_link(track).ok_or(BAD_PAGE)?;
    if canonical != track || track.len() > 1024 {
        return Err(BAD_PAGE.into());
    }
    Url::parse(&format!("{canonical}/recommended")).map_err(|_| BAD_PAGE.into())
}

fn parse_recommended(html: &str) -> Result<Vec<SearchHit>, String> {
    let doc = Document::from(html);
    let items = doc.select("noscript article section article h2 a[itemprop='url'][href]");
    if items.is_empty() && !doc.select("noscript article section > h2").is_empty() {
        return Ok(Vec::new());
    }
    headings(items, false)
}

impl SearchClient {
    pub(crate) fn http(&self) -> Result<&Client, String> {
        self.client
            .get_or_init(|| {
                Client::builder()
                    .user_agent(concat!("Sealify/", env!("CARGO_PKG_VERSION")))
                    .redirect(Policy::none())
                    .connect_timeout(Duration::from_secs(5))
                    .timeout(Duration::from_secs(12))
                    .build()
                    .map_err(|_| CONNECTION_ERROR.to_owned())
            })
            .as_ref()
            .map_err(Clone::clone)
    }

    pub(crate) async fn document(&self, url: Url, limit: usize) -> Result<String, String> {
        let client = self.http()?;
        for attempt in 0..2 {
            if attempt != 0 {
                tokio::time::sleep(Duration::from_millis(240)).await;
            }
            let mut response = match client.get(url.clone()).send().await {
                Ok(response) if response.status().is_server_error() && attempt == 0 => continue,
                Ok(response) => response,
                Err(_) if attempt == 0 => continue,
                Err(error) if error.is_timeout() => {
                    return Err("SoundCloud не ответил вовремя. Повторите запрос.".into());
                }
                Err(_) => return Err(CONNECTION_ERROR.into()),
            };
            match response.status() {
                StatusCode::OK => {}
                StatusCode::TOO_MANY_REQUESTS => {
                    return Err(
                        "SoundCloud ограничил частоту запросов. Повторите поиск позже.".into(),
                    );
                }
                StatusCode::FORBIDDEN | StatusCode::UNAUTHORIZED => {
                    return Err(
                        "SoundCloud ограничил доступ к поиску. Попробуйте прямую ссылку на трек."
                            .into(),
                    );
                }
                _ => {
                    return Err(format!(
                        "Поиск SoundCloud временно недоступен ({}).",
                        response.status()
                    ));
                }
            }
            let mut page = Vec::new();
            loop {
                match response.chunk().await {
                    Ok(Some(chunk)) if page.len() + chunk.len() <= limit => {
                        page.extend_from_slice(&chunk)
                    }
                    Ok(Some(_)) => return Err("Ответ SoundCloud слишком большой".into()),
                    Ok(None) => return String::from_utf8(page).map_err(|_| BAD_PAGE.into()),
                    Err(_) => break,
                }
            }
        }
        Err(CONNECTION_ERROR.into())
    }

    pub(crate) async fn tracks(&self, query: &str) -> Result<Vec<SearchHit>, String> {
        let mut url = search_url(query)?;
        let page = self.document(url.clone(), MAX_PAGE_SIZE).await?;
        match parse_results(&page) {
            Ok(rows) => Ok(rows),
            Err(_) => {
                url.set_host(Some("soundcloud.com")).map_err(|_| BAD_PAGE)?;
                let encoded = url.query().unwrap_or_default().replace('+', "%20");
                url.set_query(Some(&encoded));
                parse_results(&self.document(url, MAX_PAGE_SIZE).await?)
            }
        }
    }
}

#[tauri::command]
pub async fn related_tracks(
    url: String,
    client: tauri::State<'_, SearchClient>,
) -> Result<Vec<SearchHit>, String> {
    let page = client
        .document(recommended_url(&url)?, MAX_PAGE_SIZE)
        .await?;
    parse_recommended(&page)
}

#[tauri::command]
pub async fn search(
    query: String,
    request_id: u32,
    client: tauri::State<'_, SearchClient>,
) -> Result<Vec<SearchHit>, String> {
    let (work, handle) = abortable(client.tracks(&query));
    {
        let mut active = client.active.lock().map_err(|_| CONNECTION_ERROR)?;
        if active.len() >= 8 || active.contains_key(&request_id) {
            return Err("Слишком много запросов поиска. Попробуйте ещё раз.".into());
        }
        active.insert(request_id, handle);
    }
    let response = tokio::time::timeout(Duration::from_secs(12), work).await;
    let mut active = client.active.lock().map_err(|_| CONNECTION_ERROR)?;
    active.remove(&request_id);
    response
        .map_err(|_| "SoundCloud не ответил вовремя. Повторите запрос.")?
        .unwrap_or_else(|_| Ok(Vec::new()))
}

#[tauri::command]
pub fn cancel_search(request_id: u32, client: tauri::State<'_, SearchClient>) {
    if let Ok(mut active) = client.active.lock()
        && let Some(handle) = active.remove(&request_id)
    {
        handle.abort();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_canonical_tracks_can_request_recommendations() {
        let url = recommended_url("https://soundcloud.com/artist/name").unwrap();
        assert_eq!(
            url.as_str(),
            "https://soundcloud.com/artist/name/recommended"
        );
        for url in [
            "https://example.org/artist/name",
            "https://soundcloud.com/search/sounds",
            "https://soundcloud.com/artist/song?other=1",
            "https://soundcloud.com/artist/sets/album",
            "https://soundcloud.com/artist/song/related",
            "/artist/song",
        ] {
            assert!(recommended_url(url).is_err(), "{url}");
        }
    }

    #[test]
    fn recommended_uses_only_nested_track_headings() {
        let rows = parse_recommended(r#"<body><noscript><article>
          <header><h1><a itemprop="url" href="/seed/song">Seed</a></h1></header>
          <section><h2>Recommended tracks</h2>
            <article><h2><a itemprop="url" href="/first/title">A &amp; B</a> by <a href="/first">First</a></h2></article>
            <article><h2><a itemprop="url" href="/first/title?in=abc">Duplicate</a></h2></article>
            <article><h2><a itemprop="url" href="//example.org/a/b">External</a></h2></article>
            <article><h2><a itemprop="url" href="/second/song">Second</a></h2></article>
          </section></article></noscript></body>"#).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].title, "A & B");
        assert_eq!(rows[1].handle, "second");
        assert!(parse_recommended("<html>Unavailable</html>").is_err());
    }

    #[test]
    fn search_is_one_encoded_parameter() {
        let url = search_url("  снег & ice #2  ").unwrap();
        assert_eq!(url.host_str(), Some("m.soundcloud.com"));
        assert_eq!(url.query_pairs().count(), 1);
        assert_eq!(url.query_pairs().next().unwrap().1, "снег & ice #2");
        assert_eq!(url.path(), "/search/sounds");
        assert!(search_url(" ").is_err());
        assert!(search_url(&"x".repeat(201)).is_err());
    }

    #[test]
    fn reads_only_public_track_cells_without_ranking_metadata_in_titles() {
        let rows = parse_results(r#"<main>
          <a href="/outside/track" data-testid="cell-entity-link" aria-label="Other"></a>
          <div id="search-results-tabs-panel-Tracks">
            <a href="/real/ice?in=search" data-testid="cell-entity-link" aria-label="Лёд &amp;  снег">
              <div class="Information_CellSubtitle__id">Кино</div><div>3:45</div></a>
            <a href="/real/ice" data-testid="cell-entity-link" aria-label="Duplicate"></a>
            <a href="/real/sets/album" data-testid="cell-entity-link" aria-label="Album"></a>
            <a href="https://example.org/a/b" data-testid="cell-entity-link" aria-label="Who"></a>
          </div></main>"#).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].title, "Лёд & снег");
        assert_eq!(rows[0].artist.as_deref(), Some("Кино"));
        assert_eq!(rows[0].url, "https://soundcloud.com/real/ice");
        assert!(parse_results(r#"<div id="search-results-tabs-panel-Tracks"><h2>Sorry, nothing matches your search.</h2></div>"#).unwrap().is_empty());
    }

    #[test]
    fn only_public_track_pages_are_forwarded() {
        for url in [
            "/search/sounds?q=x",
            "/artist/sets",
            "/user/song/s-abcd",
            "//example.org/a/b",
            "https://user@soundcloud.com/a/b",
            "http://soundcloud.com/a/b",
            "/artist/song%2fsecret",
        ] {
            assert_eq!(track_link(url), None, "{url}");
        }
    }

    #[test]
    fn renders_only_normalized_unique_track_headings_in_rank_order() {
        let tracks = parse_results(r#"<body>
          <noscript><ul><li><a href="/search/sounds">Tracks</a></li></ul>
          <ul>
            <li><h2><a href="/crowlyy/mild-high-club-homage-slowed?in=test">Mild High Club - Homage (Slowed)</a></h2></li>
            <li><h2><a href="https://soundcloud.com/crowlyy/mild-high-club-homage-slowed#t=3">Duplicate</a></h2></li>
            <li><h2><a href="/other/sets/playlist">Playlist</a></h2></li>
            <li><h2><a href="/name/track">Зима &amp; <b>снег</b></a></h2></li>
          </ul></noscript><ul><li><h2><a href="/other/song">Unrelated</a></h2></li></ul></body>"#).unwrap();
        assert_eq!(tracks.len(), 2);
        assert_eq!(tracks[0].handle, "crowlyy");
        assert_eq!(
            tracks[0].url,
            "https://soundcloud.com/crowlyy/mild-high-club-homage-slowed"
        );
        assert_eq!(tracks[1].title, "Зима & снег");
    }

    #[test]
    fn distinguishes_no_results_from_changed_markup() {
        let empty = r#"<body><noscript><ul><li><a href="/search/sounds">Tracks</a></li></ul></noscript></body>"#;
        assert!(parse_results(empty).unwrap().is_empty());
        assert!(parse_results("<html>Unavailable</html>").is_err());
    }

    #[test]
    #[ignore = "live SoundCloud query; requires internet access"]
    fn public_search() {
        let client = SearchClient::default();
        let hits = tauri::async_runtime::block_on(client.tracks("crowlyy")).unwrap();
        println!("{} hits; first: {:?}", hits.len(), hits.first());
        assert!(!hits.is_empty());
    }

    #[test]
    #[ignore = "live public SoundCloud search for songs in Cyrillic"]
    fn public_song_search() {
        let client = SearchClient::default();
        for (term, title) in [
            ("Кино — Группа крови", "группа крови"),
            ("Звезда по имени Солнце", "звезда по имени солнце"),
            ("Скриптонит положение", "положение"),
        ] {
            let rows = tauri::async_runtime::block_on(client.tracks(term)).unwrap();
            println!("{term}: {} hits; first: {:?}", rows.len(), rows.first());
            assert!(
                rows.iter()
                    .any(|hit| hit.title.to_lowercase().contains(title))
            );
        }
    }
}
