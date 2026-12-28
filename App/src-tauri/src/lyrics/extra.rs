use super::{
    Client, Format, INVALID, LIMIT, Lookup, Query, SearchClient, Sheet, Source, Url, normal,
    primary, read, title_key,
};
use serde_json::Value;
use std::time::Duration;

pub(crate) fn genius_page(url: &str) -> bool {
    url.strip_prefix("https://genius.com/")
        .and_then(|s| s.strip_suffix("-lyrics"))
        .is_some_and(|slug| {
            !slug.is_empty()
                && slug.len() <= 320
                && slug.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
}

fn same_label(wanted: &str, candidate: &str) -> bool {
    let wanted = title_key(wanted);
    let candidate = title_key(candidate);
    if wanted == candidate {
        return true;
    }
    let Some((base, alias)) = candidate
        .strip_suffix(')')
        .and_then(|s| s.rsplit_once(" ("))
    else {
        return false;
    };
    base == wanted
        && base.contains(|c| ('а'..='я').contains(&c) || c == 'ё')
        && alias.contains(|c: char| c.is_ascii_alphabetic())
        && alias
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || " .!?'-".contains(c))
        && !alias
            .split(|c: char| !c.is_alphanumeric())
            .any(super::version_marker)
}

fn contains_title(wanted: &str, candidate: &str) -> bool {
    let wanted = title_key(wanted);
    let candidate = title_key(candidate);
    if [&wanted, &candidate].iter().any(|s| {
        s.split(|c: char| !c.is_alphanumeric())
            .any(super::version_marker)
    }) {
        return false;
    }
    let contains = |outer: &str, inner: &str| {
        let needle: Vec<&str> = inner.split(' ').collect();
        needle.len() >= 2
            && outer
                .split(' ')
                .collect::<Vec<_>>()
                .windows(needle.len())
                .any(|w| w == needle)
    };
    contains(&candidate, &wanted) || contains(&wanted, &candidate)
}

fn match_rank(q: &Query, artist: &str, title: &str) -> Option<u8> {
    let artist = normal(artist);
    let wanted = normal(&q.artist);
    let direct = artist == wanted || same_label(primary(&wanted), primary(&artist));
    if same_label(&q.title, title) {
        if direct {
            return Some(3);
        }
        if q.aliases
            .iter()
            .any(|a| same_label(primary(a), primary(&artist)))
        {
            return Some(2);
        }
    }
    (direct && contains_title(&q.title, title)).then_some(1)
}

fn page_link(q: &Query, body: &str) -> Option<String> {
    let data: Value = serde_json::from_str(body).ok()?;
    if data["error"] != false {
        return None;
    }
    let hits = data["all"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default();
    let mut best = None;
    for hit in [data.get("top").unwrap_or(&data)]
        .into_iter()
        .chain(hits.iter().take(20))
    {
        let meta = &hit["meta"];
        if hit["lyricsState"] == "complete"
            && let Some(link) = hit["url"].as_str().filter(|url| genius_page(url))
            && let Some(artist) = meta["primaryArtist"]["name"].as_str()
            && let Some(title) = meta["title"].as_str()
            && let Some(rank) = match_rank(q, artist, title)
            && best.is_none_or(|(score, _)| rank > score)
        {
            best = Some((rank, link));
        }
    }
    best.map(|(_, link)| link.to_owned())
}

fn sheet_from_parts(
    q: &Query,
    url: &str,
    og_url: Option<String>,
    header: Option<String>,
    text: String,
) -> Option<Sheet> {
    let header = header?;
    let (artist, title) = header.split_once(" – ")?;
    if og_url.as_deref()? != url || match_rank(q, artist, title).is_none() {
        return None;
    }
    if !text
        .lines()
        .any(|s| !s.trim().starts_with('[') && s.contains(char::is_alphabetic))
    {
        return None;
    }
    let mut sheet = Sheet::new(Source::Genius, Format::Plain, text);
    sheet.origin = Some(url.to_owned());
    sheet.valid().then_some(sheet)
}

fn parse_page(q: &Query, url: &str, html: &str) -> Option<Sheet> {
    let doc = dom_query::Document::from(html);
    let meta = |key: &str| {
        doc.select_single(&format!("head meta[property='{key}']"))
            .attr("content")
            .map(|s| s.to_string())
    };
    let header = meta("og:title");
    let og_url = meta("og:url");
    let parts = doc.select("[data-lyrics-container='true']");
    parts.select("[data-exclude-from-selection], [hidden], script, style, button, aside, noscript, iframe, svg").remove();
    let text = parts
        .iter()
        .map(|part| part.formatted_text().trim().to_string())
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("\n\n");
    sheet_from_parts(q, url, og_url, header, text)
}

fn latin_title(title: &str) -> Option<String> {
    const LETTERS: [&str; 32] = [
        "a", "b", "v", "g", "d", "e", "zh", "z", "i", "y", "k", "l", "m", "n", "o", "p", "r", "s",
        "t", "u", "f", "h", "ts", "ch", "sh", "sch", "", "y", "", "e", "yu", "ya",
    ];
    let mut result = String::new();
    for c in title.chars() {
        match c {
            'а'..='я' => result.push_str(LETTERS[c as usize - 'а' as usize]),
            'ё' => result.push_str("yo"),
            _ => result.push(c),
        }
    }
    (result != title && super::label(&result)).then_some(result)
}

async fn find_page(
    client: &Client,
    q: &Query,
    artist: &str,
    title: &str,
) -> Result<Option<String>, &'static str> {
    let endpoint = Url::parse_with_params(
        "https://api.sv443.net/geniurl/search",
        &[("artist", primary(artist)), ("song", title)],
    )
    .map_err(|_| INVALID)?;
    let Some(body) = read(client, endpoint, 64 * 1024).await? else {
        return Ok(None);
    };
    Ok(page_link(q, &body))
}

fn recording_artist(q: &Query, row: &Value) -> Option<String> {
    let code = crate::catalog::editions::isrc(&row["isrc"])?;
    let artist = row["artist"]["name"].as_str()?.trim();
    let ms = row["duration"].as_u64()?.checked_mul(1000)?;
    (code == *q.isrc.as_ref()?
        && ms > 0
        && q.duration_ms
            .is_none_or(|duration| duration.abs_diff(ms) <= 2000)
        && same_label(&q.title, row["title"].as_str()?)
        && super::label(artist))
    .then(|| artist.to_owned())
}

async fn catalog_artist(services: &SearchClient, q: &Query) -> Option<String> {
    if let Some(code) = &q.isrc {
        let url = Url::parse(&format!("https://api.deezer.com/track/isrc:{code}")).ok()?;
        let body = read(services.http().ok()?, url, 64 * 1024).await.ok()??;
        return recording_artist(q, &serde_json::from_str(&body).ok()?);
    }
    if !q.catalog || !q.aliases.is_empty() {
        return None;
    }
    crate::soundcloud::details::recording_handle(
        services,
        primary(&q.artist),
        &title_key(&q.title),
        q.duration_ms?,
    )
    .await
}

async fn locate(services: &SearchClient, q: &mut Query) -> Result<Option<String>, &'static str> {
    let client = services.http().map_err(|_| super::NETWORK)?;
    let title = title_key(&q.title);
    if let Some(link) = find_page(client, q, &q.artist, &title).await? {
        return Ok(Some(link));
    }
    if let Ok(Some(name)) =
        tokio::time::timeout(Duration::from_secs(3), catalog_artist(services, q)).await
        && !std::iter::once(&q.artist)
            .chain(&q.aliases)
            .any(|a| normal(a) == normal(&name))
    {
        q.aliases.insert(0, name);
    }
    let latin = latin_title(&title);
    let mut retries = q
        .aliases
        .iter()
        .take(2)
        .map(|a| (a, &title))
        .collect::<Vec<_>>();
    if let Some(ref alias) = latin {
        retries.push((&q.artist, alias));
        if let Some(name) = q.aliases.first() {
            retries.push((name, alias));
        }
    }
    for (artist, song) in retries.into_iter().take(3) {
        if let Some(link) = find_page(client, q, artist, song).await? {
            return Ok(Some(link));
        }
    }
    Ok(None)
}

