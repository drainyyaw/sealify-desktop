mod browser_watch;
pub mod soundcloud_site;
mod vault;
pub mod yandex;
mod yandex_login;
use crate::catalog;
use std::ptr::null;
use tauri::WebviewWindow;
use windows_sys::{
    Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
    core::w,
};

pub(crate) fn spotify_token() -> Option<String> {
    vault::spotify_token()
        .ok()
        .flatten()
        .map(|credential| credential.secret.as_str().to_string())
}

#[tauri::command]
pub fn spotify_set_token(token: Option<String>) -> Result<(), &'static str> {
    match token {
        Some(token) if !token.trim().is_empty() && token.len() <= 4096 => {
            vault::spotify_save_token(token.trim())
        }
        _ => vault::spotify_clear_token(),
    }
}

const YANDEX_PAGE: &str = "https://music.yandex.ru/";

const OPEN_ERROR: &str =
    "Не удалось открыть ссылку. Проверьте браузер по умолчанию в параметрах Windows.";

#[tauri::command]
pub fn open_account(window: WebviewWindow) -> Result<(), &'static str> {
    open(&window, YANDEX_PAGE)
}

fn public_page(url: &str) -> Result<&str, &'static str> {
    if !catalog::valid_page(url)
        && !crate::lyrics::genius_page(url)
        && !catalog::archive_collection(url)
        && !catalog::license(url)
        && url != catalog::PUBLIC_MARK
    {
        return Err("Неверная ссылка на трек или лицензию.");
    }
    Ok(url)
}

fn search_page(service: &str, query: &str) -> Result<String, &'static str> {
    let query = query.trim();
    if query.is_empty() || query.chars().count() > 200 {
        return Err("Введите название трека или исполнителя.");
    }
    let (base, key) = match service {
        "audiomack" => ("https://audiomack.com/search", "q"),
        "apple" => ("https://music.apple.com/us/search", "term"),
        "youtube" => ("https://www.youtube.com/results", "search_query"),
        "ytmusic" => ("https://music.youtube.com/search", "q"),
        "vk" => ("https://vk.ru/music", "q"),
        "yandex" => ("https://music.yandex.ru/search", "text"),
        "openverse" => ("https://openverse.org/search/audio/", "q"),
        "jamendo" => ("https://www.jamendo.com/search", "q"),
        "spotify" | "deezer" | "audius" => {
            let site = match service {
                "spotify" => "open.spotify.com",
                "deezer" => "www.deezer.com",
                _ => "audius.co",
            };
            let mut u =
                reqwest::Url::parse(&format!("https://{site}/search/")).map_err(|_| OPEN_ERROR)?;
            u.path_segments_mut()
                .map_err(|_| OPEN_ERROR)?
                .pop_if_empty()
                .push(query);
            return Ok(u.into());
        }
        _ => return Err("Неизвестный каталог."),
    };
    Ok(reqwest::Url::parse_with_params(base, [(key, query)])
        .map_err(|_| OPEN_ERROR)?
        .into())
}

#[tauri::command]
pub fn open_catalog_search(
    window: WebviewWindow,
    service: String,
    query: String,
) -> Result<(), &'static str> {
    open(&window, &search_page(&service, &query)?)
}

#[tauri::command]
pub fn open_track_page(window: WebviewWindow, url: String) -> Result<(), &'static str> {
    open(&window, public_page(&url)?)
}

pub(crate) fn open(window: &WebviewWindow, page: &str) -> Result<(), &'static str> {
    if window.label() != "main" {
        return Err(OPEN_ERROR);
    }
    let owner = window.hwnd().map_err(|_| OPEN_ERROR)?;
    let url: Vec<u16> = page.encode_utf16().chain([0]).collect();
    // SAFETY: the HTTPS URL is a validated NUL-terminated argument. Windows chooses
    // the browser registered by the user; no command line is constructed.
    let result = unsafe {
        ShellExecuteW(
            owner.0,
            w!("open"),
            url.as_ptr(),
            null(),
            null(),
            SW_SHOWNORMAL,
        )
    };
    if result as isize > 32 {
        Ok(())
    } else {
        Err(OPEN_ERROR)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn external_search_encodes_user_text() {
        let q = "https://example.com/?a=b&x=1";
        for service in [
            "spotify",
            "deezer",
            "apple",
            "youtube",
            "ytmusic",
            "vk",
            "yandex",
            "jamendo",
            "audiomack",
            "openverse",
            "audius",
        ] {
            let link = super::search_page(service, q).unwrap();
            let parsed = reqwest::Url::parse(&link).unwrap();
            assert_ne!(parsed.host_str(), Some("example.com"));
            assert!(parsed.query_pairs().count() <= 1);
        }
        assert!(super::search_page(q, "music").is_err());
    }
    #[test]
    fn browser_links_use_fixed_service_pages() {
        let url = reqwest::Url::parse(super::YANDEX_PAGE).unwrap();
        assert_eq!(url.scheme(), "https");
        assert_eq!(url.host_str(), Some("music.yandex.ru"));
        assert!(url.query().is_none() && url.fragment().is_none());
    }

    #[test]
    fn official_download_opens_only_the_public_track_page() {
        let track = "https://soundcloud.com/demo/music";
        assert_eq!(super::public_page(track), Ok(track));
        for invalid in [
            "https://soundcloud.com/you/library",
            "file:///demo/music",
            "https://example.com/demo/music",
            "/demo/music",
            "https://soundcloud.com/demo/music/s-private",
            "https://soundcloud.com/demo/music?tracking=123",
            "https://soundcloud.com/demo/music\0",
        ] {
            assert!(super::public_page(invalid).is_err());
        }
    }
}
