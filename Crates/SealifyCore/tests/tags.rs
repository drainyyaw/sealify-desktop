use sealify_core::read_tags;
use std::path::Path;

#[test]
#[ignore = "needs TAG_FILE pointing at a tagged MP3/FLAC"]
fn reads_tags_from_real_file() {
    let path = std::env::var("TAG_FILE").expect("set TAG_FILE");
    let (tags, cover) = read_tags(Path::new(&path)).expect("probe");
    println!(
        "title={:?} artist={:?} album={:?}",
        tags.title, tags.artist, tags.album
    );
    println!(
        "source={:?} year={:?} description={} chars, rate={:?}",
        tags.source,
        tags.date,
        tags.description
            .as_deref()
            .unwrap_or_default()
            .chars()
            .count(),
        tags.sample_rate
    );
    println!(
        "cover={:?}",
        cover
            .as_ref()
            .map(|c| (c.data.len(), c.media_type.as_str()))
    );
    assert!(
        tags.title.is_some() || tags.artist.is_some(),
        "no tags read"
    );
}

fn tagged_mp3() -> Vec<u8> {
    fn text_frame(id: &str, text: &str) -> Vec<u8> {
        let mut body = vec![0x03]; // UTF-8
        body.extend_from_slice(text.as_bytes());
        let mut f = Vec::new();
        f.extend_from_slice(id.as_bytes());
        f.extend_from_slice(&(body.len() as u32).to_be_bytes());
        f.extend_from_slice(&[0, 0]);
        f.extend_from_slice(&body);
        f
    }
    fn apic_frame(mime: &str, image: &[u8]) -> Vec<u8> {
        let mut body = vec![0x03]; // UTF-8
        body.extend_from_slice(mime.as_bytes());
        body.push(0);
        body.push(0x03); // front cover
        body.push(0); // empty description
        body.extend_from_slice(image);
        let mut f = Vec::new();
        f.extend_from_slice(b"APIC");
        f.extend_from_slice(&(body.len() as u32).to_be_bytes());
        f.extend_from_slice(&[0, 0]);
        f.extend_from_slice(&body);
        f
    }
    let mut frames = Vec::new();
    frames.extend(text_frame("TIT2", "Test Title"));
    frames.extend(text_frame("TPE1", "Test Artist"));
    frames.extend(text_frame("TALB", "Test Album"));
    frames.extend(text_frame(
        "TXXX",
        "purl\0https://www.youtube.com/watch?v=Z1234567890",
    ));
    let mut description = text_frame("TXXX", "description\0Test OST by Studio\nArtist: Studio");
    description[10] = 0;
    frames.extend(description);
    frames.extend(text_frame("TRCK", "34/45"));
    frames.extend(apic_frame("image/jpeg", &[0xFF, 0xD8, 0xFF, 0xE0, 1, 2, 3]));

    let tag_len = frames.len();
    let mut out = b"ID3".to_vec();
    out.extend_from_slice(&[0x03, 0x00, 0x00]);
    out.push(((tag_len >> 21) & 0x7F) as u8);
    out.push(((tag_len >> 14) & 0x7F) as u8);
    out.push(((tag_len >> 7) & 0x7F) as u8);
    out.push((tag_len & 0x7F) as u8);
    out.extend_from_slice(&frames);
    out.extend_from_slice(&[0xFF, 0xFB, 0x90, 0x00]);
    out.extend_from_slice(&[0u8; 413]);
    out
}

#[test]
fn reads_id3v2_tags_and_cover() {
    let dir = std::env::temp_dir();
    let path = dir.join(format!("sealify-tagtest-{}.mp3", std::process::id()));
    std::fs::write(&path, tagged_mp3()).unwrap();
    let (tags, cover) = read_tags(&path).expect("probe tagged mp3");
    assert_eq!(tags.title.as_deref(), Some("Test Title"));
    assert_eq!(tags.artist.as_deref(), Some("Test Artist"));
    assert_eq!(tags.album.as_deref(), Some("Test Album"));
    assert_eq!(
        tags.source.as_deref(),
        Some("https://www.youtube.com/watch?v=Z1234567890")
    );
    assert_eq!(
        tags.description.as_deref(),
        Some("Test OST by Studio\nArtist: Studio")
    );
    assert_eq!(tags.track.as_deref(), Some("34/45"));
    let cover = cover.expect("cover present");
    assert_eq!(cover.media_type, "image/jpeg");
    assert!(cover.data.starts_with(&[0xFF, 0xD8]));
    std::fs::remove_file(&path).ok();
}