pub(super) async fn genius(
    services: &SearchClient,
    q: &Query,
    app: Option<&tauri::AppHandle>,
) -> Result<Option<Lookup>, &'static str> {
    let mut query = q.clone();
    let Some(genius) = tokio::time::timeout(Duration::from_secs(7), locate(services, &mut query))
        .await
        .map_err(|_| super::NETWORK)??
    else {
        return Ok(None);
    };
    let q = &query;
    let client = services.http().map_err(|_| super::NETWORK)?;
    let url = Url::parse(&genius).map_err(|_| INVALID)?;
    if let Ok(Ok(Some(html))) =
        tokio::time::timeout(Duration::from_secs(2), read(client, url, 3 * LIMIT)).await
        && let Some(sheet) = parse_page(q, &genius, &html)
    {
        return Ok(Some(Lookup::Text(sheet)));
    }
    if let Some(app) = app
        && let Ok(dom) = super::genius_window::fetch(app, &genius).await
        && let Some(sheet) = sheet_from_parts(q, &genius, Some(dom.url), Some(dom.title), dom.text)
    {
        return Ok(Some(Lookup::Text(sheet)));
    }
    Ok(Some(Lookup::Link { genius }))
}

fn parse_lyrica(q: &Query, body: &str) -> Option<Sheet> {
    let result: Value = serde_json::from_str(body).ok()?;
    let data = &result["data"];
    if result["status"] != "success" || data["source"] != "lrclib" || data["hasTimestamps"] != true
    {
        return None;
    }
    let duration = (data["duration"].as_f64()? * 1000.).round() as u64;
    q.score(
        data["artist"].as_str()?,
        data["title"].as_str()?,
        data["album"].as_str(),
        duration,
    )?;
    let text = data["lyrics"].as_str()?.trim();
    if !text
        .lines()
        .any(|line| line.trim_start().starts_with('[') && line.contains(':') && line.contains(']'))
    {
        return None;
    }
    let sheet = Sheet::new(Source::Lyrica, Format::Lrc, text.to_owned());
    sheet.valid().then_some(sheet)
}

