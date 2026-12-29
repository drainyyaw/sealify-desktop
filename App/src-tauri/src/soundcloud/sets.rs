use super::{Document, MAX_PAGE_SIZE, SearchClient, Url, search_url, track_link};
use crate::{catalog, library::playlists::MAX_TRACKS};
use serde::Serialize;
use serde_json::Value;
use tauri::State;

pub mod albums;
pub mod likes;

const MISSING: &str =
    "Не удалось прочитать публичный плейлист SoundCloud. Проверьте ссылку и повторите попытку.";

pub(crate) fn set_path(url: &str) -> Option<&str> {
    let path = url.strip_prefix("https://soundcloud.com/")?;
    let (user, slug) = path.split_once("/sets/")?;
    (user.len() <= 128
        && [user, slug].iter().all(|s| {
            (1..=256).contains(&s.len())
                && s.bytes()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
        }))
    .then_some(path)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PublicTrack {
    widget_id: String,
    url: String,
    artist: String,
    title: String,
    duration_ms: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    plays: Option<u64>,
    artwork: Option<String>,
    album_title: Option<String>,
    credits: Option<String>,
    isrc: Option<String>,
}

#[derive(Serialize)]
pub struct SetIndex {
    title: String,
    pub(crate) ids: Vec<Option<u64>>,
    total: usize,
    tracks: Vec<PublicTrack>,
    restricted: Vec<u64>,
}

fn page_props(body: &str) -> Option<Value> {
    let doc = Document::from(body);
    let mut state: Value =
        serde_json::from_str(&doc.select_single("script#__NEXT_DATA__").text()).ok()?;
    Some(state.pointer_mut("/props/pageProps")?.take())
}

fn text(v: &Value, max: usize) -> Option<String> {
    let s = v.as_str()?.trim();
    (!s.is_empty()).then(|| s.chars().take(max).collect())
}

fn restricted(row: &Value) -> bool {
    row["playable"] == false
        || row["public"] == false
        || row["streamable"] == false
        || [
            ("sharing", "public"),
            ("policy", "ALLOW"),
            ("embeddable_by", "all"),
            ("state", "finished"),
        ]
        .iter()
        .any(|(key, value)| row[*key].as_str().is_some_and(|s| s != *value))
        || row["duration"]
            .as_u64()
            .zip(row["full_duration"].as_u64())
            .is_some_and(|(a, b)| a.abs_diff(b) > 1500)
}

fn public_track(entities: &Value, id: u64) -> Option<PublicTrack> {
    let urn = format!("soundcloud:tracks:{id}");
    let row = &entities["tracks"][&urn]["data"];
    if row["id"] != id
        || row["urn"] != urn
        || row["kind"] != "track"
        || restricted(row)
        || row["public"] != true
        || row["sharing"] != "public"
        || row["streamable"] != true
        || row["embeddable_by"] != "all"
        || row["policy"] != "ALLOW"
        || row["state"] != "finished"
    {
        return None;
    }
    let url = row["permalink_url"].as_str()?;
    let (canonical, handle) = track_link(url)?;
    let uid = row["user_id"].as_u64()?;
    let owner = format!("soundcloud:users:{uid}");
    let user = &entities["users"][&owner]["data"];
    if url.len() > 1024
        || url != canonical
        || uid == 0
        || row["user"] != owner
        || user["id"] != uid
        || user["permalink"] != handle
        || user["permalink_url"] != format!("https://soundcloud.com/{handle}")
    {
        return None;
    }
    let duration = row["duration"].as_u64()?;
    let full = row["full_duration"].as_u64().unwrap_or(duration);
    if !(1..=86_400_000).contains(&full) || duration == 0 {
        return None;
    }
    let publisher = &row["publisher_metadata"];
    Some(PublicTrack {
        widget_id: id.to_string(),
        url: canonical,
        artist: text(&user["username"], 200)?,
        title: text(&row["title"], 500)?,
        duration_ms: full,
        plays: row["playback_count"].as_u64(),
        artwork: row["artwork_url"]
            .as_str()
            .filter(|s| {
                s.starts_with("https://i1.sndcdn.com/") && !s.contains('?') && catalog::artwork(s)
            })
            .map(str::to_owned),
        credits: text(&publisher["artist"], 200),
        album_title: text(&publisher["album_title"], 250),
        isrc: catalog::editions::isrc(&publisher["isrc"]),
    })
}

fn index(props: &Value, url: &str) -> Option<SetIndex> {
    let urn = props["playlistUrn"].as_str()?;
    let entities = &props["initialStoreState"]["entities"];
    set_index(entities, urn, url)
}

fn set_index(entities: &Value, urn: &str, url: &str) -> Option<SetIndex> {
    let list = &entities["playlists"][urn]["data"];
    if list["permalink_url"] != url
        || list["kind"] != "playlist"
        || list["public"] != true
        || list["sharing"] != "public"
        || list["embeddable_by"] != "all"
        || urn != format!("soundcloud:playlists:{}", list["id"].as_u64()?)
    {
        return None;
    }
    let items = list["tracks"].as_array()?;
    let mut result = SetIndex {
        title: text(&list["title"], 200)?,
        ids: Vec::new(),
        total: items.len(),
        tracks: Vec::new(),
        restricted: Vec::new(),
    };
    for item in items.iter().take(MAX_TRACKS) {
        let id = item
            .as_str()
            .and_then(|s| s.strip_prefix("soundcloud:tracks:"))
            .and_then(|s| s.parse::<u64>().ok())
            .filter(|id| (1..=9_007_199_254_740_991).contains(id));
        result.ids.push(id);
        if let Some(id) = id {
            let row = &entities["tracks"][format!("soundcloud:tracks:{id}")]["data"];
            if restricted(row) {
                result.restricted.push(id);
            } else if let Some(track) = public_track(entities, id) {
                result.tracks.push(track);
            }
        }
    }
    Some(result)
}

pub(crate) async fn public_index(client: &SearchClient, url: &str) -> Result<SetIndex, String> {
    let path = set_path(url).ok_or(MISSING)?;
    let endpoint = Url::parse(&format!("https://m.soundcloud.com/{path}")).map_err(|_| MISSING)?;
    let body = client.document(endpoint, 4 * MAX_PAGE_SIZE).await?;
    page_props(&body)
        .and_then(|props| index(&props, url))
        .ok_or_else(|| MISSING.into())
}

#[tauri::command]
pub async fn soundcloud_set_index(
    client: State<'_, SearchClient>,
    url: String,
) -> Result<SetIndex, String> {
    public_index(&client, &url).await
}

async fn lookup(client: &SearchClient, id: u64) -> Result<Option<PublicTrack>, String> {
    if !(1..=9_007_199_254_740_991).contains(&id) {
        return Err(MISSING.into());
    }
    let target = format!("https://api.soundcloud.com/tracks/{id}");
    let endpoint = Url::parse_with_params(
        "https://soundcloud.com/oembed",
        [("format", "json"), ("url", target.as_str())],
    )
    .map_err(|_| MISSING)?;
    let data: Value =
        serde_json::from_str(&client.document(endpoint, 128 * 1024).await?).map_err(|_| MISSING)?;
    let title = data["title"].as_str().ok_or(MISSING)?;
    let suffix = format!(" by {}", data["author_name"].as_str().ok_or(MISSING)?);
    let term: String = title
        .strip_suffix(&suffix)
        .unwrap_or(title)
        .chars()
        .take(200)
        .collect();
    let body = client.document(search_url(&term)?, MAX_PAGE_SIZE).await?;
    let props = page_props(&body).ok_or(MISSING)?;
    Ok(public_track(&props["initialStoreState"]["entities"], id))
}

#[tauri::command]
pub async fn soundcloud_set_track(
    client: State<'_, SearchClient>,
    id: u64,
) -> Result<Option<PublicTrack>, String> {
    tokio::time::timeout(std::time::Duration::from_secs(12), lookup(&client, id))
        .await
        .map_err(|_| MISSING)?
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn ordered_public_tracks_require_the_exact_uploader_and_id() {
        let url = "https://soundcloud.com/listener/sets/demo";
        let mut data = json!({"playlistUrn":"soundcloud:playlists:1","initialStoreState":{"entities":{
            "playlists":{"soundcloud:playlists:1":{"data":{"id":1,"permalink_url":url,"kind":"playlist","title":"List","public":true,
                "sharing":"public","embeddable_by":"all","tracks":["soundcloud:tracks:3","soundcloud:tracks:2","soundcloud:tracks:8"]}}},
            "tracks":{"soundcloud:tracks:3":{"data":{"id":3,"policy":"ALLOW"}},"soundcloud:tracks:8":{"data":{"id":8,"policy":"BLOCK"}},
                "soundcloud:tracks:2":{"data":{"id":2,"urn":"soundcloud:tracks:2","kind":"track","policy":"ALLOW","public":true,"sharing":"public",
                "streamable":true,"embeddable_by":"all","state":"finished","user_id":4,"user":"soundcloud:users:4","title":"Song",
                "duration":125000,"full_duration":125005,"playback_count":31500,"permalink_url":"https://soundcloud.com/band/song","media":"ignored"}}},
            "users":{"soundcloud:users:4":{"data":{"id":4,"username":"Band","permalink":"band","permalink_url":"https://soundcloud.com/band"}}}
        }}});
        let page = index(&data, url).unwrap();
        assert_eq!(page.ids, vec![Some(3), Some(2), Some(8)]);
        assert_eq!(page.tracks.len(), 1);
        assert_eq!(page.tracks[0].plays, Some(31500));
        assert_eq!(page.restricted, [8]);
        assert!(!serde_json::to_string(&page).unwrap().contains("ignored"));
        assert!(index(&data, "https://soundcloud.com/listener/sets/other").is_none());
        let entities = &mut data["initialStoreState"]["entities"];
        for (key, bad) in [
            ("id", json!(7)),
            ("user_id", json!(7)),
            ("duration", json!(30000)),
            ("public", json!(false)),
            ("policy", json!("SNIP")),
            ("streamable", json!(false)),
            ("playable", json!(false)),
        ] {
            let mut changed = entities.clone();
            changed["tracks"]["soundcloud:tracks:2"]["data"][key] = bad;
            assert!(public_track(&changed, 2).is_none(), "{key}");
        }
        assert!(set_path("https://soundcloud.com/a/sets/b?share=1").is_none());
        assert!(set_path("https://example.org/a/sets/b").is_none());
    }
}
