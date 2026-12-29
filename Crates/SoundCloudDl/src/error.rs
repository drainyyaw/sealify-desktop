use std::fmt;
use std::io;

#[derive(Debug)]
pub enum Error {
    Http(reqwest::Error),
    Status {
        url: String,
        status: reqwest::StatusCode,
        body: String,
    },
    ClientId,
    NotFound(String),
    NoStream(String),
    Playlist(String),
    Fragment(String),
    Mux(String),
    Json(serde_json::Error),
    Io(io::Error),
    Other(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Http(e) => write!(f, "http: {e}"),
            Error::Status { url, status, body } => {
                if body.is_empty() {
                    write!(f, "{url}: {status}")
                } else {
                    write!(f, "{url}: {status}: {body}")
                }
            }
            Error::ClientId => write!(f, "could not obtain a SoundCloud client_id"),
            Error::NotFound(url) => write!(f, "not found: {url}"),
            Error::NoStream(url) => write!(f, "no playable stream for {url}"),
            Error::Playlist(msg) => write!(f, "playlist: {msg}"),
            Error::Fragment(msg) => write!(f, "fragment: {msg}"),
            Error::Mux(msg) => write!(f, "mux: {msg}"),
            Error::Json(e) => write!(f, "json: {e}"),
            Error::Io(e) => write!(f, "io: {e}"),
            Error::Other(msg) => write!(f, "{msg}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<reqwest::Error> for Error {
    fn from(e: reqwest::Error) -> Self {
        Error::Http(e)
    }
}

impl From<serde_json::Error> for Error {
    fn from(e: serde_json::Error) -> Self {
        Error::Json(e)
    }
}

impl From<io::Error> for Error {
    fn from(e: io::Error) -> Self {
        Error::Io(e)
    }
}

pub type Result<T> = std::result::Result<T, Error>;
