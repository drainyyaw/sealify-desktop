use super::vault;
use futures_util::future::abortable;
use serde::{Deserialize, Serialize};
use std::sync::Mutex;
use tauri::{State, WebviewWindow};
use yandex_music_dl::YandexMusic;

const BUSY: &str = "Дождитесь завершения входа в Яндекс Музыку.";
const NETWORK: &str = "Нет ответа от Яндекс Музыки. Проверьте подключение.";
const NOT_SIGNED_IN: &str = "Сначала войдите в Яндекс Музыку в настройках.";
const NOT_FOUND: &str = "Не нашли запись по этой ссылке.";
const PREVIEW: &str =
    "Доступен только фрагмент. Проверьте подписку и доступность записи в Яндекс Музыке.";

#[derive(Default)]
pub struct YandexAccount {
    login_in_flight: std::sync::atomic::AtomicBool,
    pending: Mutex<Option<futures_util::future::AbortHandle>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Action {
    Status,
    Login,
    Disconnect,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub configured: bool,
    pub saved: bool,
    pub music_access: bool,
    pub username: Option<String>,
    pub warning: Option<&'static str>,
}

fn to_status(username: Option<String>, music_access: bool, configured: bool) -> Status {
    Status {
        configured,
        saved: username.is_some(),
        music_access,
        username,
        warning: None,
    }
}

fn restored_status(result: Result<String, &'static str>) -> Status {
    match result {
        Ok(name) => to_status(Some(name), false, true),
        Err(warning) => Status {
            saved: true,
            warning: Some(warning),
            ..to_status(None, false, true)
        },
    }
}

fn client_from_vault() -> Result<Option<(String, YandexMusic)>, &'static str> {
    let Some(credential) = vault::yandex_session()? else {
        return Ok(None);
    };
    let ym = YandexMusic::with_token(credential.secret.as_str().to_string());
    Ok(Some((credential.id, ym)))
}

pub(crate) fn playlist_request(
    client: &reqwest::Client,
    url: reqwest::Url,
) -> Result<reqwest::RequestBuilder, &'static str> {
    let likes = url
        .path()
        .strip_prefix("/users/")
        .and_then(|s| s.strip_suffix("/likes/tracks"))
        .is_some_and(|s| {
            s.parse::<u64>()
                .is_ok_and(|id| id > 0 && id.to_string() == s)
        });
    if url.origin().ascii_serialization() != "https://api.music.yandex.net"
        || !(url.path().starts_with("/playlist/")
            || url.path() == "/account/status"
            || likes
            || url.path().starts_with("/users/") && url.path().contains("/playlists/"))
    {
        return Err(NOT_FOUND);
    }
    let credential = vault::yandex_session()?.ok_or(NOT_SIGNED_IN)?;
    let mut auth =
        reqwest::header::HeaderValue::from_str(&format!("OAuth {}", credential.secret.as_str()))
            .map_err(|_| NOT_SIGNED_IN)?;
    auth.set_sensitive(true);
    Ok(client.get(url).header(reqwest::header::AUTHORIZATION, auth))
}

#[tauri::command]
pub async fn yandex_account(
    window: WebviewWindow,
    account: State<'_, YandexAccount>,
    action: Action,
    client_id: Option<String>,
) -> Result<Status, &'static str> {
    let _ = client_id;
    if window.label() != "main" {
        return Err(NETWORK);
    }
    if account
        .login_in_flight
        .load(std::sync::atomic::Ordering::SeqCst)
    {
        return Err(BUSY);
    }
    let configured = vault::yandex_client()?;
    match action {
        Action::Disconnect => {
            vault::yandex_clear()?;
            Ok(to_status(None, false, configured.is_some()))
        }
        Action::Status => {
            if let Some(previous) = vault::yandex_session()? {
                return Ok(to_status(Some(previous.id), true, true));
            }
            let Some(stored) = vault::yandex_id()? else {
                return Ok(to_status(None, false, true));
            };
            if configured.is_none() {
                vault::yandex_save_client(&stored.id)?;
            }
            Ok(restored_status(
                super::yandex_login::profile(&stored.id, &stored.secret).await,
            ))
        }
        Action::Login => {
            if vault::yandex_session()?.is_some() {
                return Err("Сначала отключите текущий профиль Яндекса.");
            }
            if account
                .login_in_flight
                .swap(true, std::sync::atomic::Ordering::SeqCst)
            {
                return Err(BUSY);
            }
            let (login, handle) = abortable(super::yandex_login::login_music(&window));
            *account.pending.lock().map_err(|_| BUSY)? = Some(handle);
            let result = login.await;
            account.pending.lock().map_err(|_| BUSY)?.take();
            account
                .login_in_flight
                .store(false, std::sync::atomic::Ordering::SeqCst);
            let Ok(result) = result else {
                return Err("Вход отменён.");
            };
            let (name, token) = result?;
            vault::yandex_session_save(&name, token.as_str())?;
            return Ok(to_status(Some(name), true, configured.is_some()));
        }
    }
}

