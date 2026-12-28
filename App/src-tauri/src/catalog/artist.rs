use super::{
    providers::{endpoint, text},
    *,
};
use std::collections::{BTreeMap, HashSet};
use std::sync::Arc;
use tokio::sync::OnceCell;

const LOOKUP: &str = "https://itunes.apple.com/lookup";

#[derive(Clone, Serialize)]
pub struct Artist {
    pub(super) id: String,
    pub(super) name: String,
    genre: Option<String>,
}

#[derive(Default)]
pub(super) struct Directory(Mutex<VecDeque<DirectoryEntry>>);

struct DirectoryEntry {
    term: String,
    created: Instant,
    rows: Arc<OnceCell<Vec<Artist>>>,
}

impl Directory {
    fn entry(&self, term: &str) -> Result<Arc<OnceCell<Vec<Artist>>>, String> {
        let key = term.to_lowercase();
        let mut cache = self.0.lock().map_err(|_| OFFLINE)?;
        cache.retain(|item| {
            let empty = item.rows.get().is_some_and(Vec::is_empty);
            item.created.elapsed() < Duration::from_secs(if empty { 30 } else { 300 })
        });
        if let Some(hit) = cache.iter().find(|item| item.term == key) {
            return Ok(hit.rows.clone());
        }
        let rows = Arc::new(OnceCell::new());
        cache.push_front(DirectoryEntry {
            term: key,
            created: Instant::now(),
            rows: rows.clone(),
        });
        cache.truncate(48);
        Ok(rows)
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Credit {
    id: String,
    page: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    artwork: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    album_title: Option<String>,
    title: String,
    artist: String,
    duration_ms: Option<u64>,
    disc: u64,
    number: u64,
}

#[derive(Serialize)]
pub struct Release {
    id: String,
    page: Option<String>,
    title: String,
    date: String,
    artwork: Option<String>,
    count: u64,
    guest: bool,
    tracks: Vec<Credit>,
}

#[derive(Serialize)]
pub struct Discography {
    releases: Vec<Release>,
    limited: bool,
}

fn short(v: &Value) -> Option<String> {
    Some(text(v)?.chars().take(250).collect())
}

fn results(data: &Value) -> Result<&[Value], String> {
    data["results"]
        .as_array()
        .map(Vec::as_slice)
        .ok_or_else(|| BAD_RESPONSE.into())
}

fn cover(value: &Value) -> Option<String> {
    let image = text(value)?.split('?').next()?;
    artwork(image).then(|| image.replace("/100x100bb.", "/500x500bb."))
}

fn credit(row: &Value) -> Option<Credit> {
    if row["kind"] != "song" {
        return None;
    }
    Some(Credit {
        id: row["trackId"].as_u64()?.to_string(),
        page: providers::apple(row).map(|record| record.url),
        artwork: None,
        album_title: None,
        title: short(&row["trackName"])?,
        artist: short(&row["artistName"])?,
        duration_ms: row["trackTimeMillis"]
            .as_u64()
            .filter(|n| (1..=86_400_000).contains(n)),
        disc: row["discNumber"].as_u64().unwrap_or(1),
        number: row["trackNumber"].as_u64().unwrap_or(0),
    })
}

fn release(v: &Value, guest: bool) -> Option<Release> {
    Some(Release {
        id: v["collectionId"].as_u64()?.to_string(),
        page: text(&v["collectionViewUrl"])
            .and_then(|s| s.split('?').next())
            .filter(|s| provider(s) == Some(Provider::Apple))
            .map(str::to_owned),
        title: short(&v["collectionName"])?,
        date: short(&v["releaseDate"])
            .unwrap_or_default()
            .chars()
            .take(10)
            .collect(),
        artwork: cover(&v["artworkUrl100"]),
        count: v["trackCount"].as_u64().unwrap_or(0),
        guest,
        tracks: Vec::new(),
    })
}

fn discography(id: u64, albums: &[Value], songs: &[Value]) -> Discography {
    let mut by_id = BTreeMap::new();
    for album in albums {
        if album["collectionType"] == "Album"
            && album["artistId"].as_u64() == Some(id)
            && let Some(item) = release(album, false)
        {
            by_id.insert(item.id.clone(), item);
        }
    }
    let mut seen = HashSet::new();
    for song in songs {
        let Some(track) = credit(song) else {
            continue;
        };
        let owner = song["collectionArtistId"]
            .as_u64()
            .or_else(|| song["artistId"].as_u64());
        let Some(album) = release(song, owner != Some(id)) else {
            continue;
        };
        if seen.insert(track.id.clone()) {
            by_id
                .entry(album.id.clone())
                .or_insert(album)
                .tracks
                .push(track);
        }
    }
    let mut releases: Vec<_> = by_id.into_values().collect();
    for item in &mut releases {
        item.tracks.sort_by_key(|track| (track.disc, track.number));
        item.count = item.count.max(item.tracks.len() as u64);
    }
    releases.sort_by(|a, b| b.date.cmp(&a.date).then_with(|| a.title.cmp(&b.title)));
    Discography {
        releases,
        limited: albums.len() >= 201 || songs.len() >= 201,
    }
}

impl Catalog {
    pub(super) async fn artists(
        &self,
        client: &SearchClient,
        term: &str,
    ) -> Result<Vec<Artist>, String> {
        let term = term.trim();
        if term.is_empty() || term.chars().count() > 200 {
            return Err(INVALID.into());
        }
        let cell = self.artists.entry(term)?;
        cell.get_or_try_init(|| self.load_artists(client, term))
            .await
            .cloned()
    }

    async fn load_artists(&self, client: &SearchClient, term: &str) -> Result<Vec<Artist>, String> {
        let url = endpoint(
            "https://itunes.apple.com/search",
            &[
                ("term", term),
                ("country", providers::search_country(term)),
                ("entity", "musicArtist"),
                ("limit", "15"),
            ],
        );
        let data = self.json(client, Provider::Apple, url).await?;
        let mut seen = HashSet::new();
        Ok(results(&data)?
            .iter()
            .take(15)
            .filter_map(|v| {
                let id = v["artistId"].as_u64()?;
                if v["wrapperType"] != "artist" || !seen.insert(id) {
                    return None;
                }
                Some(Artist {
                    id: id.to_string(),
                    name: short(&v["artistName"])?,
                    genre: short(&v["primaryGenreName"]),
                })
            })
            .collect())
    }

    async fn lookup(&self, client: &SearchClient, id: &str, entity: &str) -> Result<Value, String> {
        if !digits(id) || id.parse::<u64>().is_err() {
            return Err(INVALID.into());
        }
        let url = endpoint(
            LOOKUP,
            &[
                ("id", id),
                ("entity", entity),
                ("limit", "200"),
                ("country", "us"),
            ],
        );
        self.json(client, Provider::Apple, url).await
    }

    async fn discography(&self, client: &SearchClient, id: &str) -> Result<Discography, String> {
        let artist_id = id.parse::<u64>().map_err(|_| INVALID)?;
        let (albums, songs) = futures_util::future::join(
            self.lookup(client, id, "album"),
            self.lookup(client, id, "song"),
        )
        .await;
        let partial = albums.is_err() || songs.is_err();
        if let (Err(error), Err(_)) = (&albums, &songs) {
            return Err(error.clone());
        }
        let albums = albums
            .as_ref()
            .ok()
            .map(results)
            .transpose()?
            .unwrap_or_default();
        let songs = songs
            .as_ref()
            .ok()
            .map(results)
            .transpose()?
            .unwrap_or_default();
        let mut data = discography(artist_id, albums, songs);
        data.limited |= partial;
        Ok(data)
    }
}

#[tauri::command]
pub async fn artist_search(
    client: State<'_, SearchClient>,
    catalog: State<'_, Catalog>,
    query: String,
) -> Result<Vec<Artist>, String> {
    catalog.artists(&client, &query).await
}

#[tauri::command]
pub async fn artist_samples(
    client: State<'_, SearchClient>,
    catalog: State<'_, Catalog>,
    ids: Vec<String>,
) -> Result<BTreeMap<String, Vec<Credit>>, String> {
    if ids.is_empty()
        || ids.len() > 6
        || ids
            .iter()
            .any(|id| !digits(id) || id.parse::<u64>().is_err())
    {
        return Err(INVALID.into());
    }
    let url = endpoint(
        LOOKUP,
        &[
            ("id", &ids.join(",")),
            ("entity", "song"),
            ("limit", "150"),
            ("country", "us"),
        ],
    );
    let data = catalog.json(&client, Provider::Apple, url).await?;
    Ok(samples(&ids, results(&data)?))
}

fn samples(ids: &[String], rows: &[Value]) -> BTreeMap<String, Vec<Credit>> {
    let mut groups = BTreeMap::<String, Vec<Credit>>::new();
    for row in rows {
        if let Some(id) = row["artistId"].as_u64().map(|n| n.to_string())
            && ids.contains(&id)
            && let Some(mut item) = credit(row)
            && item.duration_ms.is_some()
        {
            let group = groups.entry(id).or_default();
            if group.len() < 150 {
                item.artwork = cover(&row["artworkUrl100"]);
                item.album_title = short(&row["collectionName"]);
                group.push(item);
            }
        }
    }
    groups
}

#[tauri::command]
pub async fn artist_releases(
    client: State<'_, SearchClient>,
    catalog: State<'_, Catalog>,
    id: String,
) -> Result<Discography, String> {
    catalog.discography(&client, &id).await
}

#[tauri::command]
pub async fn release_tracks(
    client: State<'_, SearchClient>,
    catalog: State<'_, Catalog>,
    ids: Vec<String>,
) -> Result<BTreeMap<String, Vec<Credit>>, String> {
    if ids.is_empty()
        || ids.len() > 10
        || ids
            .iter()
            .any(|id| !digits(id) || id.parse::<u64>().is_err())
    {
        return Err(INVALID.into());
    }
    let url = endpoint(
        LOOKUP,
        &[
            ("id", &ids.join(",")),
            ("entity", "song"),
            ("limit", "200"),
            ("country", "us"),
        ],
    );
    let data = catalog.json(&client, Provider::Apple, url).await?;
    Ok(album_tracks(&ids, results(&data)?))
}

fn album_tracks(ids: &[String], rows: &[Value]) -> BTreeMap<String, Vec<Credit>> {
    let mut seen = HashSet::new();
    let mut tracks: BTreeMap<String, Vec<Credit>> = BTreeMap::new();
    for row in rows {
        if let Some(id) = row["collectionId"].as_u64().map(|n| n.to_string())
            && ids.contains(&id)
            && let Some(item) = credit(row)
            && seen.insert((id.clone(), item.id.clone()))
        {
            tracks.entry(id).or_default().push(item);
        }
    }
    for album in tracks.values_mut() {
        album.sort_by_key(|t| (t.disc, t.number));
    }
    tracks
}

#[derive(Serialize)]
pub struct Recordings {
    tracks: Vec<Record>,
    avatar: Option<String>,
    collection: Option<String>,
    more: bool,
}

#[tauri::command]
pub async fn artist_recordings(
    client: State<'_, SearchClient>,
    catalog: State<'_, Catalog>,
    url: String,
    page: u32,
) -> Result<Recordings, String> {
    if !(1..=100).contains(&page) {
        return Err(INVALID.into());
    }
    let mut out = Recordings {
        tracks: vec![],
        avatar: None,
        collection: None,
        more: false,
    };
    match provider(&url).ok_or(INVALID)? {
        Provider::Hearthis => {
            let handle = url.split('/').nth(3).ok_or(INVALID)?;
            let api = endpoint(
                &format!("https://api-v2.hearthis.at/{handle}/"),
                &[
                    ("type", "tracks"),
                    ("count", "100"),
                    ("page", &page.to_string()),
                ],
            );
            let data = catalog.json(&client, Provider::Hearthis, api).await?;
            let rows = data.as_array().ok_or(BAD_RESPONSE)?;
            let prefix = format!("https://hearthis.at/{handle}/");
            out.more = rows.len() >= 100;
            out.tracks = rows
                .iter()
                .filter_map(providers::hearthis)
                .filter(|r| r.url.starts_with(&prefix))
                .take(100)
                .collect();
            out.avatar = cover(&data[0]["user"]["avatar_url"]);
        }
        Provider::Archive if page == 1 => {
            let id = url.split('/').nth(4).ok_or(INVALID)?;
            let api =
                Url::parse(&format!("https://archive.org/metadata/{id}")).map_err(|_| INVALID)?;
            let data = catalog.json(&client, Provider::Archive, api).await?;
            out.tracks = providers::archive(&data, id);
            out.collection = short(&data["metadata"]["title"]);
        }
        _ => return Err(INVALID.into()),
    }
    catalog.remember(&out.tracks);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn artist_requests_share_only_the_same_spelling_and_expire() {
        let cache = Directory::default();
        let rows = cache.entry("The Band").unwrap();
        assert!(Arc::ptr_eq(&rows, &cache.entry("the band").unwrap()));
        assert!(!Arc::ptr_eq(&rows, &cache.entry("theband").unwrap()));
        assert!(rows.set(vec![]).is_ok());
        cache.0.lock().unwrap()[1].created -= Duration::from_secs(31);
        assert!(!Arc::ptr_eq(&rows, &cache.entry("the band").unwrap()));
        for i in 0..60 {
            cache.entry(&format!("Artist {i}")).unwrap();
        }
        assert_eq!(cache.0.lock().unwrap().len(), 48);
    }

    #[test]
    fn sorted_releases_exclude_unrelated_albums_and_private_fields() {
        let album = json!({"collectionType":"Album","collectionId":23,"artistId":7,"collectionName":"Sun","trackCount":2,"artworkUrl100":"https://invalid.example/cover"});
        let mut other = album.clone();
        other["artistId"] = json!(8);
        other["collectionId"] = json!(24);
        let mut b = json!({"kind":"song","artistId":7,"collectionId":23,"collectionName":"Sun","artistName":"Artist","trackId":4,"trackName":"B","trackNumber":2,"previewUrl":"https://invalid.example/audio"});
        let mut a = b.clone();
        a["trackId"] = json!(3);
        a["trackName"] = json!("A");
        a["trackNumber"] = json!(1);
        let mut guest = b.clone();
        guest["artistId"] = json!(8);
        guest["collectionId"] = json!(44);
        guest["trackId"] = json!(10);
        b["discNumber"] = json!(1);
        let result = discography(7, &[album, other], &[b.clone(), a, b, guest]);
        assert_eq!(result.releases.len(), 2);
        let release = &result.releases[0];
        assert_eq!(release.tracks.len(), 2);
        assert_eq!(release.tracks[0].title, "A");
        assert!(result.releases[1].guest);
        assert!(
            !serde_json::to_string(&result)
                .unwrap()
                .contains("invalid.example")
        );
    }

    #[test]
    fn a_guest_track_does_not_transfer_album_ownership() {
        let song = json!({"kind":"song","artistId":7,"collectionArtistId":8,"collectionId":23,
            "collectionName":"DJ Mix","artistName":"Singer","trackId":4,"trackName":"Song"});
        let data = discography(7, &[], &[song]);
        assert!(data.releases[0].guest);
        assert_eq!(data.releases[0].tracks.len(), 1);
    }

    #[test]
    fn namesake_samples_are_grouped_by_artist_id() {
        let song = |artist, track| json!({"kind":"song","artistId":artist,"trackId":track,"artistName":"Same", "trackName":"Example","trackTimeMillis":124000});
        let groups = samples(
            &["21".into(), "22".into()],
            &[song(22, 2), song(21, 1), song(23, 3)],
        );
        assert_eq!(groups.len(), 2);
        assert_eq!(groups["21"][0].id, "1");
        assert_eq!(groups["22"][0].id, "2");
    }

    #[test]
    fn namesake_tracks_keep_their_own_validated_artwork_and_pages() {
        let song = |artist, track, url: &str| json!({"kind":"song","artistId":artist,"trackId":track,"artistName":"Same", "trackName":"Example","trackTimeMillis":124000,"artworkUrl100":url});
        let image = "https://is1-ssl.mzstatic.com/image/thumb/test/100x100bb.jpg";
        let groups = samples(
            &["21".into(), "22".into()],
            &[
                song(21, 1, "https://invalid.example/cover"),
                song(22, 2, ""),
                song(21, 3, image),
                json!({"kind":"song","artistId":21,"trackId":4,"artistName":"Same",
                    "trackName":"Second","trackTimeMillis":135000,"collectionName":"Another EP",
                    "trackViewUrl":"https://music.apple.com/us/album/another/81?i=4",
                    "artworkUrl100":"https://is2-ssl.mzstatic.com/image/thumb/other/100x100bb.jpg"}),
            ],
        );
        assert_eq!(
            groups["21"][1].artwork.as_deref(),
            Some("https://is1-ssl.mzstatic.com/image/thumb/test/500x500bb.jpg")
        );
        assert!(groups["21"][0].artwork.is_none());
        let other = &groups["21"][2];
        assert_eq!(other.album_title.as_deref(), Some("Another EP"));
        assert_eq!(
            other.page.as_deref(),
            Some("https://music.apple.com/us/album/another/81?i=4")
        );
        assert_eq!(
            other.artwork.as_deref(),
            Some("https://is2-ssl.mzstatic.com/image/thumb/other/500x500bb.jpg")
        );
        assert!(groups["22"][0].artwork.is_none());
    }

    #[test]
    fn batch_lookup_keeps_disc_order_and_only_requested_ids() {
        let song = |album, disc, number, id| json!({"kind":"song","artistName":"Artist","trackName":"Song","collectionId":album,"discNumber":disc,"trackNumber":number,"trackId":id});
        let rows = [
            song(11, 2, 1, 20),
            song(11, 1, 4, 19),
            song(12, 1, 1, 30),
            song(13, 1, 2, 31),
            song(12, 1, 1, 30),
        ];
        let grouped = album_tracks(&["11".into(), "12".into()], &rows);
        assert_eq!(grouped.len(), 2);
        assert_eq!(grouped["11"][0].id, "19");
        assert_eq!(grouped["12"].len(), 1);
    }

    #[test]
    #[ignore = "public metadata lookup, no media or login"]
    fn live_discography() {
        tauri::async_runtime::block_on(async {
            let client = SearchClient::default();
            let catalog = Catalog::default();
            let artists = catalog.artists(&client, "bleood").await.unwrap();
            let artist = artists.iter().find(|a| a.name == "bleood").unwrap();
            let data = catalog.discography(&client, &artist.id).await.unwrap();
            let own: Vec<_> = data.releases.iter().filter(|r| !r.guest).collect();
            println!(
                "{}: {} releases, {} tracks, {} guest releases",
                artist.name,
                own.len(),
                own.iter().map(|r| r.tracks.len()).sum::<usize>(),
                data.releases.len() - own.len()
            );
            let hills = own.iter().find(|r| r.id == "6810510239").unwrap();
            assert_eq!(hills.tracks[0].title, "cryn innis coupe");
            assert_eq!(hills.tracks.len(), 5);
            assert_eq!(
                own.iter()
                    .find(|r| r.id == "6826454370")
                    .unwrap()
                    .tracks
                    .len(),
                17
            );
        });
    }
}