pub(super) async fn lyrica(client: &Client, q: &Query) -> Result<Option<Sheet>, &'static str> {
    if q.duration_ms.is_none() {
        return Ok(None);
    }
    let url = Url::parse_with_params(
        "https://test-0k.onrender.com/lyrics/",
        &[
            ("artist", primary(&q.artist)),
            ("song", &title_key(&q.title)),
            ("sequence", "2"),
            ("pass", "true"),
            ("timestamps", "true"),
        ],
    )
    .map_err(|_| INVALID)?;
    Ok(read(client, url, 2 * LIMIT)
        .await?
        .and_then(|body| parse_lyrica(q, &body)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    const LINK: &str = "https://genius.com/Destroythesystem-rapid-lyrics";

    fn rapid() -> Query {
        Query {
            artist: "destroythesystem".into(),
            title: "рапид prod sverdyyy".into(),
            duration_ms: Some(77107),
            ..Query::default()
        }
    }

    #[test]
    fn cascade_uses_recording_alias_and_checks_both_index_and_page() {
        const URL: &str = "https://genius.com/Lafkrat-cascade-lyrics";
        let mut q = Query {
            artist: "лаф".into(),
            title: "cascade".into(),
            duration_ms: Some(91919),
            ..Query::default()
        };
        let hit = |artist: &str, title: &str, url: &str| json!({"lyricsState":"complete","url":url,"meta":{"title":title,"primaryArtist":{"name":artist}}});
        let other = hit(
            "Other",
            "cascade",
            "https://genius.com/Other-cascade-lyrics",
        );
        let remix = hit(
            "lafkrat",
            "cascade (Remix)",
            "https://genius.com/Lafkrat-cascade-remix-lyrics",
        );
        let correct = hit("lafkrat", "cascade", URL);
        let data = json!({"error":false, "top":other, "all":[other,remix,correct]}).to_string();
        assert!(page_link(&q, &data).is_none());
        q.aliases.push("lafkrat".into());
        assert_eq!(page_link(&q, &data).as_deref(), Some(URL));
        assert!(page_link(&q, &data.replace("complete", "incomplete")).is_none());
        assert!(match_rank(&q, "other", "cascade").is_none());
        assert!(match_rank(&q, "lafkrat", "cascade (live)").is_none());
        let page = |title: &str| {
            sheet_from_parts(
                &q,
                URL,
                Some(URL.into()),
                Some(title.into()),
                "[Куплет]\nПервая строка".into(),
            )
        };
        assert_eq!(
            page("lafkrat – cascade").unwrap().origin.as_deref(),
            Some(URL)
        );
        assert!(page("Other – cascade").is_none());
        assert!(page("lafkrat – cascade (slowed)").is_none());
    }

    #[test]
    fn catalog_credit_requires_same_isrc_version_and_duration() {
        let mut q = Query {
            artist: "Север".into(),
            title: "Дорога".into(),
            isrc: Some("USABC2100001".into()),
            duration_ms: Some(143200),
            ..Query::default()
        };
        let mut row = json!({"isrc":"US-ABC-21-00001","artist":{"name":"North"},"title":"Дорога","duration":144});
        assert!(q.valid());
        assert_eq!(recording_artist(&q, &row).as_deref(), Some("North"));
        row["duration"] = json!(153);
        assert!(recording_artist(&q, &row).is_none());
        row["duration"] = json!(143);
        row["title"] = json!("Дорога (live)");
        assert!(recording_artist(&q, &row).is_none());
        row["title"] = json!("Дорога");
        row["isrc"] = json!("USABC2100002");
        assert!(recording_artist(&q, &row).is_none());
        q.aliases.push("https://example.org".into());
        assert!(!q.valid());
        q.aliases.clear();
        q.isrc = Some("../track".into());
        assert!(!q.valid());
    }

    #[test]
    fn genius_validates_song_page_before_extracting_verses() {
        let q = rapid();
        assert_eq!(latin_title(&title_key(&q.title)).as_deref(), Some("rapid"));
        assert!(latin_title("rapid").is_none());
        let data = json!({"error":false,"lyricsState":"complete","url":LINK,"meta":{"title":"рапид (rapid)","primaryArtist":{"name":"destroythesystem"}}});
        assert_eq!(page_link(&q, &data.to_string()).as_deref(), Some(LINK));
        for s in [
            "https://genius.com/../test-lyrics",
            "https://genius.com/a?b=-lyrics",
            "https://genius.com.evil.invalid/song-lyrics",
            "https://genius.com/%2Fabc-lyrics",
            "file:///x-lyrics",
        ] {
            assert!(!genius_page(s));
        }
        let html = format!(
            r#"<head><meta property="og:title" content="destroythesystem – рапид (rapid)"><meta property="og:url" content="{LINK}"></head>
            <div data-lyrics-container="true"><div data-exclude-from-selection="true">Contributors</div>Начало <a>строки</a><br>Две &amp; три<script>ignore</script></div>
            <div data-lyrics-container="true">[Припев]<br>Финал</div><aside>Other songs</aside>"#
        );
        let sheet = parse_page(&q, LINK, &html).unwrap();
        assert_eq!(sheet.text, "Начало строки\nДве & три\n\n[Припев]\nФинал");
        assert!(parse_page(&q, LINK, &html.replace("(rapid)", "(remix)")).is_none());
        assert!(parse_page(&q, LINK, &html.replace("destroythesystem", "other")).is_none());
        assert!(parse_page(&q, LINK, "<h1>Access denied</h1>").is_none());
    }

    #[test]
    fn genius_tolerates_uploader_decorations_in_titles() {
        let decorated = Query {
            artist: "breakfall".into(),
            title: "What pain is (×﹏×) Ft @angelgrind Prod Fumiko".into(),
            ..Query::default()
        };
        assert!(match_rank(&decorated, "breakfall & angelgrind", "u know what pain is").is_some());
        assert!(match_rank(&decorated, "breakfall", "What pain is").is_some());
        assert!(match_rank(&decorated, "breakfall", "what pain remains").is_none());
        assert!(match_rank(&decorated, "breakfall", "is").is_none());
        assert!(match_rank(&decorated, "other", "u know what pain is").is_none());
        assert!(match_rank(&decorated, "breakfall", "what pain is (live)").is_none());
        assert_eq!(title_key("Song name (×﹏×)"), "song name");
        assert_eq!(title_key("Song (2020)"), "song (2020)");
    }

    #[test]
    fn alternate_retains_recording_and_duration_checks() {
        let data=json!({"status":"success","data":{"source":"lrclib","artist":"destroythesystem","title":"рапид","duration":77,"hasTimestamps":true,"lyrics":"[00:00.15]Строка"}}).to_string();
        assert_eq!(parse_lyrica(&rapid(), &data).unwrap().format, Format::Lrc);
        assert!(parse_lyrica(&rapid(), &data.replace("77", "102")).is_none());
        assert!(parse_lyrica(&rapid(), &data.replace("рапид", "рапид (live)")).is_none());
        assert!(parse_lyrica(&rapid(), &data.replace("destroythesystem", "other")).is_none());
    }

    #[test]
    #[ignore = "real public SoundCloud recording and Genius multi-result search"]
    fn live_cascade_from_catalog() {
        tauri::async_runtime::block_on(async {
            let services = SearchClient::default();
            let mut q = Query {
                artist: "лаф".into(),
                title: "cascade".into(),
                duration_ms: Some(91919),
                catalog: true,
                ..Query::default()
            };
            let url = locate(&services, &mut q).await.unwrap();
            assert_eq!(q.aliases, ["lafkrat"]);
            assert_eq!(
                url.as_deref(),
                Some("https://genius.com/Lafkrat-cascade-lyrics")
            );
        });
    }

    #[test]
    #[ignore = "public song metadata, timed lyrics and verified Genius song link"]
    fn live_lyrics_extra() {
        tauri::async_runtime::block_on(async {
            let client = crate::soundcloud::SearchClient::default();
            let http = client.http().unwrap();
            let q = Query {
                artist: "bleood".into(),
                title: "cryn innis coupe".into(),
                duration_ms: Some(153000),
                ..Query::default()
            };
            let song = lyrica(http, &q).await.unwrap().unwrap();
            println!(
                "{}: {} timed lines from LRCLIB via Lyrica",
                q.title,
                song.text.lines().count()
            );
            assert!(song.text.lines().count() > 20);
            match genius(&client, &rapid(), None).await.unwrap().unwrap() {
                Lookup::Link { genius } => {
                    assert_eq!(genius, LINK);
                    println!("рапид: Genius link verified, page unavailable to desktop client");
                }
                Lookup::Text(sheet) => {
                    assert_eq!(sheet.origin.as_deref(), Some(LINK));
                    println!("рапид: {} lines from Genius", sheet.text.lines().count());
                }
            }
        });
    }
}