#[tauri::command]
pub fn cancel_yandex_login(account: State<'_, YandexAccount>) -> Result<(), &'static str> {
    if let Some(handle) = account.pending.lock().map_err(|_| BUSY)?.take() {
        handle.abort();
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unavailable_profile_can_sign_in_again_without_reentering_the_id() {
        let status = restored_status(Err(NETWORK));
        assert!(status.configured && status.saved);
        assert_eq!(status.warning, Some(NETWORK));
        assert!(status.username.is_none() && !status.music_access);
        let status = restored_status(Ok("Listener".into()));
        assert_eq!(status.username.as_deref(), Some("Listener"));
        assert!(!status.music_access && status.warning.is_none());
    }

    #[test]
    fn yandex_only_canonical_recordings_are_accepted() {
        for path in ["track/42", "album/6/track/42"] {
            let page = format!("https://music.yandex.ru/{path}");
            assert_eq!(parse_track_id(&page), Some("42"));
        }
        for path in [
            "album/42",
            "artist/42",
            "album/a/track/42",
            "track/0",
            "track/42?x=1",
            "track/42/",
            "track/123456789012345678901",
        ] {
            assert!(parse_track_id(&format!("https://music.yandex.ru/{path}")).is_none());
        }
        assert!(parse_track_id("https://example.com/track/42").is_none());
    }

    #[test]
    fn yandex_rejects_previews_and_unrelated_media() {
        let stream = |url: &str, preview| yandex_music_dl::StreamUrl {
            url: url.into(),
            preview,
            bitrate_kbps: 192,
        };
        let url = "https://audio.strm.yandex.net/test.mp3";
        assert_eq!(full_source(stream(url, true)), Err(PREVIEW));
        assert_eq!(full_source(stream(url, false)).unwrap(), url);
        for other in [
            "https://strm.yandex.net.invalid/file",
            "http://strm.yandex.net/file",
            "https://archive.org/file",
        ] {
            assert!(full_source(stream(other, false)).is_err());
        }
        let page = "https://music.yandex.ru/track/42";
        assert_eq!(
            tauri::async_runtime::block_on(stream_for_page(page)),
            Err(NOT_SIGNED_IN)
        );
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AlbumHit {
    pub id: u64,
    pub title: String,
    pub url: String,
}

#[tauri::command]
pub async fn yandex_search(
    account: State<'_, YandexAccount>,
    query: String,
) -> Result<Vec<AlbumHit>, &'static str> {
    let _ = account;
    let query = query.trim().to_string();
    if query.is_empty() || query.chars().count() > 200 {
        return Err("Введите название альбома или исполнителя.");
    }
    let ym = YandexMusic::anonymous();
    let albums = ym.search_albums(&query).await.map_err(|_| NETWORK)?;
    Ok(albums
        .into_iter()
        .map(|a| AlbumHit {
            id: a.id,
            url: format!("https://music.yandex.ru/album/{}", a.id),
            title: a.title,
        })
        .collect())
}

fn parse_track_id(page: &str) -> Option<&str> {
    let path = page.strip_prefix("https://music.yandex.ru/")?;
    let valid = |s: &str| {
        !s.starts_with('0')
            && s.len() <= 20
            && !s.is_empty()
            && s.bytes().all(|b| b.is_ascii_digit())
    };
    let path = if let Some(rest) = path.strip_prefix("album/") {
        let (album, path) = rest.split_once('/')?;
        valid(album).then_some(path)?
    } else {
        path
    };
    path.strip_prefix("track/").filter(|id| valid(id))
}

fn full_source(stream: yandex_music_dl::StreamUrl) -> Result<String, &'static str> {
    if stream.preview {
        return Err(PREVIEW);
    }
    let url = reqwest::Url::parse(&stream.url).map_err(|_| NOT_FOUND)?;
    if crate::catalog::media_host(&url) != Some(crate::catalog::Provider::Yandex) {
        return Err(NOT_FOUND);
    }
    Ok(stream.url)
}

pub(crate) async fn stream_for_page(page: &str) -> Result<String, &'static str> {
    let id = parse_track_id(page).ok_or(NOT_FOUND)?;
    let (_, ym) = client_from_vault()?.ok_or(NOT_SIGNED_IN)?;
    let stream = tokio::time::timeout(std::time::Duration::from_secs(15), ym.stream_url(id))
        .await
        .map_err(|_| NETWORK)?
        .map_err(|error| match error {
            yandex_music_dl::Error::Http(_) => NETWORK,
            yandex_music_dl::Error::Status { status, .. } if status.as_u16() == 401 => {
                "Сеанс Яндекс Музыки истёк. Войдите заново."
            }
            yandex_music_dl::Error::Status { status, .. } if status.as_u16() == 403 => {
                "Яндекс Музыка ограничила доступ к записи."
            }
            _ => NOT_FOUND,
        })?;
    full_source(stream)
}
