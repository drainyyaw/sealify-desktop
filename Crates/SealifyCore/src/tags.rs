use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::{
    Limit, MetadataOptions, MetadataRevision, StandardTagKey as Key, StandardVisualKey, Value,
};
use symphonia::core::probe::Hint;
use symphonia::default::get_probe;

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Tags {
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub album_artist: Option<String>,
    pub composer: Option<String>,
    pub genre: Option<String>,
    pub date: Option<String>,
    pub track: Option<String>,
    pub label: Option<String>,
    pub isrc: Option<String>,
    pub bpm: Option<String>,
    pub source: Option<String>,
    pub description: Option<String>,
    pub comment: Option<String>,
    pub encoder: Option<String>,
    pub sample_rate: Option<u32>,
    pub channels: Option<usize>,
}

#[derive(Debug, Clone)]
pub struct Cover {
    pub data: Vec<u8>,
    pub media_type: String,
}

fn collect(revision: &MetadataRevision, tags: &mut Tags, cover: &mut Option<Cover>) {
    for tag in revision.tags().iter().take(512) {
        if matches!(tag.value, Value::Binary(_) | Value::Flag) {
            continue;
        }
        let custom = tag.key.strip_prefix("TXXX:").unwrap_or(&tag.key);
        let (slot, limit) = match tag.std_key {
            Some(Key::TrackTitle) => (&mut tags.title, 300),
            Some(Key::Artist) => (&mut tags.artist, 300),
            Some(Key::Album) => (&mut tags.album, 300),
            Some(Key::AlbumArtist) => (&mut tags.album_artist, 300),
            Some(Key::Composer) => (&mut tags.composer, 300),
            Some(Key::Genre) => (&mut tags.genre, 100),
            Some(Key::Date | Key::ReleaseDate | Key::OriginalDate) => (&mut tags.date, 32),
            Some(Key::TrackNumber) => (&mut tags.track, 24),
            Some(Key::Label | Key::Copyright) => (&mut tags.label, 300),
            Some(Key::IdentIsrc) => (&mut tags.isrc, 24),
            Some(Key::Bpm) => (&mut tags.bpm, 12),
            Some(Key::Encoder | Key::EncoderSettings | Key::EncodedBy) => (&mut tags.encoder, 150),
            Some(Key::Description | Key::PodcastDescription) => (&mut tags.description, 5000),
            Some(Key::Comment) => (&mut tags.comment, 2048),
            Some(Key::UrlSource | Key::Url | Key::UrlPodcast) => (&mut tags.source, 2048),
            _ if custom.eq_ignore_ascii_case("purl")
                || custom.eq_ignore_ascii_case("webpage_url") =>
            {
                (&mut tags.source, 2048)
            }
            _ if custom.eq_ignore_ascii_case("comment") => (&mut tags.comment, 2048),
            _ if custom.eq_ignore_ascii_case("description")
                || custom.eq_ignore_ascii_case("synopsis") =>
            {
                (&mut tags.description, 5000)
            }
            _ => continue,
        };
        if slot.is_some() {
            continue;
        }
        let value = tag.value.to_string();
        let value = value.trim_matches(['\0', '\u{feff}']).trim();
        if !value.is_empty() {
            *slot = Some(
                value
                    .chars()
                    .filter(|c| !c.is_control() || *c == '\n')
                    .take(limit)
                    .collect(),
            );
        }
    }
    if cover.is_none() {
        let image = revision
            .visuals()
            .iter()
            .filter(|v| {
                matches!(v.usage, Some(StandardVisualKey::FrontCover) | None)
                    && (1..=8 * 1024 * 1024).contains(&v.data.len())
            })
            .max_by_key(|v| v.usage.is_some());
        if let Some(v) = image {
            *cover = Some(Cover {
                data: v.data.to_vec(),
                media_type: v.media_type.clone(),
            });
        }
    }
}

