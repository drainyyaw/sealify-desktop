use super::{MAX_PAGE_SIZE, PublicTrack, SearchClient, Url, page_props, public_track, restricted};
use crate::feeds::valid_handle;
use serde::Serialize;
use serde_json::Value;
use tauri::State;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PublicLikes {
    user_id: String,
    total: usize,
    ids: Vec<u64>,
    tracks: Vec<PublicTrack>,
    restricted: Vec<u64>,
}

fn parse(props: &Value, handle: &str) -> Option<PublicLikes> {
    let owner = props["userUrn"].as_str()?;
    let entities = &props["initialStoreState"]["entities"];
    let user = &entities["users"][owner]["data"];
    let uid = user["id"].as_u64()?;
    let likes = &entities["likesCollections"][owner]["data"];
    if uid == 0
        || owner != format!("soundcloud:users:{uid}")
        || likes["id"] != owner
        || user["permalink"] != handle
        || user["permalink_url"] != format!("https://soundcloud.com/{handle}")
    {
        return None;
    }
    let mut result = PublicLikes {
        user_id: uid.to_string(),
        total: user["likes_count"].as_u64()?.try_into().ok()?,
        ids: vec![],
        tracks: vec![],
        restricted: vec![],
    };
    for item in likes["collection"].as_array()?.iter().take(200) {
        if item["kind"] != "like" {
            continue;
        }
        let Some(urn) = item["track"].as_str() else {
            continue;
        };
        let Some(id) = urn
            .strip_prefix("soundcloud:tracks:")
            .and_then(|s| s.parse::<u64>().ok())
            .filter(|n| (1..=9_007_199_254_740_991).contains(n))
        else {
            continue;
        };
        result.ids.push(id);
        if restricted(&entities["tracks"][urn]["data"]) {
            result.restricted.push(id);
        } else if let Some(track) = public_track(entities, id) {
            result.tracks.push(track);
        }
    }
    result.total = result.total.max(result.ids.len());
    Some(result)
}

pub(crate) fn valid_likes_handle(handle: &str) -> bool {
    valid_handle(handle)
        && !handle.bytes().any(|b| b.is_ascii_uppercase())
        && !matches!(
            handle,
            "you"
                | "discover"
                | "settings"
                | "search"
                | "stations"
                | "stream"
                | "upload"
                | "pages"
                | "connect"
        )
}

#[tauri::command]
pub async fn soundcloud_public_likes(
    client: State<'_, SearchClient>,
    handle: String,
) -> Result<PublicLikes, String> {
    const ERROR: &str = "SoundCloud не открыл лайки. Нужна ссылка вида soundcloud.com/имя/likes.";
    if !valid_likes_handle(&handle) {
        return Err(ERROR.into());
    }
    let url = Url::parse(&format!("https://m.soundcloud.com/{handle}/likes")).map_err(|_| ERROR)?;
    let body = client.document(url, 4 * MAX_PAGE_SIZE).await?;
    page_props(&body)
        .and_then(|props| parse(&props, &handle))
        .ok_or_else(|| ERROR.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn likes_are_bound_to_the_profile_and_never_include_uploads_or_playlists() {
        let user = "soundcloud:users:72";
        let props = json!({"userUrn":user,"initialStoreState":{"entities":{
            "users":{(user):{"data":{"id":72,"permalink":"demo","permalink_url":"https://soundcloud.com/demo","likes_count":240}}},
            "likesCollections":{(user):{"data":{"id":user,"collection":[{"kind":"like","track":"soundcloud:tracks:6"},
                {"kind":"like","playlist":"soundcloud:playlists:9"},{"kind":"like","track":"soundcloud:tracks:42"}]}}},
            "tracks":{"soundcloud:tracks:42":{"data":{"policy":"BLOCK"}},"soundcloud:tracks:3":{"data":{"id":3}}}
        }}});
        let likes = parse(&props, "demo").unwrap();
        assert_eq!(likes.ids, [6, 42]);
        assert_eq!(likes.restricted, [42]);
        assert_eq!(likes.total, 240);
        assert!(parse(&props, "other").is_none());
    }
}
