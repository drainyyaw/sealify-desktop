//! # Example
//!
//! ```no_run
//! use yandex_music_dl::YandexMusic;
//!
//! # async fn run() -> Result<(), yandex_music_dl::Error> {
//! let ym = YandexMusic::with_token("OAUTH_TOKEN");
//! let track = ym.track("100878385").await?;
//! let audio = ym.download(&track, std::path::Path::new("out")).await?;
//! println!("saved: {}", audio.path.display());
//! # Ok(())
//! # }
//! ```

pub mod client;
pub mod error;
pub mod model;

use std::path::{Path, PathBuf};

pub use client::YandexMusic;
pub use error::{Error, Result};
pub use model::{Resource, TrackInfo};

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Downloaded {
    pub track: TrackInfo,
    pub path: PathBuf,
    pub container: String,
    pub bytes: u64,
    pub duration_ms: u64,
    pub preview: bool,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StreamUrl {
    pub url: String,
    pub preview: bool,
    pub bitrate_kbps: u32,
}

pub fn sanitize_filename(name: &str) -> String {
    let mut out: String = name
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => ' ',
            c if c.is_control() => ' ',
            c => c,
        })
        .collect();
    while out.contains("  ") {
        out = out.replace("  ", " ");
    }
    let mut out = out.trim().trim_matches('.').to_string();
    if out.is_empty() {
        out = "track".to_string();
    }
    let max = 160;
    if out.len() > max {
        out.truncate(max);
    }
    out.trim_end_matches([' ', '.']).to_string()
}

pub async fn download_url(ym: &YandexMusic, url: &str, out_dir: &Path) -> Result<Vec<Downloaded>> {
    let resource = ym.resolve(url).await?;
    let dir = out_dir.to_path_buf();
    tokio::fs::create_dir_all(&dir).await?;
    let tracks = match resource {
        Resource::Track(track) => vec![track],
        Resource::Album { tracks, .. } => tracks,
    };
    let mut saved = Vec::new();
    for track in &tracks {
        match ym.download(track, &dir).await {
            Ok(audio) => saved.push(audio),
            Err(err) => {
                eprintln!("skip {}: {err}", track.id);
            }
        }
    }
    Ok(saved)
}

pub fn extract_oauth_token(text: &str) -> Option<String> {
    let text = text.trim();
    if let Some(pos) = text.find("access_token=") {
        let rest = &text[pos + "access_token=".len()..];
        let end = rest.find('&').unwrap_or(rest.len());
        let token = &rest[..end];
        return (!token.is_empty()
            && token.len() <= 2048
            && token.bytes().all(|b| b.is_ascii_graphic()))
        .then(|| token.to_string());
    }
    if !text.is_empty()
        && text.len() <= 2048
        && text.bytes().all(|b| b.is_ascii_graphic())
        && !text.contains(['/', '?', '&', '=', '#'])
    {
        return Some(text.to_string());
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_strips_windows_unsafe() {
        assert_eq!(sanitize_filename(r#"a<>:"/\|?*b"#), "a b");
    }

    #[test]
    fn sanitize_keeps_cyrillic() {
        assert_eq!(sanitize_filename("Снег - 海.mp3"), "Снег - 海.mp3");
    }

    #[test]
    fn stem_from_artist_and_title() {
        let track = TrackInfo::fixture();
        assert_eq!(crate::model::track_stem(&track), "Someone - A fine tune");
    }

    #[test]
    fn extract_token_from_redirect_url() {
        let url = "https://music.yandex.ru/#access_token=AgAAAAAtest_token_123&token_type=bearer&expires_in=31536000";
        assert_eq!(
            extract_oauth_token(url).as_deref(),
            Some("AgAAAAAtest_token_123")
        );
    }

    #[test]
    fn extract_token_from_bare() {
        assert_eq!(
            extract_oauth_token("AgAAAAAtest_token_123").as_deref(),
            Some("AgAAAAAtest_token_123")
        );
        assert_eq!(
            extract_oauth_token("  AgAAAAAtest_token_123  ").as_deref(),
            Some("AgAAAAAtest_token_123")
        );
    }

    #[test]
    fn extract_token_rejects_garbage() {
        assert_eq!(extract_oauth_token(""), None);
        assert_eq!(extract_oauth_token("https://music.yandex.ru/"), None);
        assert_eq!(extract_oauth_token("not a token with spaces"), None);
    }
}
