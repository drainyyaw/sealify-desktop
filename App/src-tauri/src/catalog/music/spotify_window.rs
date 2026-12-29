use super::{PlaylistPage, spotify};
use crate::webview_fetch;
use std::time::Duration;
use tauri::{AppHandle, Url};

const TIMEOUT: Duration = Duration::from_secs(8);

const EXTRACT: &str = r#"(() => {
    const data = document.getElementById('__NEXT_DATA__');
    return data && data.textContent ? data.textContent : '';
})()"#;

fn allowed(url: &Url) -> bool {
    url.as_str() == "about:blank"
        || (url.scheme() == "https"
            && url.port().is_none()
            && url.username().is_empty()
            && url.password().is_none_or(|p| p.is_empty())
            && url
                .host_str()
                .is_some_and(|host| matches!(host, "open.spotify.com" | "embed.spotify.com")))
}

pub(super) async fn playlist(app: &AppHandle, id: &str) -> Result<PlaylistPage, String> {
    if cfg!(test) {
        return Err(webview_fetch::UNAVAILABLE.into());
    }
    open(app, id).await
}

pub(crate) async fn open(app: &AppHandle, id: &str) -> Result<PlaylistPage, String> {
    if !(id.len() == 22 && id.bytes().all(|b| b.is_ascii_alphanumeric())) {
        return Err(super::INVALID.into());
    }
    let url = Url::parse(&format!("https://embed.spotify.com/playlist/{id}"))
        .map_err(|_| super::INVALID)?;
    let state = webview_fetch::run(app, "spotify-playlist", url, allowed, EXTRACT, TIMEOUT).await?;
    spotify::list_from_state(&state, id).ok_or_else(|| {
        "Spotify не показал треклист. Проверьте, что плейлист открыт для всех.".into()
    })
}
