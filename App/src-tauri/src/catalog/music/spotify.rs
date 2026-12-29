use super::*;

fn song(body: &str, url: &Url) -> Option<Record> {
    let doc = Document::from(body);
    if meta(&doc, "type")? != "music.song" || meta(&doc, "url")? != url.as_str() {
        return None;
    }
    let description = meta(&doc, "description")?;
    let mut fields = description.split('·').map(str::trim);
    let artist = fields.next()?;
    if artist.is_empty() || fields.clone().count() < 2 {
        return None;
    }
    let mut row = Record::new(
        Provider::Spotify,
        url.as_str(),
        &meta(&doc, "title")?,
        artist,
    )?;
    row.duration_ms = doc
        .select("meta[property='music:duration']")
        .attr("content")
        .and_then(|s| s.parse::<u64>().ok())
        .filter(|n| (1..=86400).contains(n))
        .map(|n| n * 1000);
    Some(row)
}

pub(super) async fn page(client: &SearchClient, url: &Url) -> Result<MusicPage, String> {
    let body = html(client, url.clone(), 2 * 1024 * 1024).await?;
    song(&body, url)
        .map(MusicPage::single)
        .ok_or_else(|| NO_LIST.into())
}

pub(super) fn list_from_state(state: &str, id: &str) -> Option<PlaylistPage> {
    let state: Value = serde_json::from_str(state).ok()?;
    let entity = state.pointer("/props/pageProps/state/data/entity")?;
    if entity["uri"] != format!("spotify:playlist:{id}") {
        return None;
    }
    let items = entity["trackList"].as_array()?;
    let tracks = items
        .iter()
        .take(MAX_ROWS)
        .filter_map(|item| {
            let track = text(&item["uri"])?.strip_prefix("spotify:track:")?;
            let url = format!("https://open.spotify.com/track/{track}");
            let mut row = Record::new(
                Provider::Spotify,
                &url,
                text(&item["title"])?,
                text(&item["subtitle"])?,
            )?;
            row.duration_ms = item["duration"]
                .as_u64()
                .filter(|ms| (1..=86_400_000).contains(ms));
            Some(row)
        })
        .collect();
    Some(PlaylistPage {
        title: text(&entity["title"])
            .or_else(|| text(&entity["name"]))
            .map(str::to_owned),
        total: Some(
            entity["trackCount"]
                .as_u64()
                .unwrap_or_default()
                .max(items.len() as u64),
        ),
        next: None,
        tracks,
    })
}

fn embedded_list(body: &str, id: &str) -> Option<PlaylistPage> {
    let doc = Document::from(body);
    list_from_state(&doc.select("script#__NEXT_DATA__").text(), id)
}

pub(super) async fn playlist(client: &SearchClient, id: &str) -> Result<PlaylistPage, String> {
    let url =
        Url::parse(&format!("https://embed.spotify.com/playlist/{id}")).map_err(|_| INVALID)?;
    let body = html(client, url, 2 * 1024 * 1024)
        .await
        .map_err(|e| format!("Spotify: {e}"))?;
    embedded_list(&body, id).ok_or_else(|| {
        "Spotify не показал треклист. Проверьте, что плейлист открыт для всех.".into()
    })
}

