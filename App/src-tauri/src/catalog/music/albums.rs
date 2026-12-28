use super::*;
use std::collections::HashSet;

#[derive(Serialize)]
pub struct AlbumCard {
    pub(super) provider: Provider,
    pub(super) page: String,
    pub(super) title: String,
    pub(super) artist: String,
    pub(super) date: String,
    pub(super) count: Option<u64>,
    pub(super) artwork: Option<String>,
    pub(super) single: bool,
}

fn date(v: &Value) -> String {
    text(v).unwrap_or_default().chars().take(10).collect()
}

fn card(source: Provider, v: &Value) -> Option<AlbumCard> {
    let (page, title, artist, release, count, cover) = match source {
        Provider::Yandex => (
            format!(
                "https://music.yandex.ru/album/{}",
                yandex::number(&v["id"])?
            ),
            yandex::title(v)?,
            yandex::artists(v)?,
            date(&v["releaseDate"]),
            v["trackCount"].as_u64(),
            yandex::cover(v),
        ),
        Provider::Deezer => (
            format!("https://www.deezer.com/album/{}", v["id"].as_u64()?),
            text(&v["title"])?.to_owned(),
            text(&v["artist"]["name"])?.to_owned(),
            date(&v["release_date"]),
            v["nb_tracks"].as_u64(),
            text(&v["cover_medium"]).map(str::to_owned),
        ),
        Provider::Apple if v["collectionType"] == "Album" => {
            let mut url = Url::parse(text(&v["collectionViewUrl"])?).ok()?;
            url.set_query(None);
            if !url.path().contains("/album/")
                || !url
                    .path()
                    .ends_with(&format!("/{}", v["collectionId"].as_u64()?))
            {
                return None;
            }
            (
                url.to_string(),
                text(&v["collectionName"])?.to_owned(),
                text(&v["artistName"])?.to_owned(),
                date(&v["releaseDate"]),
                v["trackCount"].as_u64(),
                text(&v["artworkUrl100"]).map(str::to_owned),
            )
        }
        _ => return None,
    };
    if provider(&page) != Some(source) || count == Some(0) || count.is_some_and(|n| n > 200) {
        return None;
    }
    Some(AlbumCard {
        provider: source,
        page,
        title,
        artist,
        date: release,
        count,
        artwork: cover.filter(|s| artwork(s)),
        single: v["type"] == "single" || v["record_type"] == "single",
    })
}

fn distinct(mut rows: Vec<AlbumCard>) -> Vec<AlbumCard> {
    let mut seen = HashSet::new();
    rows.retain(|item| {
        item.title.chars().count() <= 250
            && item.artist.chars().count() <= 250
            && !item.artist.is_empty()
            && !item.title.is_empty()
            && seen.insert(item.page.clone())
    });
    rows
}

async fn search(
    c: &Catalog,
    client: &SearchClient,
    source: Provider,
    query: &str,
) -> Result<Vec<AlbumCard>, String> {
    let response;
    let items = match source {
        Provider::Yandex => {
            response = yandex::lookup(c, client, query, "album").await?;
            &response["albums"]["results"]
        }
        Provider::Deezer => {
            response = c
                .json(
                    client,
                    source,
                    endpoint(
                        "https://api.deezer.com/search/album",
                        &[("q", query), ("limit", "12")],
                    ),
                )
                .await?;
            &response["data"]
        }
        Provider::Apple => {
            response = c
                .json(
                    client,
                    source,
                    endpoint(
                        "https://itunes.apple.com/search",
                        &[
                            ("term", query),
                            ("country", providers::search_country(query)),
                            ("entity", "album"),
                            ("limit", "12"),
                        ],
                    ),
                )
                .await?;
            &response["results"]
        }
        Provider::Ytmusic => return youtube::albums(client, query).await.map(distinct),
        _ => return Err(INVALID.into()),
    };
    Ok(distinct(
        items
            .as_array()
            .into_iter()
            .flatten()
            .take(12)
            .filter_map(|item| card(source, item))
            .collect(),
    ))
}

