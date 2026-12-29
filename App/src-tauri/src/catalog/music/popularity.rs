use super::*;

#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct TopTrack {
    position: usize,
    url: String,
    title: String,
    duration_ms: Option<u64>,
    isrc: Option<String>,
}

fn chart(data: &Value, source: Provider, id: u64) -> Result<Vec<TopTrack>, String> {
    let list = if source == Provider::Yandex {
        &data["popularTracks"]
    } else {
        &data["data"]
    };
    Ok(list
        .as_array()
        .ok_or(BAD_RESPONSE)?
        .iter()
        .take(100)
        .enumerate()
        .filter_map(|(index, item)| {
            let row = match source {
                Provider::Yandex => {
                    let owner = item["artists"]
                        .as_array()?
                        .iter()
                        .any(|a| yandex::number(&a["id"]).and_then(|s| s.parse().ok()) == Some(id));
                    if !owner {
                        return None;
                    }
                    yandex::track(item, None)?
                }
                Provider::Deezer if item["artist"]["id"].as_u64() == Some(id) => {
                    editions::deezer_track(item)?
                }
                _ => return None,
            };
            Some(TopTrack {
                position: index + 1,
                url: row.url,
                title: row.title,
                duration_ms: row.duration_ms,
                isrc: row.isrc,
            })
        })
        .collect())
}

fn apple_chart(body: &str, id: u64) -> Result<Vec<TopTrack>, String> {
    let doc = Document::from(body);
    let raw = doc.select("script#serialized-server-data").text();
    let page: Value = serde_json::from_str(&raw).map_err(|_| BAD_RESPONSE)?;
    let sections = page
        .pointer("/data/0/data/sections")
        .or_else(|| page.pointer("/0/data/sections"))
        .and_then(Value::as_array)
        .ok_or(BAD_RESPONSE)?;
    let marker = format!("/artists_{id}_default.marker.TopSongs");
    let shelf = sections
        .iter()
        .filter_map(|s| s["items"].as_array())
        .flatten()
        .find(|s| {
            s.pointer("/tracksHeader/titleLink/segue/destination/intent/href")
                .and_then(Value::as_str)
                .is_some_and(|url| url.split('?').next().unwrap_or_default().ends_with(&marker))
        });
    let Some(tracks) = shelf.and_then(|s| s["tracks"].as_array()) else {
        return Ok(Vec::new());
    };
    Ok(tracks
        .iter()
        .take(100)
        .enumerate()
        .filter_map(|(index, item)| {
            let song = &item["contentDescriptor"];
            let url = text(&song["url"])?;
            if song["kind"] != "song" || provider(url) != Some(Provider::Apple) {
                return None;
            }
            Some(TopTrack {
                position: index + 1,
                url: url.to_owned(),
                title: text(&item["title"])?.chars().take(500).collect(),
                duration_ms: item["duration"]
                    .as_u64()
                    .filter(|ms| (1..=86_400_000).contains(ms)),
                isrc: None,
            })
        })
        .collect())
}

async fn apple(client: &SearchClient, id: u64) -> Result<Vec<TopTrack>, String> {
    let url =
        Url::parse(&format!("https://music.apple.com/us/artist/{id}")).map_err(|_| INVALID)?;
    // Only follow a canonical US artist path for the same numeric ID.
    let response = client
        .http()?
        .get(url.clone())
        .send()
        .await
        .map_err(|_| OFFLINE)?;
    let page = if response.status().is_redirection() {
        let target = response
            .headers()
            .get(reqwest::header::LOCATION)
            .and_then(|s| url.join(s.to_str().ok()?).ok())
            .filter(|u| {
                clean(u)
                    && u.host_str() == Some("music.apple.com")
                    && u.query().is_none()
                    && u.path().starts_with("/us/artist/")
                    && u.path().ends_with(&format!("/{id}"))
            })
            .ok_or(BAD_RESPONSE)?;
        html(client, target, 3 * 1024 * 1024).await?
    } else {
        html_response(response, 3 * 1024 * 1024).await?
    };
    apple_chart(&page, id)
}

async fn load(
    c: &Catalog,
    client: &SearchClient,
    source: Provider,
    id: u64,
) -> Result<Vec<TopTrack>, String> {
    let data = match source {
        Provider::Apple => return apple(client, id).await,
        Provider::Yandex => {
            yandex::get(c, client, &format!("artists/{id}/brief-info"), &[]).await?
        }
        Provider::Deezer => {
            c.json(
                client,
                source,
                endpoint(
                    &format!("https://api.deezer.com/artist/{id}/top"),
                    &[("limit", "100")],
                ),
            )
            .await?
        }
        _ => return Err(INVALID.into()),
    };
    chart(&data, source, id)
}

#[tauri::command]
pub async fn artist_top(
    client: State<'_, SearchClient>,
    catalog: State<'_, Catalog>,
    source: Provider,
    id: String,
) -> Result<Vec<TopTrack>, String> {
    let n = id.parse::<u64>().map_err(|_| INVALID)?;
    if n == 0 || n.to_string() != id {
        return Err(INVALID.into());
    }
    tokio::time::timeout(Duration::from_secs(12), load(&catalog, &client, source, n))
        .await
        .map_err(|_| OFFLINE)?
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn charts_preserve_positions_and_exclude_other_artists() {
        let y = json!({"popularTracks":[{"id":1,"title":"Wrong","artists":[{"id":8,"name":"Artist"}]},
            {"id":2,"title":"Right","artists":[{"id":"7","name":"Artist"}],"durationMs":127000}]});
        let rows = chart(&y, Provider::Yandex, 7).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].position, 2);
        assert_eq!(rows[0].title, "Right");
        let d = json!({"data":[{"id":5,"duration":127,"title":"Song","artist":{"id":7,"name":"Artist"},"rank":841000}]});
        assert_eq!(chart(&d, Provider::Deezer, 7).unwrap()[0].position, 1);
        let track = editions::deezer_track(&d["data"][0]).unwrap();
        assert_eq!(track.popularity, Some(841000));
        assert_eq!(track.plays, None);
    }

    #[test]
    fn only_the_requested_apple_top_songs_shelf_is_used() {
        let mut shelf = json!({"tracks":[{"title":"One","duration":129500,"contentDescriptor":{"kind":"song",
            "url":"https://music.apple.com/us/album/demo/23?i=25"}}]});
        shelf["tracksHeader"]["titleLink"]["segue"]["destination"]["intent"]["href"] = json!(
            "/v1/editorial/us/canvas-shelves-collection/artists_7_default.marker.TopSongs?l=en-US"
        );
        let data = json!({"data":[{"data":{"sections":[{"items":[shelf]}]}}]});
        let html = format!(r#"<script id="serialized-server-data">{data}</script>"#);
        assert_eq!(apple_chart(&html, 7).unwrap()[0].title, "One");
        assert!(apple_chart(&html, 17).unwrap().is_empty());
    }

    #[test]
    #[ignore = "live public artist charts for bleood"]
    fn live_artist_top() {
        let client = SearchClient::default();
        let catalog = Catalog::default();
        for (source, id) in [
            (Provider::Yandex, 25156486),
            (Provider::Apple, 1744999836),
            (Provider::Deezer, 243491891),
        ] {
            let rows = tauri::async_runtime::block_on(load(&catalog, &client, source, id)).unwrap();
            println!(
                "{source:?}: {} tracks, first: {:?}",
                rows.len(),
                rows.first()
            );
            if source != Provider::Deezer {
                assert!(!rows.is_empty());
            }
        }
    }
}
