use super::*;

pub(super) fn endpoint(base: &str, args: &[(&str, &str)]) -> Url {
    Url::parse_with_params(base, args).expect("static catalogue endpoint")
}

pub(super) fn search_country(term: &str) -> &'static str {
    if term.contains(['ё', 'Ё']) || term.chars().any(|c| ('А'..='я').contains(&c)) {
        "ru"
    } else {
        "us"
    }
}

pub(super) fn text(v: &Value) -> Option<&str> {
    v.as_str()
        .or_else(|| v.as_array()?.first()?.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

fn yes(v: &Value) -> bool {
    v.as_bool() == Some(true) || v.as_u64() == Some(1) || matches!(v.as_str(), Some("1" | "true"))
}

pub(super) fn count(v: &Value) -> Option<u64> {
    v.as_u64()
        .or_else(|| v.as_str()?.trim().parse().ok())
        .filter(|n| *n <= 9_007_199_254_740_991)
}

fn millis(v: &Value) -> Option<u64> {
    let sec = v.as_f64().or_else(|| {
        text(v)?
            .split(':')
            .try_fold(0.0, |n, part| Some(n * 60.0 + part.parse::<f64>().ok()?))
    })?;
    (sec > 0.0 && sec <= 86400.0).then_some((sec * 1000.0).round() as u64)
}

fn cc(v: &Value) -> Option<String> {
    let link = text(v)?.replacen("http://", "https://", 1);
    license(&link).then_some(link)
}

fn media(v: &Value, origin: Provider) -> Option<String> {
    let url = text(v)?;
    (url.len() <= 4096 && media_host(&Url::parse(url).ok()?) == Some(origin))
        .then(|| url.to_owned())
}

impl Record {
    pub(crate) fn new(origin: Provider, page: &str, title: &str, artist: &str) -> Option<Self> {
        if provider(page) != Some(origin) || title.trim().is_empty() {
            return None;
        }
        Some(Self {
            url: page.into(),
            title: title.trim().chars().take(500).collect(),
            artist: artist.trim().chars().take(200).collect(),
            duration_ms: None,
            plays: None,
            popularity: None,
            album_title: None,
            album_position: None,
            isrc: None,
            upc: None,
            from_filename: false,
            artwork: None,
            stream: None,
            download: None,
            catalog: Info {
                provider: origin,
                downloadable: false,
                license: None,
                playlist: None,
            },
        })
    }

    fn cover(&mut self, value: &Value) {
        self.artwork = text(value).filter(|s| artwork(s)).map(str::to_owned);
    }

    fn source(&mut self, stream: String, download: Option<String>) {
        self.stream = Some(stream);
        self.catalog.downloadable = download.is_some();
        self.download = download;
    }
}

pub(super) fn hearthis(v: &Value) -> Option<Record> {
    if yes(&v["private"]) || yes(&v["is_live_video"]) {
        return None;
    }
    let page = text(&v["permalink_url"])?.trim_end_matches('/');
    let mut row = Record::new(
        Provider::Hearthis,
        page,
        text(&v["title"])?,
        text(&v["user"]["username"]).unwrap_or("HearThis"),
    )?;
    let stream = media(&v["stream_url"], Provider::Hearthis)?;
    let download = media(&v["download_url"], Provider::Hearthis).filter(|_| {
        yes(&v["downloadable"])
            && !yes(&v["fan_exclusive_download"])
            && text(&v["download_filename"]).is_some_and(|n| n.to_lowercase().ends_with(".mp3"))
    });
    row.source(stream, download);
    row.duration_ms = millis(&v["duration"]);
    row.plays = count(&v["playback_count"]);
    row.cover(&v["artwork_url"]);
    if let Some(cover) = row.artwork.as_mut()
        && let Some(pos) = cover.find('?')
    {
        cover.truncate(pos);
    }
    Some(row)
}

pub(super) fn archive(data: &Value, id: &str) -> Vec<Record> {
    archive_rows(data, id, false)
}

pub(super) fn archive_rows(data: &Value, id: &str, marked: bool) -> Vec<Record> {
    let m = &data["metadata"];
    let license = if marked {
        if text(&m["licenseurl"]) != Some(PUBLIC_MARK) {
            return vec![];
        }
        PUBLIC_MARK.to_string()
    } else if let Some(value) = cc(&m["licenseurl"]) {
        value
    } else {
        return vec![];
    };
    if m["identifier"] != id
        || m["mediatype"] != "audio"
        || yes(&data["is_dark"])
        || yes(&m["access-restricted-item"])
        || yes(&m["nodownload"])
        || yes(&m["is_dark"])
        || yes(&data["access-restricted-item"])
        || yes(&data["nodownload"])
        || !component(id)
    {
        return vec![];
    }
    data["files"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|file| {
            let name = text(&file["name"])?;
            if yes(&file["private"])
                || yes(&file["nodownload"])
                || yes(&file["access-restricted-item"])
                || (marked && file["source"] != "original")
                || !name.to_ascii_lowercase().ends_with(".mp3")
                || name.contains(['/', '\\', '\0'])
            {
                return None;
            }
            let mut page = Url::parse("https://archive.org/details/").ok()?;
            page.path_segments_mut()
                .ok()?
                .pop_if_empty()
                .push(id)
                .push(name);
            let artist = text(&file["artist"])
                .or_else(|| text(&file["creator"]))
                .or_else(|| text(&m["creator"]))
                .unwrap_or("Internet Archive");
            let mut row = Record::new(
                Provider::Archive,
                page.as_str(),
                text(&file["title"]).unwrap_or(&name[..name.len() - 4]),
                artist,
            )?;
            row.duration_ms = millis(&file["length"]);
            row.from_filename = text(&file["title"]).is_none();
            row.album_title = text(&file["album"])
                .or_else(|| text(&m["title"]))
                .map(|s| s.chars().take(250).collect());
            row.artwork = Some(format!("https://archive.org/services/img/{id}"));
            row.catalog.license = Some(license.clone());
            let audio = page.as_str().replacen("/details/", "/download/", 1);
            if marked {
                row.download = Some(audio);
            } else {
                row.source(audio.clone(), Some(audio));
            }
            Some(row)
        })
        .take(80)
        .collect()
}

pub(super) fn ccmixter(v: &Value) -> Option<Record> {
    let license = cc(&v["license_url"])?;
    let page = text(&v["file_page_url"])?.replacen("http://", "https://", 1);
    let mut row = Record::new(
        Provider::Ccmixter,
        &page,
        text(&v["upload_name"])?,
        text(&v["user_real_name"]).unwrap_or("ccMixter"),
    )?;
    let (file, source) = v["files"].as_array()?.iter().find_map(|f| {
        let u = media(&f["download_url"], Provider::Ccmixter)?;
        (f["file_format_info"]["mime_type"] == "audio/mpeg"
            && u.to_ascii_lowercase().ends_with(".mp3"))
        .then_some((f, u))
    })?;
    row.duration_ms = millis(&file["file_format_info"]["ps"]);
    row.catalog.license = Some(license);
    row.source(source.clone(), Some(source));
    Some(row)
}

pub(super) fn openverse(v: &Value) -> Option<Record> {
    let license = cc(&v["license_url"])?;
    let id = text(&v["id"])?;
    if !uuid(id) || yes(&v["mature"]) {
        return None;
    }
    let mut row = Record::new(
        Provider::Openverse,
        &format!("https://openverse.org/audio/{id}"),
        text(&v["title"])?,
        text(&v["creator"]).unwrap_or("Openverse"),
    )?;
    let source = match (text(&v["source"])?, text(&v["filetype"])?) {
        ("jamendo", "mp3" | "mp31" | "mp32") => media(&v["url"], Provider::Jamendo)?,
        ("wikimedia_audio", "mp3") => media(&v["url"], Provider::Openverse)?,
        _ => return None,
    };
    row.duration_ms = v["duration"]
        .as_u64()
        .filter(|&ms| ms > 0 && ms <= 86_400_000);
    row.catalog.license = Some(license);
    row.source(source, None);
    Some(row)
}

pub(super) fn jamendo(v: &Value) -> Option<Record> {
    let id = text(&v["id"])?;
    let mut row = Record::new(
        Provider::Jamendo,
        &format!("https://www.jamendo.com/track/{id}"),
        text(&v["name"])?,
        text(&v["artist_name"])?,
    )?;
    row.duration_ms = millis(&v["duration"]);
    row.cover(&v["image"]);
    row.catalog.license = cc(&v["license_ccurl"]);
    row.source(media(&v["audio"], Provider::Jamendo)?, None);
    Some(row)
}

pub(super) fn audius(v: &Value) -> Option<Record> {
    let id = text(&v["id"])?;
    if !component(id)
        || !yes(&v["is_streamable"])
        || yes(&v["is_stream_gated"])
        || yes(&v["is_unlisted"])
        || !v["stream_conditions"].is_null()
    {
        return None;
    }
    let page = format!("https://audius.co{}", text(&v["permalink"])?);
    let mut row = Record::new(
        Provider::Audius,
        &page,
        text(&v["title"])?,
        text(&v["user"]["name"])?,
    )?;
    row.duration_ms = millis(&v["duration"]);
    row.plays = count(&v["play_count"]);
    let mut stream = endpoint(
        &format!("https://api.audius.co/v1/tracks/{id}/stream"),
        &[("app_name", "Sealify")],
    );
    if let Some(k) = audius_key() {
        stream.query_pairs_mut().append_pair("api_key", &k);
    }
    row.source(stream.into(), None);
    Some(row)
}

fn audius_key() -> Option<String> {
    std::env::var("SEALIFY_AUDIUS_API_KEY")
        .ok()
        .or_else(|| option_env!("SEALIFY_AUDIUS_API_KEY").map(str::to_owned))
        .filter(|s| !s.trim().is_empty())
}

pub(super) fn apple(v: &Value) -> Option<Record> {
    if v["kind"] != "song" {
        return None;
    }
    let mut page = Url::parse(text(&v["trackViewUrl"])?).ok()?;
    let id = v["trackId"].as_u64()?.to_string();
    page.set_query(None);
    page.query_pairs_mut().append_pair("i", &id);
    let mut row = Record::new(
        Provider::Apple,
        page.as_str(),
        text(&v["trackName"])?,
        text(&v["artistName"])?,
    )?;
    row.cover(&v["artworkUrl100"]);
    row.album_title = text(&v["collectionName"]).map(|s| s.chars().take(250).collect());
    row.duration_ms = v["trackTimeMillis"].as_u64();
    Some(row)
}

fn parse_list(v: &Value, parse: fn(&Value) -> Option<Record>) -> Result<Vec<Record>, String> {
    let mut seen = std::collections::HashSet::new();
    let rows = v.as_array().ok_or(BAD_RESPONSE)?;
    Ok(rows
        .iter()
        .filter_map(parse)
        .filter(|t| seen.insert(t.url.clone()))
        .take(20)
        .collect())
}

impl Catalog {
    pub(super) async fn archive_item(
        &self,
        client: &SearchClient,
        id: &str,
    ) -> Result<Vec<Record>, String> {
        if !component(id) {
            return Err(INVALID.into());
        }
        let u = Url::parse(&format!("https://archive.org/metadata/{id}")).map_err(|_| INVALID)?;
        Ok(archive(&self.json(client, Provider::Archive, u).await?, id))
    }

    async fn archive_search(
        &self,
        client: &SearchClient,
        term: &str,
    ) -> Result<Vec<Record>, String> {
        let words = term
            .split(|c: char| !c.is_alphanumeric())
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" ");
        if words.is_empty() {
            return Ok(vec![]);
        }
        let q = format!(
            "mediatype:audio AND collection:netlabels AND licenseurl:* AND (title:(\"{words}\") OR creator:(\"{words}\") OR subject:(\"{words}\"))"
        );
        let url = endpoint(
            "https://archive.org/advancedsearch.php",
            &[
                ("q", &q),
                ("fl[]", "identifier"),
                ("rows", "4"),
                ("output", "json"),
            ],
        );
        let data = self.json(client, Provider::Archive, url).await?;
        let docs = data["response"]["docs"].as_array().ok_or(BAD_RESPONSE)?;
        let ids: Vec<String> = docs
            .iter()
            .take(4)
            .filter_map(|doc| text(&doc["identifier"]).map(str::to_owned))
            .collect();
        let mut jobs = stream::iter(ids)
            .map(|id: String| async move { self.archive_item(client, &id).await })
            .buffered(3);
        let mut items = Vec::new();
        let mut error = None;
        while let Some(result) = jobs.next().await {
            match result {
                Ok(rows) => items.extend(rows.into_iter().take(5)),
                Err(e) => error = Some(e),
            }
        }
        if items.is_empty()
            && let Some(e) = error
        {
            return Err(e);
        }
        let term = term.to_lowercase();
        items.sort_by_key(|row| !row.title.to_lowercase().contains(&term));
        Ok(items)
    }

    async fn apple_search(&self, client: &SearchClient, term: &str) -> Result<Vec<Record>, String> {
        let country = search_country(term);
        let name = term.to_lowercase();
        let query = endpoint(
            "https://itunes.apple.com/search",
            &[
                ("term", term),
                ("country", country),
                ("entity", "song"),
                ("limit", "15"),
            ],
        );
        let songs = self.json(client, Provider::Apple, query).await?;
        let mut rows = parse_list(&songs["results"], apple)?;
        if !rows.iter().any(|t| t.artist.to_lowercase() == name)
            && let Ok(artists) = self.artists(client, term).await
            && let Some(artist) = artists.iter().find(|a| a.name.to_lowercase() == name)
        {
            let url = endpoint(
                "https://itunes.apple.com/lookup",
                &[
                    ("id", &artist.id),
                    ("entity", "song"),
                    ("country", country),
                    ("limit", "20"),
                ],
            );
            if let Ok(d) = self.json(client, Provider::Apple, url).await
                && let Ok(more) = parse_list(&d["results"], apple)
            {
                rows.splice(0..0, more);
            }
        }
        let mut seen = std::collections::HashSet::new();
        rows.retain(|row| seen.insert(row.url.clone()));
        rows.truncate(20);
        Ok(rows)
    }

    pub(super) async fn fetch(
        &self,
        client: &SearchClient,
        source: Provider,
        query: &str,
        page: Option<&str>,
    ) -> Result<Vec<Record>, String> {
        use Provider::*;
        let last = page.and_then(|s| s.rsplit('/').next());
        match source {
            Yandex | Ytmusic | Vk => self.music_search(client, source, query).await,
            Deezer if page.is_none() => {
                let url = endpoint(
                    "https://api.deezer.com/search/track",
                    &[("q", query), ("limit", "20")],
                );
                parse_list(
                    &self.json(client, source, url).await?["data"],
                    editions::deezer_track,
                )
            }
            Spotify | Deezer | Youtube => {
                Err("Для поиска в Sealify укажите исполнителя и название трека.".into())
            }
            Hearthis => {
                if let Some(page) = page {
                    let path = page.strip_prefix("https://hearthis.at/").ok_or(INVALID)?;
                    let url = Url::parse(&format!("https://api-v2.hearthis.at/{path}/"))
                        .map_err(|_| INVALID)?;
                    let data = self.json(client, source, url).await?;
                    return Ok(hearthis(&data).into_iter().collect());
                }
                let url = endpoint(
                    "https://api-v2.hearthis.at/search/",
                    &[("type", "tracks"), ("t", query), ("count", "15")],
                );
                parse_list(&self.json(client, source, url).await?, hearthis)
            }
            Archive => match page {
                Some(s) => {
                    self.archive_item(client, s.split('/').nth(4).ok_or(INVALID)?)
                        .await
                }
                None => self.archive_search(client, query).await,
            },
            Ccmixter => {
                let params = if let Some(id) = last {
                    vec![("f", "json"), ("ids", id), ("limit", "1")]
                } else {
                    vec![
                        ("f", "json"),
                        ("limit", "2"),
                        ("search", query),
                        ("lic", "by"),
                    ]
                };
                let url = endpoint("https://ccmixter.org/api/query", &params);
                parse_list(&self.json(client, source, url).await?, ccmixter)
            }
            Openverse => {
                if let Some(id) = last {
                    let url = Url::parse(&format!("https://api.openverse.org/v1/audio/{id}/"))
                        .map_err(|_| INVALID)?;
                    return Ok(openverse(&self.json(client, source, url).await?)
                        .into_iter()
                        .collect());
                }
                let url = endpoint(
                    "https://api.openverse.org/v1/audio/",
                    &[("q", query), ("category", "music"), ("page_size", "16")],
                );
                parse_list(&self.json(client, source, url).await?["results"], openverse)
            }
            Jamendo => {
                let key = std::env::var("SEALIFY_JAMENDO_CLIENT_ID")
                    .ok()
                    .or_else(|| option_env!("SEALIFY_JAMENDO_CLIENT_ID").map(str::to_owned))
                    .filter(|s| !s.trim().is_empty())
                    .ok_or("Для Jamendo нужен Client ID приложения. Доступны ссылки на сайт.")?;
                let url = endpoint(
                    "https://api.jamendo.com/v3.0/tracks/",
                    &[
                        ("client_id", &key),
                        ("format", "json"),
                        ("audioformat", "mp32"),
                        ("limit", "15"),
                        last.map_or(("search", query), |id| ("id", id)),
                    ],
                );
                let data = self.json(client, source, url).await?;
                if data["headers"]["status"] != "success" {
                    return Err(DENIED.into());
                }
                parse_list(&data["results"], jamendo)
            }
            Audius => {
                let mut url = if let Some(page) = page {
                    endpoint("https://api.audius.co/v1/resolve", &[("url", page)])
                } else {
                    endpoint(
                        "https://api.audius.co/v1/tracks/search",
                        &[("query", query), ("limit", "15")],
                    )
                };
                url.query_pairs_mut().append_pair("app_name", "Sealify");
                if let Some(k) = audius_key() {
                    url.query_pairs_mut().append_pair("api_key", &k);
                }
                let data = self.json(client, source, url).await?;
                if page.is_some() {
                    return Ok(audius(&data["data"]).into_iter().collect());
                }
                parse_list(&data["data"], audius)
            }
            Audiomack => {
                let page = page.ok_or("Вставьте ссылку Audiomack на трек или альбом.")?;
                if page.contains("/song/")
                    && let Ok(html) = client
                        .document(Url::parse(page).map_err(|_| INVALID)?, 2 * 1024 * 1024)
                        .await
                    && let Some(track) = editions::audiomack_track(&html, page)
                {
                    return Ok(vec![track]);
                }
                let url = endpoint(
                    "https://creators.audiomack.com/oembed",
                    &[("url", page), ("format", "json")],
                );
                let d = self.json(client, source, url).await?;
                if d["provider_name"] != "Audiomack" || d["type"] != "rich" || d["url"] != page {
                    return Err(MISSING.into());
                }
                let mut row = Record::new(
                    source,
                    page,
                    text(&d["title"]).ok_or(MISSING)?,
                    text(&d["author_name"]).unwrap_or("Audiomack"),
                )
                .ok_or(INVALID)?;
                row.cover(&d["thumbnail_url"]);
                Ok(vec![row])
            }
            Apple => {
                if let Some(page) = page {
                    let u = Url::parse(page).map_err(|_| INVALID)?;
                    let id = u
                        .query()
                        .and_then(|q| q.strip_prefix("i="))
                        .or(last)
                        .ok_or(INVALID)?;
                    let country = u.path().split('/').nth(1).ok_or(INVALID)?;
                    let url = endpoint(
                        "https://itunes.apple.com/lookup",
                        &[
                            ("country", country),
                            ("entity", "song"),
                            ("id", id),
                            ("limit", "200"),
                        ],
                    );
                    let d = self.json(client, source, url).await?;
                    return Ok(d["results"]
                        .as_array()
                        .ok_or(BAD_RESPONSE)?
                        .iter()
                        .filter_map(apple)
                        .take(200)
                        .collect());
                }
                self.apple_search(client, query).await
            }
        }
    }
}