#[tauri::command]
pub async fn album_search(
    client: State<'_, SearchClient>,
    catalog: State<'_, Catalog>,
    source: Provider,
    query: String,
) -> Result<Vec<AlbumCard>, String> {
    let query = query.trim();
    if query.is_empty() || query.chars().count() > 250 {
        return Err(INVALID.into());
    }
    tokio::time::timeout(
        Duration::from_secs(10),
        search(&catalog, &client, source, query),
    )
    .await
    .map_err(|_| OFFLINE)?
}

#[derive(Serialize)]
struct ArtistChoice {
    id: String,
    name: String,
    genre: Option<String>,
    count: Option<u64>,
}

#[derive(Serialize, Default)]
pub struct ArtistAlbums {
    id: Option<String>,
    choices: Vec<ArtistChoice>,
    releases: Vec<AlbumCard>,
    next: Option<u32>,
}

fn artist_choices(data: &Value, name: &str) -> Vec<ArtistChoice> {
    let key = yandex::album_key(name);
    let mut seen = HashSet::new();
    data["artists"]["results"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|a| {
            let name = text(&a["name"])?;
            let id = yandex::number(&a["id"])?;
            if yandex::album_key(name) != key || !seen.insert(id.clone()) {
                return None;
            }
            Some(ArtistChoice {
                id,
                name: name.to_owned(),
                genre: text(&a["genres"][0]).map(str::to_owned),
                count: a["counts"]["directAlbums"].as_u64(),
            })
        })
        .take(20)
        .collect()
}

fn artist_page(data: &Value, id: &str, page: u32) -> Result<ArtistAlbums, String> {
    let albums = data["albums"].as_array().ok_or(NO_LIST)?;
    let pager = &data["pager"];
    if pager["page"].as_u64().is_some_and(|n| n != u64::from(page)) || albums.len() > 100 {
        return Err(BAD_RESPONSE.into());
    }
    let size = pager["perPage"]
        .as_u64()
        .filter(|n| (1..=100).contains(n))
        .unwrap_or(100);
    let more = pager["total"]
        .as_u64()
        .map_or(albums.len() == size as usize, |n| {
            u64::from(page) * size + (albums.len() as u64) < n
        });
    let releases = albums
        .iter()
        .filter(|a| {
            a["artists"].as_array().is_some_and(|credits| {
                credits
                    .iter()
                    .any(|artist| yandex::number(&artist["id"]).as_deref() == Some(id))
            })
        })
        .filter_map(|a| card(Provider::Yandex, a))
        .collect();
    Ok(ArtistAlbums {
        id: Some(id.to_owned()),
        releases: distinct(releases),
        next: (!albums.is_empty() && more && page < 999).then_some(page + 1),
        ..Default::default()
    })
}

async fn discography(
    c: &Catalog,
    client: &SearchClient,
    name: &str,
    id: Option<String>,
    page: u32,
) -> Result<ArtistAlbums, String> {
    let id = if let Some(id) = id {
        id
    } else {
        let people = yandex::lookup(c, client, name, "artist").await?;
        let mut choices = artist_choices(&people, name);
        if choices.len() != 1 {
            return Ok(ArtistAlbums {
                choices,
                ..Default::default()
            });
        }
        choices.remove(0).id
    };
    let data = yandex::get(
        c,
        client,
        &format!("artists/{id}/direct-albums"),
        &[("page", &page.to_string()), ("page-size", "100")],
    )
    .await?;
    artist_page(&data, &id, page)
}

