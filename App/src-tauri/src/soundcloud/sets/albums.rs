use super::{MAX_PAGE_SIZE, SearchClient, SetIndex, Url, page_props, set_index, set_path, text};
use crate::{catalog, feeds::valid_handle};
use serde::Serialize;
use serde_json::Value;
use std::{collections::HashSet, time::Duration};
use tauri::State;

const ERROR: &str = "Не удалось прочитать альбомы SoundCloud.";

#[derive(Serialize)]
struct Album {
    page: String,
    artwork: Option<String>,
    date: String,
    ep: bool,
    single: bool,
    #[serde(flatten)]
    index: SetIndex,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Discography {
    user_id: String,
    artist: String,
    releases: Vec<Album>,
    limited: bool,
}

fn parse(props: &Value, handle: &str) -> Option<Discography> {
    let owner = props["userUrn"].as_str()?;
    let entities = &props["initialStoreState"]["entities"];
    let user = &entities["users"][owner]["data"];
    let uid = user["id"].as_u64()?;
    let collection = &entities["albumsCollections"][owner]["data"];
    if uid == 0
        || owner != format!("soundcloud:users:{uid}")
        || user["permalink"] != handle
        || user["permalink_url"] != format!("https://soundcloud.com/{handle}")
        || collection["id"] != owner
    {
        return None;
    }
    let items = collection["collection"].as_array()?;
    let mut result = Discography {
        user_id: uid.to_string(),
        artist: text(&user["username"], 200)?,
        releases: vec![],
        limited: items.len() > 100 || collection["next_href"].is_string(),
    };
    let mut seen = HashSet::new();
    let mut budget = 2000;
    for urn in items.iter().take(100).filter_map(Value::as_str) {
        let row = &entities["playlists"][urn]["data"];
        let Some(page) = row["permalink_url"].as_str() else {
            continue;
        };
        if row["is_album"] != true
            || row["user_id"] != uid
            || row["user"] != owner
            || row["urn"] != urn
            || set_path(page).and_then(|path| path.split('/').next()) != Some(handle)
            || !seen.insert(page)
        {
            continue;
        }
        let Some(slots) = row["tracks"].as_array() else {
            continue;
        };
        if slots.is_empty()
            || slots.len() > budget
            || row["track_count"].as_u64() != Some(slots.len() as u64)
        {
            result.limited = true;
            continue;
        }
        let Some(index) = set_index(entities, urn, page) else {
            continue;
        };
        budget -= slots.len();
        let artwork = row["artwork_url"]
            .as_str()
            .filter(|s| {
                s.starts_with("https://i1.sndcdn.com/") && !s.contains('?') && catalog::artwork(s)
            })
            .map(str::to_owned)
            .or_else(|| index.tracks.first()?.artwork.clone());
        let date = ["release_date", "display_date", "created_at"]
            .iter()
            .find_map(|key| text(&row[*key], 10))
            .unwrap_or_default();
        result.releases.push(Album {
            page: page.into(),
            artwork,
            date,
            ep: row["set_type"] == "ep",
            single: row["set_type"] == "single",
            index,
        });
    }
    Some(result)
}

#[derive(Serialize)]
pub struct TopTrack {
    position: usize,
    #[serde(flatten)]
    track: super::PublicTrack,
}

fn popular(props: &Value, handle: &str) -> Option<Vec<TopTrack>> {
    let owner = props["userUrn"].as_str()?;
    let entities = &props["initialStoreState"]["entities"];
    let user = &entities["users"][owner]["data"];
    let collection = &entities["topTracksCollections"][owner]["data"];
    if user["permalink"] != handle
        || owner != format!("soundcloud:users:{}", user["id"].as_u64()?)
        || collection["id"] != owner
    {
        return None;
    }
    Some(
        collection["collection"]
            .as_array()?
            .iter()
            .take(100)
            .enumerate()
            .filter_map(|(index, entry)| {
                let urn = entry.as_str()?;
                if entities["tracks"][urn]["data"]["user"] != owner {
                    return None;
                }
                let id = urn.strip_prefix("soundcloud:tracks:")?.parse().ok()?;
                let track = super::public_track(entities, id)?;
                Some(TopTrack {
                    position: index + 1,
                    track,
                })
            })
            .collect(),
    )
}

#[tauri::command]
pub async fn soundcloud_top(
    client: State<'_, SearchClient>,
    handle: String,
) -> Result<Vec<TopTrack>, String> {
    if !valid_handle(&handle) {
        return Err(ERROR.into());
    }
    let url = Url::parse(&format!("https://m.soundcloud.com/{handle}/popular-tracks"))
        .map_err(|_| ERROR)?;
    let html = tokio::time::timeout(
        Duration::from_secs(12),
        client.document(url, 4 * MAX_PAGE_SIZE),
    )
    .await
    .map_err(|_| ERROR)??;
    page_props(&html)
        .and_then(|props| popular(&props, &handle))
        .ok_or_else(|| ERROR.into())
}

async fn fetch(client: &SearchClient, handle: &str) -> Result<Discography, String> {
    if !valid_handle(handle) {
        return Err(ERROR.into());
    }
    let url =
        Url::parse(&format!("https://m.soundcloud.com/{handle}/albums")).map_err(|_| ERROR)?;
    let html = client.document(url, 4 * MAX_PAGE_SIZE).await?;
    page_props(&html)
        .and_then(|props| parse(&props, handle))
        .ok_or_else(|| ERROR.into())
}

#[tauri::command]
pub async fn soundcloud_releases(
    client: State<'_, SearchClient>,
    handle: String,
) -> Result<Discography, String> {
    tokio::time::timeout(Duration::from_secs(14), fetch(&client, &handle))
        .await
        .map_err(|_| ERROR)?
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn soundcloud_releases_belong_to_the_requested_account() {
        let owner = "soundcloud:users:6";
        let urn = "soundcloud:playlists:18";
        let data = json!({"userUrn":owner,"initialStoreState":{"entities":{
            "users":{(owner):{"data":{"id":6,"username":"Artist","permalink":"band","permalink_url":"https://soundcloud.com/band"}}},
            "albumsCollections":{(owner):{"data":{"id":owner,"collection":[urn,urn],"next_href":"ignored"}}},
            "playlists":{(urn):{"data":{"id":18,"urn":urn,"user_id":6,"user":owner,"is_album":true,"kind":"playlist","set_type":"ep",
                "permalink_url":"https://soundcloud.com/band/sets/sun","title":"Sun","public":true,"sharing":"public","embeddable_by":"all",
                "track_count":2,"tracks":["soundcloud:tracks:52","soundcloud:tracks:3"],"created_at":"2025-06-20T00:00:00Z","artwork_url":"https://example.org/ignored"}}}
        }}});
        let disc = parse(&data, "band").unwrap();
        assert!(disc.limited && disc.releases.len() == 1 && disc.releases[0].ep);
        assert_eq!(disc.releases[0].index.ids, [Some(52), Some(3)]);
        assert_eq!(disc.releases[0].date, "2025-06-20");
        assert!(!serde_json::to_string(&disc).unwrap().contains("ignored"));
        assert!(parse(&data, "unrelated").is_none());
        for (key, value) in [
            ("user_id", json!(99)),
            ("sharing", json!("private")),
            ("is_album", json!(false)),
            (
                "permalink_url",
                json!("https://soundcloud.com/else/sets/sun"),
            ),
        ] {
            let mut bad = data.clone();
            bad["initialStoreState"]["entities"]["playlists"][urn]["data"][key] = value;
            assert!(parse(&bad, "band").unwrap().releases.is_empty());
        }
    }

    #[test]
    #[ignore = "public SoundCloud Albums pages, metadata only"]
    fn live_soundcloud_releases() {
        tauri::async_runtime::block_on(async {
            let client = SearchClient::default();
            for handle in ["destroythesystemxd", "forss", "semataryy"] {
                let data = fetch(&client, handle).await.unwrap();
                let titles: Vec<_> = data
                    .releases
                    .iter()
                    .map(|a| (&a.index.title, a.index.total))
                    .collect();
                println!("@{handle}: {titles:?}");
                assert!(!titles.is_empty());
                if handle == "destroythesystemxd" {
                    assert!(
                        titles
                            .iter()
                            .any(|(t, n)| *t == "destroy mixtape 2" && *n == 22)
                    );
                    assert!(titles.iter().any(|(t, n)| *t == "project_1" && *n == 3));
                }
            }
        });
    }
}
