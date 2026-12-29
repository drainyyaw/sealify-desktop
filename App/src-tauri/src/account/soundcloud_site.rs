use tauri::{
    Manager, Url, WebviewUrl, WebviewWindow, WebviewWindowBuilder, webview::NewWindowResponse,
};

const SITE: &str = "soundcloud-site";
const PROVIDER: &str = "soundcloud-provider";
const SIGN_IN: &str = "https://soundcloud.com/signin?redirect_url=/you/library";
const ERROR: &str = "Не удалось открыть окно SoundCloud. Попробуйте «SoundCloud в браузере».";

fn trusted_host(url: &Url) -> Option<&str> {
    if url.scheme() != "https"
        || url.port().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return None;
    }
    url.host_str()
}

fn site_url(url: &Url) -> bool {
    matches!(
        trusted_host(url),
        Some("soundcloud.com" | "secure.soundcloud.com")
    )
}

fn provider_url(url: &Url) -> bool {
    url.as_str() == "about:blank"
        || site_url(url)
        || matches!(
            trusted_host(url),
            Some(
                "accounts.google.com"
                    | "appleid.apple.com"
                    | "account.apple.com"
                    | "www.facebook.com"
                    | "m.facebook.com"
            )
        )
}

fn track_page(page: &str) -> Result<Url, &'static str> {
    if page.len() > 1024 || !crate::soundcloud::track_link(page).is_some_and(|(url, _)| url == page)
    {
        return Err("Неверная ссылка на трек SoundCloud.");
    }
    page.parse().map_err(|_| ERROR)
}

#[tauri::command]
pub async fn soundcloud_site(
    window: WebviewWindow,
    track: Option<String>,
) -> Result<(), &'static str> {
    if window.label() != "main" {
        return Err(ERROR);
    }
    let track = track.as_deref().map(track_page).transpose()?;
    let app = window.app_handle().clone();
    if let Some(open) = app
        .get_webview_window(PROVIDER)
        .or_else(|| app.get_webview_window(SITE))
    {
        if let Some(url) = track {
            if open.label() != SITE {
                return Err("Завершите вход в SoundCloud и снова откройте трек.");
            }
            open.navigate(url).map_err(|_| ERROR)?;
        }
        open.unminimize().map_err(|_| ERROR)?;
        return open.set_focus().map_err(|_| ERROR);
    }

    let profile = app
        .path()
        .app_local_data_dir()
        .map_err(|_| ERROR)?
        .join("SoundCloudSite");
    let page = match track {
        Some(url) => url,
        None if profile.is_dir() => "https://soundcloud.com/you/library"
            .parse()
            .map_err(|_| ERROR)?,
        None => SIGN_IN.parse().map_err(|_| ERROR)?,
    };
    WebviewWindowBuilder::new(&window, SITE, WebviewUrl::External(page))
        .parent(&window)
        .map_err(|_| ERROR)?
        .title("SoundCloud · soundcloud.com")
        .inner_size(1120.0, 780.0)
        .prevent_overflow()
        .center()
        .visible(!cfg!(test))
        .focused(!cfg!(test))
        .data_directory(profile)
        .devtools(false)
        .on_download(|_, _| false)
        .on_navigation(site_url)
        .on_new_window(move |url, features| {
            if !provider_url(&url) {
                return NewWindowResponse::Deny;
            }
            let Some(owner) = app.get_webview_window(SITE) else {
                return NewWindowResponse::Deny;
            };
            let popup = WebviewWindowBuilder::new(
                &app,
                PROVIDER,
                WebviewUrl::External("about:blank".parse().unwrap()),
            )
            .window_features(features)
            .title("Вход в SoundCloud")
            .inner_size(560.0, 720.0)
            .prevent_overflow()
            .center()
            .visible(!cfg!(test))
            .focused(!cfg!(test))
            .devtools(false)
            .on_navigation(provider_url)
            .on_download(|_, _| false)
            .on_new_window(|_, _| NewWindowResponse::Deny)
            .parent(&owner)
            .and_then(|builder| builder.build());
            match popup {
                Ok(window) => NewWindowResponse::Create { window },
                Err(_) => NewWindowResponse::Deny,
            }
        })
        .build()
        .map(|_| ())
        .map_err(|_| ERROR)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn track_handoff_only_takes_canonical_permalinks() {
        let page = "https://soundcloud.com/band/title";
        assert_eq!(track_page(page).unwrap().as_str(), page);
        for invalid in [
            "https://soundcloud.com/you/library",
            "https://soundcloud.com/band/title?key=x",
            "https://other.example/band/title",
            "https://soundcloud.com/band/title/extra",
            "/band/title",
        ] {
            assert!(track_page(invalid).is_err());
        }
    }

    #[test]
    fn only_official_pages_and_provider_popups() {
        for page in [
            SIGN_IN,
            "https://soundcloud.com/you/library",
            "https://secure.soundcloud.com/web-auth",
        ] {
            assert!(site_url(&page.parse().unwrap()));
        }
        for page in [
            "about:blank",
            "https://accounts.google.com/",
            "https://appleid.apple.com/",
            "https://www.facebook.com/",
        ] {
            let url = page.parse().unwrap();
            assert!(!site_url(&url));
            assert!(provider_url(&url));
        }
        for page in [
            "http://soundcloud.com/",
            "https://soundcloud.com:444/",
            "https://soundcloud.com.example.org/",
            "https://example.org@soundcloud.com/",
            "https://tauri.localhost/",
            "file:///index.html",
            "javascript:void(0)",
        ] {
            assert!(!provider_url(&page.parse().unwrap()));
        }
    }
}
