use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Artist {
    pub id: u64,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct TrackInfo {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub duration_ms: u64,
    #[serde(default)]
    pub available: bool,
    #[serde(default)]
    pub artists: Vec<Artist>,
    #[serde(default)]
    pub albums: Vec<AlbumRef>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct AlbumRef {
    pub id: u64,
    pub title: String,
}

impl TrackInfo {
    pub fn artist_name(&self) -> &str {
        self.artists
            .first()
            .map(|a| a.name.as_str())
            .unwrap_or("unknown")
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct DownloadInfoEntry {
    pub codec: String,
    pub bitrate_in_kbps: u32,
    #[serde(default)]
    pub preview: bool,
    #[serde(default)]
    pub direct: bool,
    #[serde(default)]
    pub download_info_url: String,
    #[serde(default)]
    pub url: String,
}

#[derive(Debug, Clone)]
pub enum Resource {
    Track(TrackInfo),
    Album {
        id: u64,
        title: String,
        tracks: Vec<TrackInfo>,
    },
}

impl Resource {
    pub fn is_track(&self) -> bool {
        matches!(self, Resource::Track(_))
    }
}

pub fn track_stem(track: &TrackInfo) -> String {
    crate::sanitize_filename(&format!("{} - {}", track.artist_name(), track.title))
}

impl TrackInfo {
    pub fn fixture() -> Self {
        Self {
            id: "1".into(),
            title: "A fine tune".into(),
            duration_ms: 123_456,
            available: true,
            artists: vec![Artist {
                id: 7,
                name: "Someone".into(),
            }],
            albums: vec![],
        }
    }
}
