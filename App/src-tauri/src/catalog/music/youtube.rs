use super::*;

const SERVICE: Provider = Provider::Ytmusic;
const BASE: &str = "https://music.youtube.com";
const LIMIT: usize = 4 * 1024 * 1024;

fn listing(body: &str) -> Result<Value, String> {
    const PREFIX: &str = "var ytInitialData = ";
    for (at, _) in body.match_indices(PREFIX).take(4) {
        let json = body[at + PREFIX.len()..].trim_start();
        if !json.starts_with('{') {
            continue;
        }
        match Value::deserialize(&mut serde_json::Deserializer::from_str(json)) {
            Ok(data) if data["contents"].is_object() => return Ok(data),
            #[cfg(test)]
            Err(e) => eprintln!("YouTube listing JSON: {e}"),
            _ => {}
        }
    }
    Err(NO_LIST.into())
}

fn name(v: &Value) -> Option<&str> {
    text(&v["simpleText"]).or_else(|| text(&v["runs"][0]["text"]))
}

fn lockup(v: &Value) -> Option<(&str, &str, &str)> {
    let meta = &v["metadata"]["lockupMetadataViewModel"];
    let owner =
        &meta["metadata"]["contentMetadataViewModel"]["metadataRows"][0]["metadataParts"][0];
    Some((
        text(&v["contentId"])?,
        text(&meta["title"]["content"])?,
        text(&owner["text"]["content"])?,
    ))
}

fn row(id: &str, title: &str, author: &str, duration: u64) -> Option<Record> {
    let artist = author.strip_suffix(" - Topic").unwrap_or(author).trim();
    let title = title
        .split_once(" - ")
        .filter(|(s, _)| s.trim().to_lowercase() == artist.to_lowercase())
        .map_or(title, |(_, t)| t);
    if artist.is_empty() || !key(id, 11, 11) {
        return None;
    }
    let mut track = Record::new(SERVICE, &format!("{BASE}/watch?v={id}"), title, artist)?;
    track.artwork = Some(format!("https://i.ytimg.com/vi/{id}/hqdefault.jpg"));
    track.duration_ms = Some(duration);
    Some(track)
}

fn lockup_track(v: &Value) -> Option<Record> {
    if v["contentType"] != "LOCKUP_CONTENT_TYPE_VIDEO" {
        return None;
    }
    let (id, title, artist) = lockup(v)?;
    let overlays = v["contentImage"]["thumbnailViewModel"]["overlays"].as_array()?;
    let duration = overlays.iter().find_map(|o| {
        let badge = &o["thumbnailBottomOverlayViewModel"]["badges"][0]["thumbnailBadgeViewModel"];
        clock(text(&badge["text"])?)
    })?;
    row(id, title, artist, duration)
}

fn video(v: &Value) -> Option<Record> {
    let artist = name(&v["ownerText"]).or_else(|| name(&v["shortBylineText"]))?;
    let duration = clock(name(&v["lengthText"])?)?;
    let mut item = row(text(&v["videoId"])?, name(&v["title"])?, artist, duration)?;
    item.plays = name(&v["viewCountText"]).and_then(views);
    Some(item)
}

fn views(label: &str) -> Option<u64> {
    let (count, unit) = label.trim().rsplit_once(' ')?;
    if !matches!(
        unit,
        "views" | "view" | "просмотр" | "просмотров" | "просмотра"
    ) {
        return None;
    }
    let digits = count.replace([',', ' ', '\u{a0}', '\u{202f}'], "");
    digits.parse().ok()
}

fn search_items(data: &Value) -> impl Iterator<Item = &Value> {
    data["contents"]["twoColumnSearchResultsRenderer"]["primaryContents"]["sectionListRenderer"]["contents"]
        .as_array().into_iter().flatten().flat_map(|section|section["itemSectionRenderer"]["contents"].as_array().into_iter().flatten())
}

async fn results(client: &SearchClient, term: &str) -> Result<Value, String> {
    let url = endpoint("https://www.youtube.com/results", &[("search_query", term)]);
    let body = html(client, url, LIMIT).await?;
    listing(&body)
}

