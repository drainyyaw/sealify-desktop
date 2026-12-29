//! # Example
//!
//! ```no_run
//! use soundcloud_dl::SoundCloud;
//!
//! # async fn run() -> Result<(), soundcloud_dl::Error> {
//! let sc = SoundCloud::new().await?;
//! let track = sc.resolve_track("https://soundcloud.com/forss/flickermood").await?;
//! let audio = sc.download(&track, std::path::Path::new("out"), &Default::default()).await?;
//! println!("saved: {}", audio.path.display());
//! # Ok(())
//! # }
//! ```

pub mod client;
pub mod error;
pub mod hls;
pub mod model;
pub mod mp4;

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

pub use client::SoundCloud;
pub use error::{Error, Result};
pub use hls::StreamDownload;
pub use model::TrackInfo;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct DownloadOptions {
    pub save_json: bool,
}

pub type ProgressFn = dyn Fn(u8) + Send + Sync;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Downloaded {
    pub track: TrackInfo,
    pub path: PathBuf,
    pub container: String,
    pub bytes: u64,
    pub duration_ms: u64,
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

pub fn track_stem(track: &TrackInfo) -> String {
    let artist = track
        .user
        .as_ref()
        .map(|u| u.username.as_str())
        .unwrap_or("unknown");
    sanitize_filename(&format!("{artist} - {}", track.title))
}

pub async fn download_url(
    sc: &SoundCloud,
    url: &str,
    out_dir: &Path,
    opts: &DownloadOptions,
) -> Result<Vec<Downloaded>> {
    let tracks = sc.resolve_tracks(url).await?;
    let dir = ensure_dir(out_dir)?;
    let mut saved = Vec::new();
    for track in &tracks {
        match sc.download(track, &dir, opts).await {
            Ok(audio) => saved.push(audio),
            Err(err) => {
                eprintln!("skip {}: {err}", model::url_or_empty(track, url));
            }
        }
    }
    Ok(saved)
}

fn ensure_dir(path: &Path) -> Result<PathBuf> {
    std::fs::create_dir_all(path)?;
    Ok(path.to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_strips_windows_unsafe() {
        assert_eq!(sanitize_filename(r#"a<>:"/\|?*b"#), "a b");
    }

    #[test]
    fn sanitize_keeps_cyrillic_and_dots() {
        assert_eq!(sanitize_filename("Снег - 海.mp3"), "Снег - 海.mp3");
    }

    #[test]
    fn sanitize_empties_fall_back() {
        assert_eq!(sanitize_filename("///..."), "track");
    }

    #[test]
    fn stem_from_artist_and_title() {
        let track = TrackInfo::fixture();
        assert_eq!(track_stem(&track), "Someone - A fine tune");
    }
}
