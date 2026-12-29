use super::{
    providers::{endpoint, text},
    *,
};
use dom_query::Document;

#[derive(Deserialize)]
pub struct AlbumHint {
    pub(super) count: u64,
    pub(super) date: String,
}

#[derive(Serialize)]
pub struct Edition {
    pub(super) provider: Provider,
    pub(super) page: String,
    pub(super) artist: String,
    pub(super) title: String,
    pub(super) date: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) artwork: Option<String>,
    pub(super) tracks: Vec<Record>,
}

fn cover(value: &Value, host: &str) -> Option<String> {
    let link = text(value)?;
    let url = Url::parse(link).ok()?;
    (clean(&url) && url.host_str() == Some(host) && link.len() <= 2048).then(|| link.to_owned())
}

pub(crate) fn isrc(v: &Value) -> Option<String> {
    let code = text(v)?.replace('-', "").to_ascii_uppercase();
    (code.len() == 12
        && code.bytes().enumerate().all(|(i, c)| match i {
            0..=1 => c.is_ascii_uppercase(),
            2..=4 => c.is_ascii_alphanumeric(),
            _ => c.is_ascii_digit(),
        }))
    .then_some(code)
}

pub(crate) fn duration(raw: &str) -> Option<u64> {
    let mut tail = raw.strip_prefix("PT")?;
    let mut seconds = 0u64;
    for (unit, factor) in [('H', 3600), ('M', 60), ('S', 1)] {
        if let Some((number, rest)) = tail.split_once(unit) {
            seconds = seconds.checked_add(number.parse::<u64>().ok()?.checked_mul(factor)?)?;
            tail = rest;
        }
    }
    if !tail.is_empty() || !(1..=86400).contains(&seconds) {
        return None;
    }
    Some(seconds * 1000)
}

fn structured_music(document: &str, page: &str, kind: &str) -> Option<Value> {
    let html = Document::from(document);
    html.select("script[type='application/ld+json']")
        .iter()
        .take(8)
        .find_map(|script| {
            let raw = script.text();
            if raw.len() > 512 * 1024 {
                return None;
            }
            let d: Value = serde_json::from_str(&raw).ok()?;
            (d["@type"] == kind && d["url"] == page).then_some(d)
        })
}

pub(super) fn audiomack_track(document: &str, page: &str) -> Option<Record> {
    let data = structured_music(document, page, "MusicRecording")?;
    let artist = &data["byArtist"];
    if artist["url"] != page.split_once("/song/")?.0 {
        return None;
    }
    let mut row = Record::new(
        Provider::Audiomack,
        page,
        text(&data["name"])?,
        text(&artist["name"])?,
    )?;
    row.duration_ms = Some(duration(text(&data["duration"])?)?);
    row.isrc = isrc(&data["isrcCode"]);
    row.album_title = text(&data["inAlbum"]["name"]).map(|s| s.chars().take(250).collect());
    row.artwork = cover(&data["image"], "i.audiomack.com");
    Some(row)
}

fn audiomack_data(document: &str, page: &str) -> Option<Edition> {
    let data = structured_music(document, page, "MusicAlbum")?;
    let title = text(&data["name"])?;
    let artist = text(&data["byArtist"]["name"])?;
    let owner = page.split_once("/album/")?.0;
    if data["byArtist"]["url"] != owner {
        return None;
    }
    let tracks = data["track"].as_array()?;
    if !(1..=200).contains(&tracks.len()) || data["numTracks"].as_u64() != Some(tracks.len() as u64)
    {
        return None;
    }
    let prefix = format!("{owner}/song/");
    let tracks = tracks
        .iter()
        .map(|s| {
            let url = text(&s["url"])?;
            if s["@type"] != "MusicRecording" || !url.starts_with(&prefix) {
                return None;
            }
            let mut row = Record::new(
                Provider::Audiomack,
                url,
                text(&s["name"])?,
                text(&s["byArtist"]["name"])?,
            )?;
            row.isrc = isrc(&s["isrcCode"]);
            row.album_title = Some(title.into());
            row.duration_ms = Some(duration(text(&s["duration"])?)?);
            Some(row)
        })
        .collect::<Option<Vec<_>>>()?;
    Some(Edition {
        provider: Provider::Audiomack,
        page: page.into(),
        artist: artist.into(),
        title: title.into(),
        date: text(&data["datePublished"]).unwrap_or_default().into(),
        artwork: cover(&data["image"], "i.audiomack.com"),
        tracks,
    })
}

