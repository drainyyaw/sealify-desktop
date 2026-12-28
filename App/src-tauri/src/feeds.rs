use crate::soundcloud::{SearchClient, track_link};
use quick_xml::{
    Reader, XmlVersion,
    escape::unescape,
    events::{BytesStart, Event},
};
use reqwest::Url;
use serde::Serialize;
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tokio::sync::OnceCell;

const INVALID: &str = "SoundCloud не вернул публичную RSS-ленту этого автора.";
const EXPIRED: &str =
    "В RSS автора нет MP3 этого трека. Можно сохранить его в «Любимых» или добавить свой файл.";

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub url: String,
    title: String,
    artist: String,
    artwork: Option<String>,
    duration_ms: Option<u64>,
    #[serde(skip)]
    pub enclosure: String,
}

pub(crate) fn valid_handle(handle: &str) -> bool {
    !handle.is_empty()
        && handle.len() <= 128
        && handle
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
}

fn profile_id(data: &serde_json::Value, handle: &str) -> Option<u64> {
    if data["author_url"].as_str()?.trim_end_matches('/')
        != format!("https://soundcloud.com/{handle}")
    {
        return None;
    }
    let html = data["html"].as_str()?;
    let src = html
        .split_once("src=\"")?
        .1
        .split_once('"')?
        .0
        .replace("&amp;", "&");
    let endpoint = Url::parse(&src).ok()?;
    if endpoint.origin().ascii_serialization() != "https://w.soundcloud.com"
        || endpoint.path() != "/player/"
    {
        return None;
    }
    let (_, user) = endpoint.query_pairs().find(|(key, _)| key == "url")?;
    user.strip_prefix("https://api.soundcloud.com/users/")?
        .parse()
        .ok()
}

fn duration(text: &str) -> Option<u64> {
    let seconds = text.split(':').try_fold(0u64, |s, part| {
        s.checked_mul(60)?.checked_add(part.parse().ok()?)
    })?;
    (1..=86400).contains(&seconds).then_some(seconds * 1000)
}

fn attr(node: &BytesStart<'_>, key: &str) -> Option<String> {
    Some(
        node.try_get_attribute(key)
            .ok()??
            .normalized_value(XmlVersion::Explicit1_0)
            .ok()?
            .into_owned(),
    )
}

fn enclosure(url: &str) -> bool {
    url.strip_prefix("https://feeds.soundcloud.com/stream/")
        .is_some_and(|name| {
            name.ends_with(".mp3")
                && name.len() < 1024
                && !name.contains(['/', '\\', '?', '#', ' '])
        })
}

fn entries(xml: &str, handle: &str) -> Result<Vec<Entry>, String> {
    let mut reader = Reader::from_str(xml);
    let mut output = Vec::new();
    let mut item = None;
    let mut channel = false;
    loop {
        match reader.read_event().map_err(|_| INVALID)? {
            Event::Start(tag) if tag.name().0 == "channel" => channel = true,
            Event::Start(tag) if channel && tag.name().0 == "item" => item = Some(Entry::default()),
            Event::Start(tag) | Event::Empty(tag) if item.is_some() => {
                let row = item.as_mut().unwrap();
                match tag.name().0 {
                    "title" | "itunes:author" | "link" | "itunes:duration" => {
                        let raw = reader.read_text(tag.name()).map_err(|_| INVALID)?;
                        let text = raw.trim();
                        let value = if let Some(cdata) = text
                            .strip_prefix("<![CDATA[")
                            .and_then(|s| s.strip_suffix("]]>"))
                        {
                            cdata.to_string()
                        } else {
                            unescape(text).map_err(|_| INVALID)?.into_owned()
                        };
                        match tag.name().0 {
                            "title" => row.title = value,
                            "link" => row.url = value,
                            "itunes:author" => row.artist = value,
                            _ => row.duration_ms = duration(&value),
                        }
                    }
                    "enclosure" if attr(&tag, "type").as_deref() == Some("audio/mpeg") => {
                        row.enclosure = attr(&tag, "url").unwrap_or_default();
                    }
                    "itunes:image" => {
                        row.artwork = attr(&tag, "href")
                            .filter(|s| s.starts_with("https://i1.sndcdn.com/"))
                            .map(|s| s.replace("-t3000x3000.", "-large."));
                    }
                    _ => {}
                }
            }
            Event::End(tag) if tag.name().0 == "item" => {
                if let Some(mut row) = item.take()
                    && enclosure(&row.enclosure)
                    && !row.title.is_empty()
                    && let Some((url, owner)) = track_link(&row.url)
                    && owner == handle
                {
                    row.url = url;
                    if row.artist.is_empty() {
                        row.artist = format!("@{handle}");
                    }
                    output.push(row);
                    if output.len() == 500 {
                        break;
                    }
                }
            }
            Event::Eof if channel && item.is_none() => break,
            Event::Eof | Event::DocType(_) => return Err(INVALID.into()),
            _ => {}
        }
    }
    Ok(output)
}

#[derive(Default)]
pub struct Feeds(Mutex<HashMap<String, Arc<Profile>>>);

