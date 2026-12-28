use std::fmt;
use std::io;

#[derive(Debug)]
pub enum Error {
    Transport(String),
    Status(u32),
    Playability { status: String, reason: String },
    NoAudio(String),
    Ciphered(String),
    Json(serde_json::Error),
    Io(io::Error),
    Other(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Transport(step) => write!(f, "transport: {step}"),
            Error::Status(code) => write!(f, "http status: {code}"),
            Error::Playability { status, reason } => {
                write!(f, "playability {status}: {reason}")
            }
            Error::NoAudio(id) => write!(f, "no audio format for {id}"),
            Error::Ciphered(id) => write!(f, "audio is signature-ciphered for {id}"),
            Error::Json(e) => write!(f, "json: {e}"),
            Error::Io(e) => write!(f, "io: {e}"),
            Error::Other(msg) => write!(f, "{msg}"),
        }
    }
}

impl std::error::Error for Error {}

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