#[tauri::command]
pub async fn yandex_releases(
    client: State<'_, SearchClient>,
    catalog: State<'_, Catalog>,
    artist: String,
    id: Option<String>,
    page: Option<u32>,
) -> Result<ArtistAlbums, String> {
    let name = artist.trim();
    let page = page.unwrap_or_default();
    if name.is_empty()
        || name.chars().count() > 200
        || page > 999
        || (page > 0 && id.is_none())
        || id
            .as_deref()
            .is_some_and(|s| !digits(s) || s.starts_with('0'))
    {
        return Err(INVALID.into());
    }
    tokio::time::timeout(
        Duration::from_secs(12),
        discography(&catalog, &client, name, id, page),
    )
    .await
    .map_err(|_| OFFLINE)?
}

fn deezer_owner(data: &Value, name: &str) -> Option<u64> {
    let key = yandex::album_key(name);
    let ids: HashSet<_> = data["data"]
        .as_array()?
        .iter()
        .filter(|a| text(&a["name"]).is_some_and(|s| yandex::album_key(s) == key))
        .filter_map(|a| a["id"].as_u64().filter(|n| *n > 0))
        .collect();
    (ids.len() == 1).then(|| *ids.iter().next().unwrap())
}

async fn deezer_artist(
    c: &Catalog,
    client: &SearchClient,
    artist: &str,
) -> Result<Option<u64>, String> {
    let people = c
        .json(
            client,
            Provider::Deezer,
            endpoint(
                "https://api.deezer.com/search/artist",
                &[("q", artist), ("limit", "25")],
            ),
        )
        .await?;
    Ok(deezer_owner(&people, artist))
}

pub(in crate::catalog) async fn similar_artists(
    c: &Catalog,
    client: &SearchClient,
    artist: &str,
) -> Result<Vec<Record>, String> {
    let Some(id) = deezer_artist(c, client, artist).await? else {
        return Ok(vec![]);
    };
    let data = c
        .json(
            client,
            Provider::Deezer,
            endpoint(
                &format!("https://api.deezer.com/artist/{id}/related"),
                &[("limit", "6")],
            ),
        )
        .await?;
    let mut seen = HashSet::from([id, 0]);
    let artists = data["data"]
        .as_array()
        .ok_or(BAD_RESPONSE)?
        .iter()
        .filter_map(|row| row["id"].as_u64())
        .filter(|n| seen.insert(*n))
        .take(3)
        .collect::<Vec<_>>();
    let mut groups = stream::iter(artists)
        .map(|other| async move {
            let page = endpoint(
                &format!("https://api.deezer.com/artist/{other}/top"),
                &[("limit", "4")],
            );
            let data = c.json(client, Provider::Deezer, page).await.ok()?;
            Some(
                data["data"]
                    .as_array()?
                    .iter()
                    .filter(|row| row["artist"]["id"].as_u64() == Some(other))
                    .filter_map(editions::deezer_track)
                    .take(3)
                    .collect::<Vec<_>>(),
            )
        })
        .buffered(2);
    let mut rows = Vec::new();
    while let Some(group) = groups.next().await {
        if let Some(group) = group {
            rows.extend(group);
        }
    }
    Ok(rows)
}

async fn deezer_discography(
    c: &Catalog,
    client: &SearchClient,
    artist: &str,
    mut id: Option<u64>,
    page: u32,
) -> Result<ArtistAlbums, String> {
    if id.is_none() {
        id = deezer_artist(c, client, artist).await?;
    }
    let Some(id) = id else {
        return Ok(ArtistAlbums::default());
    };
    let mut data = c
        .json(
            client,
            Provider::Deezer,
            endpoint(
                &format!("https://api.deezer.com/artist/{id}/albums"),
                &[("index", &(page * 100).to_string()), ("limit", "100")],
            ),
        )
        .await?;
    let more = data["next"].is_string();
    let rows = data["data"].as_array_mut().ok_or(BAD_RESPONSE)?;
    let mut releases = Vec::new();
    for row in rows.iter_mut().take(100) {
        if !row.is_object()
            || row["artist"]["id"].as_u64().is_some_and(|n| n != id)
            || !matches!(text(&row["record_type"]), Some("album" | "ep" | "single"))
        {
            continue;
        }
        row["artist"] = serde_json::json!({"name":artist});
        if let Some(item) = card(Provider::Deezer, row) {
            releases.push(item);
        }
    }
    Ok(ArtistAlbums {
        id: Some(id.to_string()),
        releases: distinct(releases),
        next: (more && !rows.is_empty() && page < 999).then_some(page + 1),
        ..Default::default()
    })
}