fn slug(s: &str) -> String {
    s.split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("-")
        .to_ascii_lowercase()
}

fn deezer_row(s: &Value, album: &str, upc: Option<&str>) -> Option<Record> {
    let id = s["id"].as_u64()?;
    let page = format!("https://www.deezer.com/track/{id}");
    let mut row = Record::new(
        Provider::Deezer,
        &page,
        text(&s["title"])?,
        text(&s["artist"]["name"])?,
    )?;
    row.duration_ms = Some(s["duration"].as_u64().filter(|n| (1..=86400).contains(n))? * 1000);
    row.popularity = super::providers::count(&s["rank"]);
    row.isrc = isrc(&s["isrc"]);
    row.upc = upc.map(str::to_owned);
    row.album_title = Some(album.into());
    Some(row)
}

pub(super) fn deezer_track(s: &Value) -> Option<Record> {
    let mut row = deezer_row(s, text(&s["album"]["title"]).unwrap_or_default(), None)?;
    row.artwork = cover(&s["album"]["cover_medium"], "cdn-images.dzcdn.net")
        .filter(|url| url.starts_with("https://cdn-images.dzcdn.net/images/cover/"));
    if let Some(list) = s["contributors"].as_array() {
        let names = list
            .iter()
            .filter_map(|r| text(&r["name"]))
            .collect::<Vec<_>>();
        if !names.is_empty() {
            row.artist = names.join(", ").chars().take(200).collect();
        }
    }
    Some(row)
}

impl Catalog {
    pub(super) async fn audiomack_album(
        &self,
        client: &SearchClient,
        page: &str,
    ) -> Result<Edition, String> {
        if provider(page) != Some(Provider::Audiomack) || !page.contains("/album/") {
            return Err(INVALID.into());
        }
        let html = client
            .document(Url::parse(page).map_err(|_| INVALID)?, 2 * 1024 * 1024)
            .await
            .map_err(|_| OFFLINE)?;
        audiomack_data(&html, page).ok_or_else(|| MISSING.into())
    }

    async fn deezer_album(&self, client: &SearchClient, lookup: &str) -> Result<Edition, String> {
        let meta = self
            .json(
                client,
                Provider::Deezer,
                endpoint(&format!("https://api.deezer.com/album/{lookup}"), &[]),
            )
            .await?;
        let id = meta["id"].as_u64().ok_or(MISSING)?;
        if digits(lookup) && lookup != id.to_string() {
            return Err(MISSING.into());
        }
        let title = text(&meta["title"]).ok_or(MISSING)?;
        let upc = text(&meta["upc"]).filter(|s| digits(s) && (12..=14).contains(&s.len()));
        if let Some(expected) = lookup.strip_prefix("upc:")
            && upc != Some(expected)
        {
            return Err(MISSING.into());
        }
        let items = self
            .json(
                client,
                Provider::Deezer,
                endpoint(
                    &format!("https://api.deezer.com/album/{id}/tracks"),
                    &[("limit", "200")],
                ),
            )
            .await?;
        let list = items["data"].as_array().ok_or(BAD_RESPONSE)?;
        if !(1..=200).contains(&list.len()) || meta["nb_tracks"].as_u64() != Some(list.len() as u64)
        {
            return Err(MISSING.into());
        }
        let tracks = list
            .iter()
            .map(|s| deezer_row(s, title, upc))
            .collect::<Option<Vec<_>>>()
            .ok_or(BAD_RESPONSE)?;
        Ok(Edition {
            provider: Provider::Deezer,
            page: format!("https://www.deezer.com/album/{id}"),
            title: title.into(),
            artist: text(&meta["artist"]["name"]).ok_or(MISSING)?.into(),
            date: text(&meta["release_date"]).unwrap_or_default().into(),
            artwork: cover(&meta["cover_big"], "cdn-images.dzcdn.net")
                .or_else(|| cover(&meta["cover_medium"], "cdn-images.dzcdn.net")),
            tracks,
        })
    }

    pub(super) async fn deezer_link(
        &self,
        client: &SearchClient,
        page: &str,
    ) -> Result<Vec<Record>, String> {
        let id = page
            .rsplit('/')
            .next()
            .filter(|s| digits(s))
            .ok_or(INVALID)?;
        if page.contains("/album/") {
            return Ok(self.deezer_album(client, id).await?.tracks);
        }
        let s = self
            .json(
                client,
                Provider::Deezer,
                endpoint(&format!("https://api.deezer.com/track/{id}"), &[]),
            )
            .await?;
        let row = deezer_track(&s).ok_or(MISSING)?;
        if row.url != page {
            return Err(MISSING.into());
        }
        Ok(vec![row])
    }

