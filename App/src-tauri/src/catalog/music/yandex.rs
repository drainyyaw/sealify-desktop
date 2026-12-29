use super::*;

const SERVICE: Provider = Provider::Yandex;
const API: &str = "https://api.music.yandex.net";
pub(super) fn number(v: &Value) -> Option<String> {
    v.as_u64()
        .map(|n| n.to_string())
        .or_else(|| v.as_str().filter(|s| digits(s)).map(str::to_owned))
}
pub(super) fn artists(v: &Value) -> Option<String> {
    let names = v["artists"]
        .as_array()?
        .iter()
        .map(|item| text(&item["name"]))
        .collect::<Option<Vec<_>>>()?;
    (!names.is_empty()).then(|| names.join(", "))
}
pub(super) fn title(v: &Value) -> Option<String> {
    let mut name = text(&v["title"])?.to_owned();
    if let Some(version) = text(&v["version"]) {
        name.push_str(&format!(" ({version})"));
    }
    Some(name)
}
pub(super) fn cover(v: &Value) -> Option<String> {
    let path = text(&v["coverUri"])?
        .strip_prefix("avatars.yandex.net/get-music-content/")?
        .strip_suffix("/%%")?;
    if !path.split('/').all(component) {
        return None;
    }
    Some(format!(
        "https://avatars.yandex.net/get-music-content/{path}/400x400"
    ))
}
pub(super) fn track(v: &Value, album: Option<&Value>) -> Option<Record> {
    let id = number(&v["id"])?;
    let album = album.or_else(|| v["albums"].as_array()?.first());
    let page = match album.and_then(|a| number(&a["id"])) {
        Some(a) => format!("https://music.yandex.ru/album/{a}/track/{id}"),
        None => format!("https://music.yandex.ru/track/{id}"),
    };
    let mut row = Record::new(SERVICE, &page, &title(v)?, &artists(v)?)?;
    row.duration_ms = v["durationMs"]
        .as_u64()
        .filter(|n| (1..=86_400_000).contains(n));
    row.isrc = editions::isrc(&v["isrc"]);
    row.album_title = album.and_then(title);
    row.artwork = cover(v).or_else(|| album.and_then(cover));
    Some(row)
}
pub(super) async fn get(
    c: &Catalog,
    client: &SearchClient,
    path: &str,
    args: &[(&str, &str)],
) -> Result<Value, String> {
    let mut response = c
        .json(client, SERVICE, endpoint(&format!("{API}/{path}"), args))
        .await?;
    if response["result"].is_null() {
        return Err(NO_LIST.into());
    }
    Ok(response["result"].take())
}
pub(super) async fn lookup(
    c: &Catalog,
    client: &SearchClient,
    term: &str,
    kind: &str,
) -> Result<Value, String> {
    get(
        c,
        client,
        "search",
        &[
            ("text", term),
            ("type", kind),
            ("page", "0"),
            ("nocorrect", "true"),
        ],
    )
    .await
}
async fn artist_tracks(c: &Catalog, client: &SearchClient, id: &str) -> Result<MusicPage, String> {
    let data = get(
        c,
        client,
        &format!("artists/{id}/tracks"),
        &[("page", "0"), ("page-size", "50")],
    )
    .await?;
    let tracks: Vec<_> = data["tracks"]
        .as_array()
        .ok_or(NO_LIST)?
        .iter()
        .filter(|v| {
            v["artists"]
                .as_array()
                .is_some_and(|list| list.iter().any(|a| number(&a["id"]).as_deref() == Some(id)))
        })
        .filter_map(|v| track(v, None))
        .take(50)
        .collect();
    let artist = data["tracks"][0]["artists"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|a| number(&a["id"]).as_deref() == Some(id))
        .and_then(|a| text(&a["name"]))
        .unwrap_or("Треки исполнителя");
    Ok(MusicPage {
        provider: SERVICE,
        title: artist.into(),
        artist: None,
        artwork: None,
        date: None,
        total: data["pager"]["total"].as_u64(),
        collection: true,
        widget_page: None,
        tracks,
    })
}
pub(super) async fn search(
    c: &Catalog,
    client: &SearchClient,
    term: &str,
) -> Result<Vec<Record>, String> {
    let (songs, people) = futures_util::future::join(
        lookup(c, client, term, "track"),
        lookup(c, client, term, "artist"),
    )
    .await;
    let mut result = Vec::new();
    if let Ok(data) = people {
        let ids: Vec<_> = data["artists"]["results"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|a| text(&a["name"]).is_some_and(|s| s.to_lowercase() == term.to_lowercase()))
            .filter_map(|a| number(&a["id"]))
            .collect();
        if let [id] = ids.as_slice()
            && let Ok(page) = artist_tracks(c, client, id).await
        {
            result = page.tracks;
        }
    }
    if result.is_empty() {
        result = songs?["tracks"]["results"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|v| track(v, None))
            .take(20)
            .collect();
    }
    result.truncate(30);
    Ok(result)
}
async fn album(c: &Catalog, client: &SearchClient, id: &str) -> Result<Edition, String> {
    let data = get(c, client, &format!("albums/{id}/with-tracks"), &[]).await?;
    album_data(&data, id)
}
fn album_data(data: &Value, id: &str) -> Result<Edition, String> {
    if number(&data["id"]).as_deref() != Some(id) {
        return Err(NO_LIST.into());
    }
    let count = data["trackCount"]
        .as_u64()
        .filter(|n| (1..=200).contains(n))
        .ok_or(NO_LIST)?;
    let mut tracks = Vec::with_capacity(count as usize);
    for (disc, volume) in data["volumes"]
        .as_array()
        .ok_or(NO_LIST)?
        .iter()
        .enumerate()
    {
        for (i, song) in volume.as_array().ok_or(NO_LIST)?.iter().enumerate() {
            if tracks.len() >= count as usize {
                return Err(NO_LIST.into());
            }
            let mut row = track(song, Some(data)).ok_or(NO_LIST)?;
            row.album_position = Some([disc + 1, i + 1]);
            tracks.push(row);
        }
    }
    if tracks.len() != count as usize {
        return Err(NO_LIST.into());
    }
    Ok(Edition {
        provider: SERVICE,
        page: format!("https://music.yandex.ru/album/{id}"),
        title: title(data).ok_or(NO_LIST)?,
        artist: artists(data).unwrap_or_default(),
        date: text(&data["releaseDate"])
            .unwrap_or_default()
            .chars()
            .take(10)
            .collect(),
        artwork: cover(data),
        tracks,
    })
}
pub(super) fn album_key(s: &str) -> String {
    s.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
        .replace(['’', '‘'], "'")
}

