use super::{MAX_PAGE_SIZE, SearchClient, track_link};
use crate::catalog::{artwork, editions::duration};
use dom_query::Document;
use futures_util::stream::{self, StreamExt};
use reqwest::Url;
use serde::{Deserialize, Serialize};
use std::time::Duration;

const UNAVAILABLE: &str = "Не удалось получить информацию о треке SoundCloud.";
const DESCRIPTION_LIMIT: usize = 32_768;

#[derive(Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Lookup {
    Track {
        url: String,
        id: Option<String>,
    },
    Search {
        artist: String,
        title: String,
        duration_ms: u64,
    },
}

#[derive(Debug, Serialize)]
struct Comment {
    author: String,
    body: String,
    date: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Details {
    url: String,
    title: String,
    artist: String,
    artwork: Option<String>,
    duration_ms: Option<u64>,
    published: Option<String>,
    genre: Option<String>,
    description: Option<String>,
    description_preview: bool,
    license: Option<String>,
    plays: Option<u64>,
    likes: Option<u64>,
    downloads: Option<u64>,
    comment_count: Option<u64>,
    comments: Vec<Comment>,
}

fn text(raw: &str, limit: usize) -> Option<String> {
    let value = raw.trim();
    (!value.is_empty()).then(|| value.chars().take(limit).collect())
}

fn track_url(url: &str) -> Option<Url> {
    if url.len() > 1024 || track_link(url)?.0 != url {
        return None;
    }
    Url::parse(url).ok()
}

fn parse(html: &str, url: &str, id: Option<&str>) -> Option<Details> {
    let doc = Document::from(html);
    let meta = |name: &str| {
        doc.select_single(&format!("head meta[property='{name}']"))
            .attr("content")
    };
    let article = doc.select_single("noscript article[itemtype$='/MusicRecording']");
    let link = article.select_single("header h1 a[itemprop=url]");
    if track_link(&link.attr("href")?)?.0 != url
        || meta("og:url").is_some_and(|s| s.as_ref() != url)
        || (id.is_some()
            && meta("al:ios:url").is_some_and(|s| s.strip_prefix("soundcloud://sounds:") != id))
    {
        return None;
    }
    let header = article.select_single("header");
    let count = |name| meta(name)?.parse::<u64>().ok();
    let comments = article
        .select("section.comments > h2")
        .iter()
        .take(50)
        .filter_map(|heading| {
            let body = heading.next_sibling().filter("p");
            let date = body.next_sibling().filter("time");
            Some(Comment {
                author: text(&heading.select_single("a").text(), 160)?,
                body: text(&body.text(), 2000)?,
                date: text(&date.text(), 40),
            })
        })
        .collect();
    let original = article
        .select("meta[itemprop=description]")
        .attr("content")
        .filter(|s| !s.trim().is_empty());
    let description_preview = original
        .as_ref()
        .is_none_or(|s| s.trim().chars().nth(DESCRIPTION_LIMIT).is_some());
    let description = original
        .or_else(|| meta("og:description"))
        .and_then(|s| text(&s, DESCRIPTION_LIMIT));
    Some(Details {
        url: url.into(),
        title: text(&link.text(), 500)?,
        artist: text(&link.next_sibling().filter("a").text(), 200)?,
        artwork: meta("og:image")
            .filter(|s| s.starts_with("https://i1.sndcdn.com/") && artwork(s))
            .map(|s| s.to_string()),
        duration_ms: header
            .select("meta[itemprop=duration]")
            .attr("content")
            .and_then(|s| duration(&s)),
        published: text(&header.select_single("time").text(), 40),
        genre: header
            .select("meta[itemprop=genre]")
            .attr("content")
            .and_then(|s| text(&s, 150)),
        description,
        description_preview,
        license: article
            .select_single("footer")
            .text()
            .rsplit_once("License:")
            .and_then(|(_, s)| text(s, 100)),
        plays: count("soundcloud:play_count"),
        likes: count("soundcloud:like_count"),
        downloads: count("soundcloud:download_count"),
        comment_count: count("soundcloud:comments_count"),
        comments,
    })
}

async fn page(client: &SearchClient, url: &str, id: Option<&str>) -> Result<Details, String> {
    let endpoint = track_url(url).ok_or(UNAVAILABLE)?;
    let html = client.document(endpoint, MAX_PAGE_SIZE).await?;
    parse(&html, url, id).ok_or_else(|| UNAVAILABLE.into())
}

fn normalized(s: &str) -> String {
    s.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

fn matches(info: &Details, artist: &str, title: &str, ms: u64) -> bool {
    normalized(&info.artist) == artist
        && normalized(&info.title) == title
        && info.duration_ms.is_some_and(|n| n.abs_diff(ms) <= 1500)
}

async fn lookup(client: &SearchClient, request: Lookup) -> Result<Option<Details>, String> {
    let (artist, title, ms) = match request {
        Lookup::Track { url, id } => return page(client, &url, id.as_deref()).await.map(Some),
        Lookup::Search {
            artist,
            title,
            duration_ms,
        } => (normalized(&artist), normalized(&title), duration_ms),
    };
    if artist.is_empty() || title.is_empty() || !(1..=86_400_000).contains(&ms) {
        return Ok(None);
    }
    let hits = client.tracks(&format!("{artist} {title}")).await?;
    let candidates: Vec<_> = hits
        .into_iter()
        .filter(|hit| normalized(&hit.title) == title)
        .collect();
    if candidates.len() > 3 {
        return Ok(None);
    }
    let mut pages = stream::iter(candidates)
        .map(|hit| async move { page(client, &hit.url, None).await })
        .buffer_unordered(2);
    let mut found = None;
    while let Some(result) = pages.next().await {
        let info = result?;
        if matches(&info, &artist, &title, ms) {
            if found.is_some() {
                return Ok(None);
            }
            found = Some(info);
        }
    }
    Ok(found)
}

pub(crate) async fn recording_handle(
    client: &SearchClient,
    artist: &str,
    title: &str,
    duration_ms: u64,
) -> Option<String> {
    let request = Lookup::Search {
        artist: artist.into(),
        title: title.into(),
        duration_ms,
    };
    let info = lookup(client, request).await.ok()??;
    let (_, handle) = track_link(&info.url)?;
    ((2..=80).contains(&handle.len())
        && !handle.starts_with("user-")
        && handle.bytes().any(|c| c.is_ascii_alphabetic())
        && handle
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_')))
    .then_some(handle)
}

#[tauri::command]
pub async fn soundcloud_details(
    client: tauri::State<'_, SearchClient>,
    request: Lookup,
) -> Result<Option<Details>, String> {
    tokio::time::timeout(Duration::from_secs(15), lookup(&client, request))
        .await
        .map_err(|_| UNAVAILABLE.to_owned())?
}

#[cfg(test)]
mod tests {
    use super::*;

    const URL: &str = "https://soundcloud.com/demo/song";
    const PAGE: &str = r#"<head>
        <meta property="og:url" content="https://soundcloud.com/demo/song">
        <meta property="al:ios:url" content="soundcloud://sounds:123">
        <meta property="og:image" content="https://other.test/cover.jpg">
        <meta property="soundcloud:comments_count" content="57">
        <meta property="soundcloud:like_count" content="0"></head>
        <body><noscript><article itemtype="http://schema.org/MusicRecording"><header>
        <h1><a itemprop="url" href="/demo/song">Зима &amp; снег</a> by <a href="/demo">Demo</a></h1>
        <time pubdate>2025-06-18T07:03:15Z</time><meta itemprop="duration" content="PT00H01M44S">
        <meta itemprop="genre" content="Rap"></header><meta itemprop="description" content="A &amp; B">
        <section class="comments"><h2>Comment by <a>Missing</a></h2>
        <h2>Comment by <a>Лена</a></h2><p>Класс &amp; <b>🔥</b></p><time pubdate>2026-03-02T21:01:21Z</time>
        <h2>Comment by <a>Sam</a></h2><p>Hi</p></section>
        <footer>License: all-rights-reserved</footer></article></noscript><script>ignored</script>"#;

    #[test]
    fn public_preview_keeps_comment_groups_and_total_separate() {
        let d = parse(PAGE, URL, Some("123")).unwrap();
        assert_eq!(d.title, "Зима & снег");
        assert_eq!(d.artist, "Demo");
        assert_eq!(d.duration_ms, Some(104000));
        assert_eq!(d.description.as_deref(), Some("A & B"));
        assert_eq!(d.genre.as_deref(), Some("Rap"));
        assert_eq!(d.likes, Some(0));
        assert_eq!(d.plays, None);
        assert_eq!(d.comment_count, Some(57));
        assert_eq!(d.comments.len(), 2);
        assert_eq!(d.comments[0].author, "Лена");
        assert_eq!(d.comments[0].body, "Класс & 🔥");
        assert_eq!(d.comments[1].date, None);
        assert!(d.artwork.is_none());
        assert!(!serde_json::to_string(&d).unwrap().contains("ignored"));
        assert!(matches(&d, "demo", "зима & снег", 104725));
        assert!(!matches(&d, "someone", "зима & снег", 104725));
        assert!(!matches(&d, "demo", "зима & снег (live)", 104725));
        assert!(!matches(&d, "demo", "зима & снег", 150000));
    }

    #[test]
    fn lyrics_description_preserves_verses_and_marks_previews() {
        let full = format!("{}\n\nВторой куплет &amp; финал", "ё".repeat(6100));
        let d = parse(&PAGE.replace("A &amp; B", &full), URL, None).unwrap();
        assert!(!d.description_preview);
        assert!(
            d.description
                .unwrap()
                .ends_with("\n\nВторой куплет & финал")
        );
        let long = PAGE.replace("A &amp; B", &"я".repeat(DESCRIPTION_LIMIT + 1));
        let d = parse(&long, URL, None).unwrap();
        assert!(d.description_preview);
        assert_eq!(d.description.unwrap().chars().count(), DESCRIPTION_LIMIT);
        let og = PAGE
            .replace(
                "</head>",
                r#"<meta property="og:description" content="Short"></head>"#,
            )
            .replace("A &amp; B", "");
        let d = parse(&og, URL, None).unwrap();
        assert!(d.description_preview);
        assert_eq!(d.description.as_deref(), Some("Short"));
    }

    #[test]
    fn only_the_requested_public_track_can_supply_comments() {
        assert!(track_url(URL).is_some());
        for invalid in [
            "/demo/song",
            "https://other.test/demo/song",
            "https://soundcloud.com/demo/song?query=1",
            "https://soundcloud.com/demo/song/private",
            "https://soundcloud.com/demo/sets",
        ] {
            assert!(track_url(invalid).is_none());
        }
        assert!(parse(PAGE, URL, Some("456")).is_none());
        assert!(parse(PAGE, "https://soundcloud.com/demo/other", None).is_none());
        assert!(parse("<html>Unavailable</html>", URL, None).is_none());
        let empty = PAGE.replace("class=\"comments\"", "class=\"other\"");
        assert!(parse(&empty, URL, None).unwrap().comments.is_empty());
    }

    #[test]
    #[ignore = "live public SoundCloud page; requires internet access"]
    fn public_track_comments() {
        let client = SearchClient::default();
        let data = tauri::async_runtime::block_on(page(
            &client,
            "https://soundcloud.com/k4pust4g4ng/jogurt-angeshk-kuriniiiv",
            Some("2115343464"),
        ))
        .unwrap();
        println!("{}: {} comments", data.title, data.comments.len());
        assert!(!data.comments.is_empty());
    }
}