struct Profile {
    created: Instant,
    identity: OnceCell<ArtistFeed>,
    entries: OnceCell<Vec<Entry>>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtistFeed {
    user_id: String,
    handle: String,
    name: String,
    avatar: Option<String>,
    tracks: Vec<Entry>,
}

impl Feeds {
    async fn profile(&self, client: &SearchClient, handle: &str) -> Result<Arc<Profile>, String> {
        if !valid_handle(handle) {
            return Err(INVALID.into());
        }
        let profile = {
            let mut cache = self.0.lock().map_err(|_| INVALID)?;
            cache.retain(|_, row| row.created.elapsed() < Duration::from_secs(300));
            if cache.len() >= 32
                && !cache.contains_key(handle)
                && let Some(old) = cache
                    .iter()
                    .min_by_key(|(_, p)| p.created)
                    .map(|(k, _)| k.clone())
            {
                cache.remove(&old);
            }
            cache
                .entry(handle.to_owned())
                .or_insert_with(|| {
                    Arc::new(Profile {
                        created: Instant::now(),
                        identity: OnceCell::new(),
                        entries: OnceCell::new(),
                    })
                })
                .clone()
        };
        profile
            .identity
            .get_or_try_init(|| async {
                let mut endpoint = Url::parse("https://soundcloud.com/oembed?format=json").unwrap();
                endpoint
                    .query_pairs_mut()
                    .append_pair("url", &format!("https://soundcloud.com/{handle}"));
                let meta = client.document(endpoint, 128 * 1024).await?;
                let metadata: serde_json::Value =
                    serde_json::from_str(&meta).map_err(|_| INVALID)?;
                let id = profile_id(&metadata, handle).ok_or(INVALID)?;
                let avatar = metadata["thumbnail_url"]
                    .as_str()
                    .filter(|url| {
                        url.starts_with("https://i1.sndcdn.com/") && crate::catalog::artwork(url)
                    })
                    .map(str::to_owned);
                let name = metadata["author_name"]
                    .as_str()
                    .unwrap_or(handle)
                    .chars()
                    .take(200)
                    .collect();
                Ok::<_, String>(ArtistFeed {
                    user_id: id.to_string(),
                    handle: handle.to_owned(),
                    name,
                    avatar,
                    tracks: Vec::new(),
                })
            })
            .await?;
        Ok(profile)
    }

    async fn get(&self, client: &SearchClient, handle: &str) -> Result<Arc<Profile>, String> {
        let profile = self.profile(client, handle).await?;
        let id = &profile.identity.get().ok_or(INVALID)?.user_id;
        profile
            .entries
            .get_or_try_init(|| async {
                let feed = Url::parse(&format!(
                    "https://feeds.soundcloud.com/users/soundcloud:users:{id}/sounds.rss"
                ))
                .map_err(|_| INVALID)?;
                entries(&client.document(feed, 4 * 1024 * 1024).await?, handle)
            })
            .await?;
        Ok(profile)
    }

    async fn artist(&self, client: &SearchClient, handle: &str) -> Result<ArtistFeed, String> {
        let profile = self.profile(client, handle).await?;
        let mut data = profile.identity.get().ok_or(INVALID)?.clone();
        if let Ok(profile) = self.get(client, handle).await {
            data.tracks = profile.entries.get().ok_or(INVALID)?.clone();
        }
        Ok(data)
    }

    pub async fn source(&self, client: &SearchClient, url: &str) -> Result<String, String> {
        let (canonical, handle) = track_link(url).ok_or(INVALID)?;
        if url != canonical {
            return Err(INVALID.into());
        }
        let profile = self.get(client, &handle).await?;
        profile
            .entries
            .get()
            .unwrap()
            .iter()
            .find(|e| e.url == url)
            .map(|e| e.enclosure.clone())
            .ok_or_else(|| EXPIRED.into())
    }
}

#[tauri::command]
pub async fn profile_tracks(
    client: tauri::State<'_, SearchClient>,
    feeds: tauri::State<'_, Feeds>,
    handle: String,
) -> Result<Vec<Entry>, String> {
    let profile = feeds.get(&client, &handle).await?;
    Ok(profile.entries.get().unwrap().clone())
}

#[tauri::command]
pub async fn artist_feed(
    client: tauri::State<'_, SearchClient>,
    feeds: tauri::State<'_, Feeds>,
    handle: Option<String>,
    name: String,
) -> Result<ArtistFeed, String> {
    if let Some(handle) = handle {
        return feeds.artist(&client, &handle).await;
    }
    let mut seen = std::collections::HashSet::new();
    let handles = client
        .tracks(&name)
        .await?
        .into_iter()
        .map(|row| row.handle)
        .filter(|handle| seen.insert(handle.clone()))
        .take(4);
    for handle in handles {
        if let Ok(profile) = feeds.profile(&client, &handle).await {
            let feed = profile.identity.get().ok_or(INVALID)?;
            if feed.name.trim().to_lowercase() == name.trim().to_lowercase() {
                return feeds.artist(&client, &handle).await;
            }
        }
    }
    Err(INVALID.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rss_only_accepts_published_audio_for_same_profile() {
        let xml = r#"<rss><channel><item><title>A &amp; B</title><link>https://soundcloud.com/demo/track</link><itunes:author><![CDATA[DJ]]></itunes:author><itunes:duration>01:02:03</itunes:duration><enclosure type="audio/mpeg" url="https://feeds.soundcloud.com/stream/12-demo-track.mp3"/></item></channel></rss>"#;
        let items = entries(xml, "demo").unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].title, "A & B");
        assert_eq!(items[0].artist, "DJ");
        assert_eq!(items[0].duration_ms, Some(3723000));
        assert!(entries(xml, "other").unwrap().is_empty());
        assert!(
            entries(&xml.replace("feeds.soundcloud.com", "example.org"), "demo")
                .unwrap()
                .is_empty()
        );
        assert!(
            entries(&xml.replace("audio/mpeg", "text/html"), "demo")
                .unwrap()
                .is_empty()
        );
        assert!(!serde_json::to_string(&items).unwrap().contains("stream/"));
        assert!(!valid_handle("artist/other"));
        assert!(entries("<html/>", "demo").is_err());
    }
}