fn album_id(
    results: &[Value],
    artist: &str,
    name: &str,
    hint: Option<&AlbumHint>,
) -> Option<String> {
    let artist = album_key(artist);
    let name = album_key(name);
    let mut matches = HashMap::new();
    for item in results {
        if let Some(id) = number(&item["id"])
            && item["artists"].as_array().is_some_and(|list| {
                list.iter()
                    .any(|a| text(&a["name"]).is_some_and(|s| album_key(s) == artist))
            })
            && title(item).is_some_and(|s| album_key(&s) == name)
        {
            matches.insert(id, item);
        }
    }
    if matches.len() > 1 {
        let hint = hint?;
        matches.retain(|_, item| item["trackCount"].as_u64() == Some(hint.count));
        if matches.len() > 1 && hint.date.len() == 10 {
            matches.retain(|_, item| {
                text(&item["releaseDate"]).is_some_and(|date| date.starts_with(&hint.date))
            });
        }
    }
    if matches.len() != 1 {
        return None;
    }
    matches.into_keys().next()
}

pub(super) async fn edition(
    c: &Catalog,
    client: &SearchClient,
    artist: &str,
    name: &str,
    hint: Option<&AlbumHint>,
) -> Result<Edition, String> {
    let response = lookup(c, client, &format!("{artist} {name}"), "album").await?;
    let results = response["albums"]["results"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default();
    if let Some(id) = album_id(results, artist, name, hint) {
        return album(c, client, &id).await;
    }
    let songs = lookup(c, client, &format!("{artist} {name}"), "track").await?;
    let alternatives: Vec<_> = songs["tracks"]["results"]
        .as_array()
        .into_iter()
        .flatten()
        .take(20)
        .flat_map(|v| v["albums"].as_array().into_iter().flatten())
        .take(60)
        .cloned()
        .collect();
    let id = album_id(&alternatives, artist, name, hint).ok_or(NO_LIST)?;
    album(c, client, &id).await
}
pub(super) async fn page(
    c: &Catalog,
    client: &SearchClient,
    url: &Url,
) -> Result<MusicPage, String> {
    let parts: Vec<_> = url.path().trim_matches('/').split('/').collect();
    let path = match parts.as_slice() {
        ["artist", id] => return artist_tracks(c, client, id).await,
        ["album", id] => return Ok(MusicPage::album(album(c, client, id).await?)),
        ["track", id] | ["album", _, "track", id] => {
            let data = get(c, client, &format!("tracks/{id}"), &[]).await?;
            let v = data
                .as_array()
                .and_then(|list| {
                    list.iter()
                        .find(|v| number(&v["id"]).as_deref() == Some(*id))
                })
                .ok_or(NO_LIST)?;
            let album = if parts.len() == 4 {
                Some(
                    v["albums"]
                        .as_array()
                        .and_then(|items| {
                            items
                                .iter()
                                .find(|a| number(&a["id"]).as_deref() == Some(parts[1]))
                        })
                        .ok_or(NO_LIST)?,
                )
            } else {
                None
            };
            return Ok(MusicPage::single(track(v, album).ok_or(NO_LIST)?));
        }
        ["users", user, "playlists", id] => format!("users/{user}/playlists/{id}"),
        ["playlists", id] => format!("playlist/{id}"),
        _ => return Err(INVALID.into()),
    };
    let data = get(c, client, &path, &[]).await?;
    if data["visibility"] != "public" {
        return Err(NO_LIST.into());
    }
    playlist_rows(c, client, &data, false).await
}

#[derive(Serialize)]
pub struct LikedIds {
    total: usize,
    ids: Vec<Option<String>>,
}

fn liked_ids(library: &Value, uid: &str) -> Result<LikedIds, String> {
    if !library["uid"].is_null() && number(&library["uid"]).as_deref() != Some(uid) {
        return Err(BAD_RESPONSE.into());
    }
    let rows = library["tracks"].as_array().ok_or(BAD_RESPONSE)?;
    Ok(LikedIds {
        total: rows.len(),
        ids: rows
            .iter()
            .take(crate::library::MAX_LIKES)
            .map(|row| number(&row["id"]))
            .collect(),
    })
}

#[tauri::command]
pub async fn yandex_likes(
    client: State<'_, SearchClient>,
    catalog: State<'_, Catalog>,
) -> Result<LikedIds, String> {
    let http = client.http()?;
    let request = crate::account::yandex::playlist_request(
        http,
        Url::parse(&format!("{API}/account/status")).unwrap(),
    )?;
    let account = catalog.request_json(&client, SERVICE, request).await?;
    let uid =
        number(&account["result"]["account"]["uid"]).ok_or("Войдите в Яндекс Музыку заново.")?;
    let url = endpoint(
        &format!("{API}/users/{uid}/likes/tracks"),
        &[("if-modified-since-revision", "0")],
    );
    let request = crate::account::yandex::playlist_request(http, url)?;
    let data = catalog.request_json(&client, SERVICE, request).await?;
    liked_ids(&data["result"]["library"], &uid)
}

fn ordered_likes(ids: &[String], data: &Value) -> Result<Vec<Record>, String> {
    let by_id: HashMap<_, _> = data
        .as_array()
        .ok_or(BAD_RESPONSE)?
        .iter()
        .take(MAX_ROWS)
        .filter(|v| {
            v["available"] != false && v["type"].as_str().is_none_or(|kind| kind == "music")
        })
        .filter_map(|v| Some((number(&v["id"])?, track(v, None)?)))
        .collect();
    Ok(ids.iter().filter_map(|id| by_id.get(id).cloned()).collect())
}

#[tauri::command]
pub async fn yandex_liked_tracks(
    client: State<'_, SearchClient>,
    catalog: State<'_, Catalog>,
    ids: Vec<String>,
) -> Result<Vec<Record>, String> {
    if !(1..=MAX_ROWS).contains(&ids.len()) || ids.iter().any(|id| !digits(id)) {
        return Err(INVALID.into());
    }
    let data = get(
        &catalog,
        &client,
        "tracks",
        &[("track-ids", &ids.join(","))],
    )
    .await?;
    ordered_likes(&ids, &data)
}

pub(super) async fn import_page(
    c: &Catalog,
    client: &SearchClient,
    url: &Url,
    page: usize,
    connected: bool,
) -> Result<PlaylistPage, String> {
    let path = match url.path().strip_prefix("/playlists/") {
        Some(id) => format!("playlist/ps.{}", id.strip_prefix("ps.").unwrap_or(id)),
        None => url.path().trim_start_matches('/').to_owned(),
    };
    let endpoint = endpoint(
        &format!("{API}/{path}"),
        &[
            ("page", &page.to_string()),
            ("page-size", &MAX_ROWS.to_string()),
        ],
    );
    let request = if connected {
        crate::account::yandex::playlist_request(client.http()?, endpoint)?
    } else {
        client.http()?.get(endpoint)
    };
    let response = c.request_json(client, SERVICE, request).await.map_err(|e| {
        if e == MISSING || e == DENIED {
            "Яндекс Музыка не открыла плейлист. Проверьте ссылку и доступ к нему в вашем аккаунте.".to_owned()
        } else {e}
    })?;
    let data = &response["result"];
    if data["visibility"] != "public" && !(connected && data["visibility"] == "private") {
        return Err(NO_LIST.into());
    }
    let (total, next) = pagination(data, page)?;
    let list = playlist_rows(c, client, data, true).await?;
    Ok(PlaylistPage {
        title: Some(list.title),
        total: Some(total),
        next,
        tracks: list.tracks,
    })
}

fn pagination(data: &Value, page: usize) -> Result<(u64, Option<usize>), String> {
    let len = data["tracks"].as_array().ok_or(NO_LIST)?.len();
    let pager = &data["pager"];
    if pager["page"].as_u64().unwrap_or(0) != page as u64 {
        return Err(NO_LIST.into());
    }
    let end = (page * MAX_ROWS + len) as u64;
    let total = pager["total"]
        .as_u64()
        .or_else(|| data["trackCount"].as_u64())
        .unwrap_or(end)
        .max(end);
    let next_offset = ((page + 1) * MAX_ROWS) as u64;
    let next = (next_offset < total && pager["page"].is_number()).then_some(page + 1);
    Ok((total, next))
}

async fn playlist_rows(
    c: &Catalog,
    client: &SearchClient,
    data: &Value,
    import: bool,
) -> Result<MusicPage, String> {
    let items = data["tracks"].as_array().ok_or(NO_LIST)?;
    let mut rows: Vec<_> = items
        .iter()
        .take(MAX_ROWS)
        .map(|v| {
            if import
                && (v["track"]["available"] == false
                    || v["track"]["type"].as_str().is_some_and(|t| t != "music"))
            {
                return (None, None);
            }
            let id = number(&v["id"]);
            let row = track(&v["track"], None)
                .filter(|_| id.is_none() || id == number(&v["track"]["id"]));
            (id, row)
        })
        .collect();
    let missing = rows
        .iter()
        .filter(|(_, row)| row.is_none())
        .filter_map(|(id, _)| id.as_deref())
        .collect::<Vec<_>>()
        .join(",");
    if !missing.is_empty()
        && let Ok(extra) = get(c, client, "tracks", &[("track-ids", &missing)]).await
    {
        let by_id: HashMap<_, _> = extra
            .as_array()
            .into_iter()
            .flatten()
            .take(MAX_ROWS)
            .filter(|v| !import || v["available"] != false)
            .filter_map(|v| Some((number(&v["id"])?, track(v, None)?)))
            .collect();
        for (id, row) in &mut rows {
            if row.is_none() {
                *row = id.as_ref().and_then(|id| by_id.get(id)).cloned();
            }
        }
    }
    let widget_page = text(&data["owner"]["login"])
        .filter(|s| component(s) && s.len() <= 128)
        .zip(number(&data["kind"]))
        .map(|(owner, id)| format!("https://music.yandex.ru/users/{owner}/playlists/{id}"));
    Ok(MusicPage {
        provider: SERVICE,
        title: title(data).ok_or(NO_LIST)?,
        artist: None,
        artwork: None,
        date: None,
        total: data["trackCount"].as_u64(),
        collection: true,
        widget_page,
        tracks: rows.into_iter().filter_map(|(_, row)| row).collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn likes_keep_requested_order_and_exclude_unavailable_and_unrelated_results() {
        let data = json!({"uid":7,"tracks":[{"id":"9"},{"id":2},{"id":1},{"id":"bogus"}]});
        assert!(liked_ids(&data, "8").is_err());
        let list = liked_ids(&data, "7").unwrap();
        assert_eq!(list.total, 4);
        let row = |id, available| json!({"id":id,"title":format!("Song {id}"),"artists":[{"name":"Artist"}],"available":available});
        let rows = ordered_likes(
            &list.ids.into_iter().flatten().collect::<Vec<_>>(),
            &json!([row(1, true), row(10, true), row(2, false), row(9, true)]),
        )
        .unwrap();
        assert_eq!(
            rows.iter().map(|t| t.title.as_str()).collect::<Vec<_>>(),
            ["Song 9", "Song 1"]
        );
    }

    #[test]
    fn album_candidates_use_release_details_without_guessing() {
        let album = |id, count, date: &str| {
            json!({
                "id":id, "title":"Para’dies", "artists":[{"name":"che"}],
                "trackCount":count, "releaseDate":date
            })
        };
        let hint = AlbumHint {
            count: 2,
            date: "2026-04-24".into(),
        };
        let find = |items: &[Value]| album_id(items, "Che", "Para'dies", Some(&hint));
        let right = album(10, 2, "2026-04-24T00:00:00+03:00");
        let mut items = vec![
            right.clone(),
            right,
            album(11, 3, "2026-04-24"),
            album(12, 2, "2025-04-24"),
        ];
        assert_eq!(find(&items).as_deref(), Some("10"));
        assert!(album_id(&items, "Che", "Para'dies", None).is_none());
        assert!(album_id(&items, "Other", "Para'dies", Some(&hint)).is_none());
        items.push(album(13, 2, "2026-04-24"));
        assert!(find(&items).is_none());
        items[4]["version"] = json!("Live");
        assert_eq!(find(&items).as_deref(), Some("10"));
    }

    #[test]
    fn album_preserves_disc_positions_and_requires_a_complete_public_list() {
        let song = |id| json!({"id":id, "artists":[{"name":"che"}],"title":"Song"});
        let mut data = json!({"id":42,"title":"Record","trackCount":3,
            "volumes":[[song(11),song(12)],[song(13)]]});
        let album = album_data(&data, "42").unwrap();
        assert_eq!(album.tracks[1].album_position, Some([1, 2]));
        assert_eq!(album.tracks[2].album_position, Some([2, 1]));
        assert_eq!(
            album.tracks[2].url,
            "https://music.yandex.ru/album/42/track/13"
        );
        assert_eq!(
            serde_json::to_value(&album).unwrap()["tracks"][2]["albumPosition"],
            json!([2, 1])
        );
        assert!(album_data(&data, "43").is_err());
        for count in [0, 2, 4, 201] {
            data["trackCount"] = json!(count);
            assert!(album_data(&data, "42").is_err());
        }
        data["trackCount"] = json!(3);
        data["volumes"][1][0]["id"] = json!("bad");
        assert!(album_data(&data, "42").is_err());
    }

    #[test]
    fn import_paginates_by_raw_rows_and_excludes_unavailable_tracks() {
        let mut data = serde_json::json!({"title":"My music","visibility":"public","trackCount":99,
            "pager":{"total":103,"page":0},"tracks":vec![Value::Null; MAX_ROWS]});
        assert_eq!(pagination(&data, 0).unwrap(), (103, Some(1)));
        assert!(pagination(&data, 1).is_err());
        data["tracks"] = serde_json::json!([
            {"id":5,"track":{"id":"5","available":false,"title":"Hidden","artists":[{"name":"A"}]}},
            {"id":7,"track":{"id":"7","title":"Song","artists":[{"name":"B"}],"durationMs":120000}}
        ]);
        let list = tauri::async_runtime::block_on(playlist_rows(
            &Catalog::default(),
            &SearchClient::default(),
            &data,
            true,
        ))
        .unwrap();
        assert_eq!(list.tracks.len(), 1);
        assert_eq!(list.tracks[0].title, "Song");
    }

    #[test]
    fn track_keeps_credits_version_and_public_identifiers() {
        let data = serde_json::json!({
            "id":"123", "artists":[{"name":"Demo"},{"name":"Guest"}],
            "title":"Song", "version":"Live", "durationMs":142123,
            "albums":[{"title":"Set", "id":456}],
            "coverUri":"avatars.yandex.net/get-music-content/123/abc/%%"
        });
        let song = track(&data, None).unwrap();
        assert_eq!(song.artist, "Demo, Guest");
        assert_eq!(song.title, "Song (Live)");
        assert_eq!(song.url, "https://music.yandex.ru/album/456/track/123");
        assert_eq!(song.duration_ms, Some(142123));
        assert!(song.artwork.is_some());
        assert!(song.stream.is_none() && song.download.is_none() && !song.catalog.downloadable);
        assert!(cover(&serde_json::json!({"coverUri":"other.example/%%"})).is_none());
        let hidden = serde_json::json!({"id":42,"title":"Song","artists":[{"name":"Demo"}],"available":false,"isrc":"US-AAA-11-00001","previewDurationMs":30000});
        let hidden = track(&hidden, None).unwrap();
        assert_eq!(hidden.duration_ms, None);
        assert_eq!(hidden.isrc.as_deref(), Some("USAAA1100001"));
        assert!(hidden.stream.is_none());
    }
}