    async fn edition(
        &self,
        client: &SearchClient,
        source: Provider,
        artist: &str,
        album: &str,
        upc: Option<&str>,
        hint: Option<&AlbumHint>,
    ) -> Result<Edition, String> {
        match source {
            Provider::Yandex | Provider::Ytmusic => {
                self.music_edition(client, source, artist, album, hint)
                    .await
            }
            Provider::Audiomack => {
                let page = format!(
                    "https://audiomack.com/{}/album/{}",
                    slug(artist),
                    slug(album)
                );
                self.audiomack_album(client, &page).await
            }
            Provider::Deezer => {
                if let Some(code) = upc.filter(|s| digits(s) && (12..=14).contains(&s.len()))
                    && let Ok(found) = self.deezer_album(client, &format!("upc:{code}")).await
                {
                    return Ok(found);
                }
                let query = format!("{artist} {album}");
                let d = self
                    .json(
                        client,
                        source,
                        endpoint(
                            "https://api.deezer.com/search/album",
                            &[("q", &query), ("limit", "15")],
                        ),
                    )
                    .await?;
                let mut ids = d["data"]
                    .as_array()
                    .ok_or(MISSING)?
                    .iter()
                    .filter(|item| {
                        text(&item["title"])
                            .is_some_and(|s| s.to_lowercase() == album.to_lowercase())
                            && text(&item["artist"]["name"])
                                .is_some_and(|s| s.to_lowercase() == artist.to_lowercase())
                    })
                    .filter_map(|v| v["id"].as_u64());
                let id = ids.next().ok_or(MISSING)?;
                if ids.next().is_some() {
                    return Err(MISSING.into());
                }
                self.deezer_album(client, &id.to_string()).await
            }
            Provider::Archive => {
                let words: Vec<_> = album
                    .split(|c: char| !c.is_alphanumeric())
                    .filter(|w| !w.is_empty())
                    .collect();
                let name = artist
                    .split(|c: char| !c.is_alphanumeric())
                    .filter(|w| !w.is_empty())
                    .collect::<Vec<_>>()
                    .join(" ");
                if words.is_empty() || name.is_empty() {
                    return Err(INVALID.into());
                }
                let mut titles = format!("title:(\"{}\")", words.join(" "));
                if (3..=8).contains(&words.len()) {
                    let initials: String = words.iter().filter_map(|s| s.chars().next()).collect();
                    titles.push_str(&format!(" OR title:(\"{initials}\")"));
                }
                let q = format!(
                    "mediatype:audio AND creator:(\"{name}\") AND ({titles}) AND licenseurl:*"
                );
                let d = self
                    .json(
                        client,
                        source,
                        endpoint(
                            "https://archive.org/advancedsearch.php",
                            &[
                                ("q", &q),
                                ("fl[]", "identifier"),
                                ("fl[]", "licenseurl"),
                                ("rows", "8"),
                                ("output", "json"),
                            ],
                        ),
                    )
                    .await?;
                let mut ids = d["response"]["docs"]
                    .as_array()
                    .ok_or(MISSING)?
                    .iter()
                    .filter(|v| v["licenseurl"] == PUBLIC_MARK)
                    .filter_map(|v| text(&v["identifier"]))
                    .filter(|s| component(s));
                let id = ids.next().ok_or(MISSING)?;
                if ids.next().is_some() {
                    return Err(MISSING.into());
                }
                self.marked_edition(client, id).await
            }
            _ => Err(INVALID.into()),
        }
    }

    async fn marked_edition(&self, client: &SearchClient, id: &str) -> Result<Edition, String> {
        if !component(id) {
            return Err(INVALID.into());
        }
        let data = self
            .json(
                client,
                Provider::Archive,
                endpoint(&format!("https://archive.org/metadata/{id}"), &[]),
            )
            .await?;
        let m = &data["metadata"];
        let tracks = providers::archive_rows(&data, id, true);
        if tracks.is_empty() {
            return Err(MISSING.into());
        }
        Ok(Edition {
            provider: Provider::Archive,
            page: format!("https://archive.org/details/{id}"),
            artist: text(&m["creator"]).ok_or(MISSING)?.into(),
            title: text(&m["title"]).ok_or(MISSING)?.into(),
            date: text(&m["date"]).unwrap_or_default().into(),
            artwork: tracks.first().and_then(|row| row.artwork.clone()),
            tracks,
        })
    }

