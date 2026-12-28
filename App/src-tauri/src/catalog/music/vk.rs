use super::*;

const SERVICE: Provider = Provider::Vk;
const UNAVAILABLE: &str = "VK Музыка не раскрыла название и исполнителя. Вставьте ссылку на публичный плейлист или найдите трек по названию.";

fn playlist(body: &str) -> Result<MusicPage, String> {
    let doc = Document::from(body);
    let mut tracks = Vec::new();
    for item in doc.select(".audio_row[data-full-id]").iter().take(MAX_ROWS) {
        let Some(id) = item.attr("data-full-id").filter(|id| vk_id(id)) else {
            continue;
        };
        let title = item.select(".audio_row__title_inner").text();
        let subtitle = item.select(".audio_row__title_inner_subtitle").text();
        let artist = item.select(".audio_row__performers").text();
        let artist = artist
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .replace(" ,", ",");
        let duration = clock(&item.select(".audio_row__duration").text());
        if artist.is_empty() || title.trim().is_empty() {
            continue;
        }
        let mut name = title.trim().to_owned();
        if !subtitle.trim().is_empty() {
            name.push_str(&format!(" ({})", subtitle.trim()));
        }
        if let Some(mut row) =
            Record::new(SERVICE, &format!("https://vk.ru/audio{id}"), &name, &artist)
        {
            row.duration_ms = duration;
            tracks.push(row);
        }
    }
    if tracks.is_empty() {
        return Err(
            "VK Музыка не показала записи. Проверьте, что плейлист публичный и доступен без входа."
                .into(),
        );
    }
    let title = doc
        .select(".audio_pl_snippet_info_maintitle")
        .text()
        .trim()
        .chars()
        .take(250)
        .collect::<String>();
    let total = doc
        .select(".audio_pl_snippet__stats")
        .text()
        .split_whitespace()
        .next()
        .and_then(|s| s.parse().ok());
    Ok(MusicPage {
        provider: SERVICE,
        title: if title.is_empty() {
            "Плейлист VK Музыки".into()
        } else {
            title
        },
        artist: None,
        artwork: None,
        date: None,
        total,
        collection: true,
        widget_page: None,
        tracks,
    })
}

fn single(body: &str, page: &str) -> Result<MusicPage, String> {
    if let Ok(list) = playlist(body)
        && let Some(track) = list.tracks.into_iter().find(|r| r.url == page)
    {
        return Ok(MusicPage::single(track));
    }
    let doc = Document::from(body);
    if let Some(link) = meta(&doc, "url")
        && link.replace("https://vk.com/", "https://vk.ru/") != page
    {
        return Err(UNAVAILABLE.into());
    }
    let title = meta(&doc, "title").ok_or(UNAVAILABLE)?;
    let (artist, name) = title
        .split_once(" — ")
        .or_else(|| title.split_once(" - "))
        .ok_or(UNAVAILABLE)?;
    if !meta(&doc, "type").is_some_and(|s| s == "music.song" || s == "music")
        || artist.trim().is_empty()
    {
        return Err(UNAVAILABLE.into());
    }
    let mut row = Record::new(SERVICE, page, name, artist).ok_or(UNAVAILABLE)?;
    row.duration_ms = doc
        .select("meta[property='music:duration']")
        .attr("content")
        .and_then(|s| s.parse::<u64>().ok())
        .filter(|d| (1..=86400).contains(d))
        .map(|s| s * 1000);
    Ok(MusicPage::single(row))
}

pub(super) async fn page(client: &SearchClient, url: &Url) -> Result<MusicPage, String> {
    if let Some(id) = url.path().strip_prefix("/music/playlist/") {
        let (owner, list) = id.split_once('_').ok_or(INVALID)?;
        let widget = endpoint(
            "https://vk.ru/widget_playlist.php",
            &[("oid", owner), ("pid", list)],
        );
        let mut page = playlist(&html(client, widget, 2 * 1024 * 1024).await?)?;
        for track in &mut page.tracks {
            track.catalog.playlist = Some(url.to_string());
        }
        return Ok(page);
    }
    let body = html(client, url.clone(), 2 * 1024 * 1024)
        .await
        .map_err(|e| if e == NO_LIST { UNAVAILABLE.into() } else { e })?;
    single(&body, url.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn public_widget_reports_partial_list_and_excludes_private_data() {
        let page=playlist(r#"<span class="audio_pl_snippet_info_maintitle">В пути</span><span class="audio_pl_snippet__stats">100 аудиозаписей</span>
            <div class="audio_row" data-full-id="-4_23" data-audio="private"><div class="audio_row__performers"><a>Один</a>, <a>Два</a></div>
            <a class="audio_row__title_inner">Трек</a><span class="audio_row__title_inner_subtitle">Live</span><div class="audio_row__duration">2:01</div></div>"#).unwrap();
        assert_eq!(page.total, Some(100));
        assert_eq!(page.tracks.len(), 1);
        let row = &page.tracks[0];
        assert_eq!(row.artist, "Один, Два");
        assert_eq!(row.title, "Трек (Live)");
        assert_eq!(row.duration_ms, Some(121000));
        assert!(!serde_json::to_string(&page).unwrap().contains("private"));
        assert!(single("<title>ВКонтакте</title>", "https://vk.ru/audio-4_23").is_err());
    }

    #[test]
    fn single_requires_the_requested_credit_even_if_duration_is_missing() {
        let body = r#"<div class="audio_row" data-full-id="-4_23"><div class="audio_row__performers">Band</div><a class="audio_row__title_inner">Song</a></div>"#;
        let page = single(body, "https://vk.ru/audio-4_23").unwrap();
        assert_eq!(page.tracks[0].duration_ms, None);
        assert_eq!(page.title, "Song");
        assert!(single(body, "https://vk.ru/audio-4_24").is_err());
    }
}