#[tauri::command]
pub async fn deezer_releases(
    client: State<'_, SearchClient>,
    catalog: State<'_, Catalog>,
    artist: String,
    id: Option<String>,
    page: u32,
) -> Result<ArtistAlbums, String> {
    let artist = artist.trim();
    let id = id
        .as_deref()
        .map(str::parse::<u64>)
        .transpose()
        .map_err(|_| INVALID)?;
    if artist.is_empty()
        || artist.chars().count() > 200
        || page > 999
        || id == Some(0)
        || (page > 0) != id.is_some()
    {
        return Err(INVALID.into());
    }
    tokio::time::timeout(
        Duration::from_secs(12),
        deezer_discography(&catalog, &client, artist, id, page),
    )
    .await
    .map_err(|_| OFFLINE)?
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn deezer_releases_require_a_unique_artist() {
        let mut data = json!({"data":[{"id":7,"name":"Artist & Guest"},{"id":8,"name":"Artist"}]});
        assert_eq!(deezer_owner(&data, "artist"), Some(8));
        data["data"][0]["name"] = json!("ARTIST");
        assert_eq!(deezer_owner(&data, "artist"), None);
    }
    #[test]
    fn namesakes_are_separate_candidates() {
        let mut result =
            json!({"artists":{"results":[{"name":"Пример","id":5},{"name":"Пример 2","id":7}]}});
        assert_eq!(artist_choices(&result, "пример")[0].id, "5");
        result["artists"]["results"][1]["name"] = json!("пример");
        assert_eq!(artist_choices(&result, "Пример").len(), 2);
    }
    #[test]
    fn direct_albums_include_joint_credits_and_continue_past_page_three() {
        let album = json!({"id":42,"title":"Joint", "trackCount":2,"artists":[{"name":"Guest","id":3},{"name":"Owner","id":"8"}]});
        let mut data =
            json!({"albums":[album.clone(),album],"pager":{"page":2,"perPage":2,"total":7}});
        let result = artist_page(&data, "8", 2).unwrap();
        assert_eq!(result.releases.len(), 1);
        assert_eq!(result.next, Some(3));
        assert!(artist_page(&data, "8", 3).is_err());
        assert!(artist_page(&data, "9", 2).unwrap().releases.is_empty());
        data["pager"]["total"] = json!(6);
        assert_eq!(artist_page(&data, "8", 2).unwrap().next, None);
    }
    #[test]
    fn album_cards_keep_only_public_metadata() {
        let mut data = json!({"id":38330630,"title":"paradox","artists":[{"name":"мистер модератор"}],"trackCount":7,"releaseDate":"2025-09-19T00:00:00+03:00","coverUri":"other.example/%%","preview":"ignored"});
        let album = card(Provider::Yandex, &data).unwrap();
        assert_eq!(album.page, "https://music.yandex.ru/album/38330630");
        assert_eq!(album.date, "2025-09-19");
        assert!(album.artwork.is_none());
        assert!(!serde_json::to_string(&album).unwrap().contains("ignored"));
        data["id"] = json!("123/track/44");
        assert!(card(Provider::Yandex, &data).is_none());
        let mut apple = json!({"collectionId":42,"collectionName":"Sun","collectionType":"Album","artistName":"Demo","collectionViewUrl":"https://music.apple.com/us/album/sun/42?uo=4"});
        assert_eq!(
            card(Provider::Apple, &apple).unwrap().page,
            "https://music.apple.com/us/album/sun/42"
        );
        apple["collectionViewUrl"] = json!("https://example.org/us/album/sun/42");
        assert!(card(Provider::Apple, &apple).is_none());
    }
}
