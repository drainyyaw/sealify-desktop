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
    Api {
        code: i64,
        message: String,
    },
    AuthFailed(String),
    TwoFactorRequired {
        validation_type: String,
        phone_mask: Option<String>,
    },
    CaptchaRequired {
        captcha_sid: String,
        captcha_img: String,
    },
    NoStream(String),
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
            Error::Api { code, message } => write!(f, "vk api error {code}: {message}"),
            Error::AuthFailed(msg) => write!(f, "auth failed: {msg}"),
            Error::TwoFactorRequired {
                validation_type,
                phone_mask,
            } => write!(
                f,
                "2FA required ({validation_type}{}) — pass the code via login_2fa",
                phone_mask
                    .as_deref()
                    .map(|m| format!(", {m}"))
                    .unwrap_or_default()
            ),
            Error::CaptchaRequired {
                captcha_sid,
                captcha_img,
            } => {
                write!(f, "captcha required (sid {captcha_sid}, {captcha_img})")
            }
            Error::NoStream(what) => write!(f, "no downloadable stream for {what}"),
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