pub(super) async fn search(client: &SearchClient, term: &str) -> Result<Vec<Record>, String> {
    let data = results(client, term).await?;
    let mut seen = std::collections::HashSet::new();
    Ok(search_items(&data)
        .filter_map(|item| {
            let v = &item["videoRenderer"];
            let verified = v["ownerBadges"].as_array().is_some_and(|badges| {
                badges.iter().any(|b| {
                    b["metadataBadgeRenderer"]["style"] == "BADGE_STYLE_TYPE_VERIFIED_ARTIST"
                })
            });
            if !verified && !name(&v["ownerText"]).is_some_and(|s| s.ends_with(" - Topic")) {
                return None;
            }
            video(v)
        })
        .filter(|t| seen.insert(t.url.clone()))
        .take(15)
        .collect())
}

fn playlist_rows(data: &Value) -> Vec<Record> {
    let sections = &data["contents"]["twoColumnBrowseResultsRenderer"]["tabs"][0]["tabRenderer"]["content"]
        ["sectionListRenderer"]["contents"];
    let mut tracks = Vec::new();
    for item in sections.as_array().into_iter().flatten().flat_map(|s| {
        s["itemSectionRenderer"]["contents"]
            .as_array()
            .into_iter()
            .flatten()
    }) {
        if let Some(track) = lockup_track(&item["lockupViewModel"]) {
            tracks.push(track);
        }
        if let Some(items) = item["playlistVideoListRenderer"]["contents"].as_array() {
            tracks.extend(
                items
                    .iter()
                    .filter_map(|v| video(&v["playlistVideoRenderer"])),
            );
        }
    }
    tracks.truncate(MAX_ROWS);
    tracks
}

struct Card {
    url: String,
    title: String,
    artist: String,
    album: bool,
    artwork: Option<String>,
}
fn card(body: &str) -> Result<Card, String> {
    let doc = Document::from(body);
    if meta(&doc, "site_name")
        .is_none_or(|s| s.split_whitespace().collect::<String>() != "YouTubeMusic")
    {
        return Err(NO_LIST.into());
    }
    let url = meta(&doc, "url")
        .filter(|s| provider(s) == Some(SERVICE))
        .ok_or(NO_LIST)?;
    let title = meta(&doc, "title").ok_or(NO_LIST)?;
    let album = meta(&doc, "type").as_deref() == Some("music.album");
    let description = meta(&doc, "description").unwrap_or_default();
    let artist = if album {
        description
            .split_once('•')
            .map_or("", |(_, s)| s)
            .trim()
            .to_owned()
    } else {
        description
    };
    let artwork = meta(&doc, "image").filter(|s| {
        Url::parse(s).is_ok_and(|u| {
            clean(&u) && u.query().is_none() && u.host_str() == Some("yt3.googleusercontent.com")
        })
    });
    Ok(Card {
        url,
        title,
        artist,
        album,
        artwork,
    })
}
async fn playlist(client: &SearchClient, url: &Url) -> Result<Edition, String> {
    let card = card(&html(client, url.clone(), 256 * 1024).await?)?;
    let list = card
        .url
        .strip_prefix("https://music.youtube.com/playlist?list=")
        .ok_or(NO_LIST)?;
    let public = endpoint("https://www.youtube.com/playlist", &[("list", list)]);
    let data = listing(&html(client, public, LIMIT).await?)?;
    let mut tracks = playlist_rows(&data);
    if tracks.is_empty() {
        return Err(NO_LIST.into());
    }
    if card.album {
        for t in &mut tracks {
            t.album_title = Some(card.title.clone());
        }
    }
    Ok(Edition {
        provider: SERVICE,
        page: card.url,
        artist: if card.album {
            card.artist
        } else {
            String::new()
        },
        title: card.title,
        date: String::new(),
        artwork: card.artwork,
        tracks,
    })
}

fn watch_metadata(body: &str, url: &Url) -> Option<Record> {
    let doc = Document::from(body);
    if meta(&doc, "url")? != url.as_str() || meta(&doc, "type")? != "video.other" {
        return None;
    }
    let author = doc
        .select("[itemprop=author] [itemprop=name]")
        .attr("content")?;
    let title = meta(&doc, "title")?;
    let duration = editions::duration(&doc.select("meta[itemprop=duration]").attr("content")?)?;
    let id = url.query()?.strip_prefix("v=")?;
    let mut item = row(id, &title, &author, duration)?;
    item.url = url.to_string();
    item.catalog.provider = Provider::Youtube;
    item.plays = doc
        .select("meta[itemprop=interactionCount]")
        .attr("content")
        .and_then(|s| s.parse().ok());
    Some(item)
}

pub(super) async fn watch(client: &SearchClient, url: &Url) -> Result<Record, String> {
    let body = html(client, url.clone(), LIMIT).await?;
    watch_metadata(&body, url).ok_or_else(|| NO_LIST.into())
}