pub(super) async fn playlist_api(
    client: &SearchClient,
    id: &str,
    token: &str,
) -> Result<PlaylistPage, String> {
    let url = Url::parse(&format!(
        "https://api.spotify.com/v1/playlists/{id}?fields=id,name,tracks.total,tracks.items(track(id,name,duration_ms,popularity,artists(name),album(images),external_urls)),tracks.next"
    ))
    .map_err(|_| INVALID)?;
    let request = client
        .http()?
        .get(url)
        .header(reqwest::header::AUTHORIZATION, format!("Bearer {token}"));
    let mut data = request.send().await.map_err(|_| OFFLINE)?;
    match data.status() {
        StatusCode::OK => {}
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => return Err(DENIED.into()),
        StatusCode::NOT_FOUND => return Err(MISSING.into()),
        StatusCode::TOO_MANY_REQUESTS => return Err(LIMITED.into()),
        _ => return Err(format!("Сервис вернул ошибку {}.", data.status().as_u16())),
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = data.chunk().await.map_err(|_| OFFLINE)? {
        if bytes.len() + chunk.len() > 2 * 1024 * 1024 {
            return Err(BAD_RESPONSE.into());
        }
        bytes.extend_from_slice(&chunk);
    }
    let value: Value = serde_json::from_slice(&bytes).map_err(|_| BAD_RESPONSE)?;
    api_list(&value, id).ok_or_else(|| BAD_RESPONSE.into())
}

fn api_list(data: &Value, id: &str) -> Option<PlaylistPage> {
    if text(&data["id"])? != id {
        return None;
    }
    let tracks_obj = &data["tracks"];
    let items = tracks_obj["items"].as_array()?;
    let tracks = items
        .iter()
        .take(MAX_ROWS)
        .filter_map(|item| {
            let track = &item["track"];
            let track_id = text(&track["id"])?;
            let url = format!("https://open.spotify.com/track/{track_id}");
            let title = text(&track["name"])?;
            let artist = track["artists"]
                .as_array()
                .and_then(|a| a.first())
                .and_then(|a| text(&a["name"]))?;
            let mut row = Record::new(Provider::Spotify, &url, title, artist)?;
            row.popularity = track["popularity"].as_u64().filter(|n| *n <= 100);
            row.duration_ms = track["duration_ms"]
                .as_u64()
                .filter(|ms| (1..=86_400_000).contains(ms));
            row.artwork = track["album"]["images"]
                .as_array()
                .and_then(|imgs| imgs.first())
                .and_then(|img| text(&img["url"]))
                .map(str::to_owned);
            Some(row)
        })
        .collect();
    let total = tracks_obj["total"]
        .as_u64()
        .unwrap_or_default()
        .max(items.len() as u64);
    Some(PlaylistPage {
        title: text(&data["name"]).map(str::to_owned),
        total: Some(total),
        next: None,
        tracks,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "live public Spotify embed, no account or playback"]
    fn live_spotify_playlist() {
        let list = tauri::async_runtime::block_on(playlist(
            &SearchClient::default(),
            "37i9dQZF1DXcBWIGoYBM5M",
        ))
        .unwrap();
        println!("Spotify: {} visible tracks", list.tracks.len());
        assert!(list.tracks.iter().any(|row| row.duration_ms.is_some()));
    }

    #[test]
    fn public_playlist_checks_identity_and_ignores_episodes() {
        let id = "3cEYpjA9oz9GiPac4AsH4n";
        let state = serde_json::json!({"props":{"pageProps":{"state":{"data":{"entity":{
            "uri":format!("spotify:playlist:{id}"), "title":"On repeat", "trackCount":140,
            "trackList":[{"title":"One","subtitle":"Band","duration":125500,"uri":"spotify:track:11dFghVXANMlKmJXsNCbNl","audioPreview":"ignored"},
            {"title":"Show","subtitle":"DJ","uri":"spotify:episode:11dFghVXANMlKmJXsNCbNl"}]
        }}}}}});
        let body =
            format!(r#"<script id="__NEXT_DATA__" type="application/json">{state}</script>"#);
        let result = embedded_list(&body, id).unwrap();
        assert_eq!(result.total, Some(140));
        assert_eq!(result.tracks.len(), 1);
        assert_eq!(result.tracks[0].duration_ms, Some(125500));
        assert!(embedded_list(&body, "other").is_none());
    }

    #[test]
    fn web_api_list_parses_tracks_and_identity() {
        let id = "3cEYpjA9oz9GiPac4AsH4n";
        let data = serde_json::json!({
            "id": id,
            "name": "On repeat",
            "tracks": {
                "total": 140,
                "items": [
                    {"track": {"id":"11dFghVXANMlKmJXsNCbNl","name":"One","duration_ms":125500,"popularity":73,
                        "artists":[{"name":"Band"}],
                        "album":{"images":[{"url":"https://i.scdn.co/image/ab67616d0000b273demo"}]}}},
                    {"track": {"id":"21dFghVXANMlKmJXsNCbNl","name":"Two","duration_ms":121000,
                        "artists":[{"name":"DJ"}],
                        "album":{"images":[]}}}
                ]
            }
        });
        let result = api_list(&data, id).unwrap();
        assert_eq!(result.title.as_deref(), Some("On repeat"));
        assert_eq!(result.total, Some(140));
        assert_eq!(result.tracks.len(), 2);
        assert_eq!(result.tracks[0].duration_ms, Some(125500));
        assert_eq!(result.tracks[0].popularity, Some(73));
        assert_eq!(result.tracks[1].popularity, None);
        assert_eq!(result.tracks[0].artist, "Band");
        assert_eq!(
            result.tracks[0].url,
            "https://open.spotify.com/track/11dFghVXANMlKmJXsNCbNl"
        );
        assert_eq!(
            result.tracks[0].artwork.as_deref(),
            Some("https://i.scdn.co/image/ab67616d0000b273demo")
        );
        assert!(api_list(&data, "other").is_none());
    }

    #[test]
    fn only_the_requested_public_song() {
        let url = Url::parse("https://open.spotify.com/track/11dFghVXANMlKmJXsNCbNl").unwrap();
        let body = format!(
            r#"<meta property="og:type" content="music.song"><meta property="og:url" content="{url}"><meta property="og:title" content="Test"><meta property="og:description" content="Band · Song · 2020"><meta property="music:duration" content="195"><meta property="og:audio" content="ignored">"#
        );
        let row = song(&body, &url).unwrap();
        assert_eq!(row.artist, "Band");
        assert_eq!(row.duration_ms, Some(195000));
        assert!(row.stream.is_none() && row.download.is_none());
        assert!(song(&body.replace("11dF", "12dF"), &url).is_none());
    }
}
