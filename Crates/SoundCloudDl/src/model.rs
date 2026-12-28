use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Transcoding {
    pub url: String,
    #[serde(default)]
    pub preset: String,
    #[serde(default)]
    pub duration: u64,
    #[serde(default)]
    pub snipped: bool,
    #[serde(default)]
    pub quality: String,
    #[serde(default)]
    pub format: Option<TranscodingFormat>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TranscodingFormat {
    #[serde(default)]
    pub protocol: String,
    #[serde(default, rename = "mime_type")]
    pub mime_type: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct User {
    #[serde(default)]
    pub id: u64,
    #[serde(default)]
    pub username: String,
    #[serde(default, alias = "permalink_url")]
    pub permalink_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TrackInfo {
    pub id: u64,
    pub title: String,
    #[serde(default, alias = "permalink_url")]
    pub permalink_url: String,
    #[serde(default)]
    pub duration: u64,
    #[serde(default)]
    pub downloadable: bool,
    #[serde(default)]
    pub policy: String,
    #[serde(default)]
    pub user: Option<User>,
    #[serde(default)]
    pub media: Option<Media>,
}

impl Default for TrackInfo {
    fn default() -> Self {
        Self {
            id: 0,
            title: String::new(),
            permalink_url: String::new(),
            duration: 0,
            downloadable: false,
            policy: String::new(),
            user: None,
            media: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Media {
    #[serde(default)]
    pub transcodings: Vec<Transcoding>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Playlist {
    pub id: u64,
    pub title: String,
    #[serde(default, alias = "permalink_url")]
    pub permalink_url: String,
    #[serde(default)]
    pub tracks: Vec<serde_json::Value>,
}

impl Default for Playlist {
    fn default() -> Self {
        Self {
            id: 0,
            title: String::new(),
            permalink_url: String::new(),
            tracks: Vec::new(),
        }
    }
}

#[derive(Debug, Clone)]
pub enum Resource {
    Track(TrackInfo),
    Playlist(Playlist),
    User { id: u64, username: String },
}

impl Resource {
    pub fn is_track(&self) -> bool {
        matches!(self, Resource::Track(_))
    }
}

pub fn parse_resource(value: serde_json::Value) -> crate::Result<Resource> {
    let kind = value.get("kind").and_then(|k| k.as_str()).unwrap_or("");
    match kind {
        "track" => serde_json::from_value(value)
            .map(Resource::Track)
            .map_err(crate::Error::Json),
        "playlist" | "set" => {
            serde_json::from_value(value).map(Resource::Playlist).map_err(crate::Error::Json)
        }
        "user" => {
            let id = value.get("id").and_then(|v| v.as_u64()).unwrap_or(0);
            let username = value
                .get("username")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            Ok(Resource::User { id, username })
        }
        other => Err(crate::Error::Other(format!("unexpected kind: {other:?}"))),
    }
}

pub fn url_or_empty(track: &TrackInfo, fallback: &str) -> String {
    if track.permalink_url.is_empty() {
        fallback.to_string()
    } else {
        track.permalink_url.clone()
    }
}

impl TrackInfo {
    pub fn fixture() -> Self {
        Self {
            id: 1,
            title: "A fine tune".into(),
            permalink_url: "https://soundcloud.com/someone/a-fine-tune".into(),
            duration: 123_456,
            user: Some(User {
                id: 7,
                username: "Someone".into(),
                permalink_url: "https://soundcloud.com/someone".into(),
            }),
            ..Self::default()
        }
    }
}