pub(super) async fn page(client: &SearchClient, url: &Url) -> Result<MusicPage, String> {
    if url.path() == "/playlist" {
        let mut page = MusicPage::album(playlist(client, url).await?);
        page.total = None;
        return Ok(page);
    }
    let body = html(client, url.clone(), 256 * 1024).await?;
    let card = card(&body)?;
    if card.url != url.as_str()
        || card.artist.is_empty()
        || card.artist.chars().count() > 200
        || card.artist.contains("https://")
    {
        return Err(NO_LIST.into());
    }
    let artist = card.artist.replace(" и ", ", ");
    let mut item = Record::new(SERVICE, &card.url, &card.title, &artist).ok_or(NO_LIST)?;
    if let Some(id) = url.query().and_then(|q| q.strip_prefix("v=")) {
        item.artwork = Some(format!("https://i.ytimg.com/vi/{id}/hqdefault.jpg"));
    }
    let mut video = url.clone();
    video
        .set_host(Some("www.youtube.com"))
        .map_err(|_| INVALID)?;
    if let Ok(data) = watch(client, &video).await {
        item.duration_ms = data.duration_ms;
        item.plays = data.plays;
    }
    Ok(MusicPage::single(item))
}

pub(super) async fn albums(
    client: &SearchClient,
    term: &str,
) -> Result<Vec<albums::AlbumCard>, String> {
    let data = results(client, term).await?;
    Ok(search_items(&data)
        .filter_map(|item| lockup(&item["lockupViewModel"]))
        .filter(|(id, _, _)| id.starts_with("OLAK5uy_") && key(id, 10, 100))
        .take(12)
        .map(|(id, title, artist)| albums::AlbumCard {
            provider: SERVICE,
            page: format!("{BASE}/playlist?list={id}"),
            title: title.into(),
            artist: artist.trim_end_matches(" - Topic").into(),
            date: String::new(),
            count: None,
            artwork: None,
            single: false,
        })
        .collect())
}

pub(super) async fn edition(
    client: &SearchClient,
    artist: &str,
    title: &str,
) -> Result<Edition, String> {
    let results = albums(client, &format!("{artist} {title}")).await?;
    let mut matches = results.iter().filter(|card| {
        yandex::album_key(&card.title) == yandex::album_key(title)
            && yandex::album_key(&card.artist) == yandex::album_key(artist)
    });
    let found = matches.next().ok_or(NO_LIST)?;
    if matches.any(|other| other.page != found.page) {
        return Err(NO_LIST.into());
    }
    let url = Url::parse(&found.page).map_err(|_| INVALID)?;
    playlist(client, &url).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ignores_script_mentions_and_non_catalogue_objects() {
        let data = listing(
            r#"var ytInitialData = null; var ytInitialData = {}; var ytInitialData = {"contents":{"page":"music"}};"#,
        )
        .unwrap();
        assert_eq!(data["contents"]["page"], "music");
        assert!(listing("var ytInitialData = {}; ").is_err());
    }

    #[test]
    fn topic_tracks_retain_version_and_have_no_media_source() {
        assert_eq!(views("12,345 views"), Some(12345));
        assert_eq!(views("12\u{a0}345 просмотров"), Some(12345));
        assert_eq!(views("1.2M views"), None);
        let song = row("BnPSlU0EimI", "Test - Song (Live)", "Test - Topic", 133000).unwrap();
        assert_eq!(song.artist, "Test");
        assert_eq!(song.title, "Song (Live)");
        assert_eq!(song.duration_ms, Some(133000));
        assert!(song.stream.is_none() && song.download.is_none() && !song.catalog.downloadable);
        assert!(row("not a video", "Song", "Test", 133000).is_none());
        let url = Url::parse("https://www.youtube.com/watch?v=BnPSlU0EimI").unwrap();
        let body = format!(
            r#"<meta property="og:url" content="{url}"><meta property="og:type" content="video.other"><meta property="og:title" content="Song"><meta itemprop="duration" content="PT2M13S"><span itemprop="author"><link itemprop="name" content="Test - Topic"></span>"#
        );
        let item = watch_metadata(&body, &url).unwrap();
        assert_eq!(item.duration_ms, Some(133000));
        assert_eq!(item.artist, "Test");
        assert_eq!(item.catalog.provider, Provider::Youtube);
        assert!(watch_metadata(&body.replace("BnPS", "CnPS"), &url).is_none());
    }
}