    pub(crate) async fn confirmed_copy(
        &self,
        client: &SearchClient,
        item: &str,
        page: &str,
        duration: Option<u64>,
    ) -> Result<(String, Record), String> {
        if !archive_collection(item)
            || provider(page) != Some(Provider::Archive)
            || !page.starts_with(&format!("{item}/"))
        {
            return Err(INVALID.into());
        }
        let id = item.rsplit('/').next().ok_or(INVALID)?;
        let edition = self.marked_edition(client, id).await?;
        let row = edition
            .tracks
            .into_iter()
            .find(|row| row.url == page)
            .ok_or(MISSING)?;
        Self::checked_copy(row, duration)
    }
}

#[tauri::command]
pub async fn release_edition(
    client: State<'_, SearchClient>,
    catalog: State<'_, Catalog>,
    source: Provider,
    artist: String,
    album: String,
    upc: Option<String>,
    hint: Option<AlbumHint>,
) -> Result<Edition, String> {
    if [&artist, &album]
        .iter()
        .any(|s| s.trim().is_empty() || s.chars().count() > 250)
    {
        return Err(INVALID.into());
    }
    tokio::time::timeout(
        Duration::from_secs(10),
        catalog.edition(
            &client,
            source,
            artist.trim(),
            album.trim(),
            upc.as_deref(),
            hint.as_ref(),
        ),
    )
    .await
    .map_err(|_| OFFLINE)?
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_public_provider_covers_are_displayed() {
        let host = "cdn-images.dzcdn.net";
        assert!(
            cover(
                &serde_json::json!("https://cdn-images.dzcdn.net/images/cover/test.jpg"),
                host
            )
            .is_some()
        );
        for raw in [
            "http://cdn-images.dzcdn.net/test",
            "https://cdn-images.dzcdn.net.evil.org/test",
            "https://i.audiomack.com/test",
            "https://user@cdn-images.dzcdn.net/test",
        ] {
            assert!(cover(&Value::from(raw), host).is_none());
        }
    }

    #[test]
    fn recording_identity_is_metadata_only() {
        let page = "https://audiomack.com/demo/album/title";
        let raw = r#"<script type="application/ld+json">{"@type":"MusicAlbum","name":"Title","url":"https://audiomack.com/demo/album/title","byArtist":{"name":"Demo","url":"https://audiomack.com/demo"},"numTracks":1,"track":[{"@type":"MusicRecording","name":"Story","byArtist":{"name":"Demo"},"url":"https://audiomack.com/demo/song/story","isrcCode":"US-AAA-11-00001","duration":"PT1M32S","audio":"ignored"}]}</script>"#;
        let album = audiomack_data(raw, page).unwrap();
        let row = &album.tracks[0];
        assert_eq!(row.isrc.as_deref(), Some("USAAA1100001"));
        assert_eq!(row.duration_ms, Some(92000));
        assert!(row.download.is_none() && row.stream.is_none());
        assert!(!serde_json::to_string(&album).unwrap().contains("ignored"));
        assert!(audiomack_data(&raw.replace("demo/song", "other/song"), page).is_none());
        assert!(audiomack_data(raw, "https://audiomack.com/other/album/title").is_none());
        for bad in ["PT", "PT0S", "PT999H", "PT2S1M", "PT1Sx"] {
            assert_eq!(duration(bad), None);
        }
    }
    #[test]
    fn mark_is_separate_from_open_licences_and_respects_restrictions() {
        let mut item = serde_json::json!({"metadata":{"identifier":"test","licenseurl":PUBLIC_MARK,"mediatype":"audio"},"files":[{"name":"Song.mp3","source":"original","length":96}]});
        assert!(providers::archive(&item, "test").is_empty());
        let rows = providers::archive_rows(&item, "test", true);
        assert_eq!(rows.len(), 1);
        assert!(rows[0].stream.is_none() && !rows[0].catalog.downloadable);
        assert!(!serde_json::to_string(&rows).unwrap().contains("/download/"));
        item["files"][0]["private"] = Value::Bool(true);
        assert!(providers::archive_rows(&item, "test", true).is_empty());
        item["files"][0]["private"] = Value::Bool(false);
        item["metadata"]["nodownload"] = Value::Bool(true);
        assert!(providers::archive_rows(&item, "test", true).is_empty());
    }
}