fn syncsafe(bytes: &[u8]) -> Option<u32> {
    bytes
        .iter()
        .try_fold(0, |n, &b| (b < 128).then_some((n << 7) | u32::from(b)))
}

fn description_lines(path: &Path, decoded: &str) -> Option<String> {
    if decoded.contains('\n') {
        return None;
    }
    let mut file = std::fs::File::open(path).ok()?;
    let mut header = [0; 10];
    file.read_exact(&mut header).ok()?;
    if &header[..3] != b"ID3" || !matches!(header[3], 3 | 4) || header[5] != 0 {
        return None;
    }
    let version = header[3];
    let mut left = syncsafe(&header[6..])?;
    if left > 16 * 1024 * 1024 {
        return None;
    }
    let mut budget = 256 * 1024u32;
    for _ in 0..512 {
        left = left.checked_sub(10)?;
        file.read_exact(&mut header).ok()?;
        let size = if version == 4 {
            syncsafe(&header[4..8])?
        } else {
            u32::from_be_bytes(header[4..8].try_into().ok()?)
        };
        if size == 0 {
            return None;
        }
        left = left.checked_sub(size)?;
        if &header[..4] != b"TXXX" || header[9] != 0 || size > 32 * 1024 {
            file.seek(SeekFrom::Current(i64::from(size))).ok()?;
            continue;
        }
        budget = budget.checked_sub(size)?;
        let mut data = vec![0; size as usize];
        file.read_exact(&mut data).ok()?;
        if data[0] != 0 {
            continue;
        }
        let mut parts = data[1..].split(|b| *b == 0);
        let key = parts.next()?;
        if !key.eq_ignore_ascii_case(b"description") && !key.eq_ignore_ascii_case(b"synopsis") {
            continue;
        }
        let body = parts.next()?;
        if !body.contains(&b'\n') && !body.contains(&b'\r') {
            continue;
        }
        let text: String = body.iter().copied().map(char::from).collect();
        let flat: String = text.chars().filter(|c| !c.is_control()).collect();
        if flat.trim().chars().take(5000).eq(decoded.chars()) {
            return Some(
                text.trim()
                    .replace("\r\n", "\n")
                    .replace('\r', "\n")
                    .chars()
                    .filter(|c| !c.is_control() || *c == '\n')
                    .take(5000)
                    .collect(),
            );
        }
    }
    None
}

pub fn read(path: &Path) -> Option<(Tags, Option<Cover>)> {
    let file = std::fs::File::open(path).ok()?;
    let ext = path.extension()?.to_str()?.to_lowercase();
    let mut hint = Hint::new();
    hint.with_extension(&ext);
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    let limits = MetadataOptions {
        limit_metadata_bytes: Limit::Maximum(256 * 1024),
        limit_visual_bytes: Limit::Maximum(8 * 1024 * 1024),
    };
    let mut probed = get_probe()
        .format(&hint, mss, &Default::default(), &limits)
        .ok()?;

    let mut tags = Tags::default();
    let mut cover = None;

    if let Some(rev) = probed
        .metadata
        .get()
        .as_mut()
        .and_then(|m| m.skip_to_latest())
    {
        collect(rev, &mut tags, &mut cover);
    }
    if let Some(rev) = probed.format.metadata().skip_to_latest() {
        collect(rev, &mut tags, &mut cover);
    }
    if let Some(track) = probed.format.default_track() {
        tags.sample_rate = track.codec_params.sample_rate;
        tags.channels = track.codec_params.channels.map(|v| v.count());
    }
    if tags.comment == tags.source {
        tags.comment = None;
    }
    if let Some(original) = tags
        .description
        .as_deref()
        .and_then(|s| description_lines(path, s))
    {
        tags.description = Some(original);
    }
    Some((tags, cover))
}

#[cfg(test)]
mod tests {
    #[test]
    fn read_missing_file_is_none() {
        assert!(super::read(std::path::Path::new("no-such-file.mp3")).is_none());
    }
}
