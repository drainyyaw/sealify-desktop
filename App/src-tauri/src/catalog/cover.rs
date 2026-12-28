use super::{SearchClient, State, StatusCode, Url, artwork};
use std::time::Duration;
use tauri::ipc::Response;

const LIMIT: usize = 1024 * 1024;

fn thumbnail_url(raw: &str) -> Option<Url> {
    if !artwork(raw) {
        return None;
    }
    let url = Url::parse(raw).ok()?;
    if url.as_str() != raw || url.query().is_some() || url.path().contains("//") {
        return None;
    }
    let path = url.path();
    let allowed = match url.host_str()? {
        "i1.sndcdn.com" => path.starts_with("/artworks-") || path.starts_with("/avatars-"),
        "archive.org" => path.starts_with("/services/img/"),
        host if host.ends_with(".mzstatic.com") => path.starts_with("/image/thumb/"),
        "img.hearthis.at" | "i.audiomack.com" | "usercontent.jamendo.com" => {
            [".jpg", ".jpeg", ".png", ".webp"]
                .iter()
                .any(|ext| path.ends_with(ext))
        }
        "i.scdn.co" | "avatars.yandex.net" | "cdn-images.dzcdn.net" | "i.ytimg.com" => true,
        _ => false,
    };
    allowed.then_some(url)
}

fn raster(bytes: &[u8]) -> bool {
    bytes.starts_with(b"\xff\xd8\xff")
        || bytes.starts_with(b"\x89PNG\r\n\x1a\n")
        || (bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP"))
}

#[tauri::command]
pub async fn cover_thumbnail(client: State<'_, SearchClient>, url: String) -> Result<Response, ()> {
    let url = thumbnail_url(&url).ok_or(())?;
    let mut response = client
        .http()
        .map_err(|_| ())?
        .get(url)
        .timeout(Duration::from_secs(4))
        .send()
        .await
        .map_err(|_| ())?;
    if response.status() != StatusCode::OK
        || response
            .content_length()
            .is_some_and(|len| len > LIMIT as u64)
    {
        return Err(());
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| ())? {
        if bytes.len() + chunk.len() > LIMIT {
            return Err(());
        }
        bytes.extend_from_slice(&chunk);
    }
    if !raster(&bytes) {
        return Err(());
    }
    Ok(Response::new(bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_known_public_artwork_and_small_raster_formats() {
        for url in [
            "https://i1.sndcdn.com/artworks-abc-t200x200.jpg",
            "https://avatars.yandex.net/get-music-content/123/a/200x200",
            "https://i.scdn.co/image/123",
            "https://is1-ssl.mzstatic.com/image/thumb/album/200x200bb.jpg",
        ] {
            assert!(thumbnail_url(url).is_some());
        }
        for url in [
            "https://archive.org/details/album",
            "https://i1.sndcdn.com/track.mp3",
            "https://i1.sndcdn.com/artworks-test.jpg?query=1",
            "http://i.scdn.co/image/id",
            "https://example.org/image/demo.png",
        ] {
            assert!(thumbnail_url(url).is_none());
        }
        assert!(raster(include_bytes!(
            "../../../src/Assets/Seals/Seal02-small.webp"
        )));
        assert!(!raster(b"<svg/>"));
        assert!(!raster(b"RIFF....WAVE"));
    }
}
