use reqwest::{Client, RequestBuilder, StatusCode, header, redirect::Policy};
use serde::{Deserialize, de::DeserializeOwned};
use std::time::Duration;
use tauri::WebviewWindow;
use yandex_music_dl::YandexMusic;
use zeroize::Zeroizing;

const NETWORK: &str = "Нет ответа от Яндекс ID. Проверьте подключение.";
const INVALID: &str = "Не удалось подтвердить профиль Яндекс ID.";
const EXPIRED: &str = "Доступ к Яндекс ID истёк. Войдите заново.";
const MUSIC_AUTHORIZE: &str = "https://oauth.yandex.ru/authorize?response_type=token&client_id=23cabbbdc6cd418abb4b39c32c41195d";
type Result<T> = std::result::Result<T, &'static str>;

fn http() -> Result<Client> {
    Client::builder()
        .https_only(true)
        .redirect(Policy::none())
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(|_| NETWORK)
}

async fn json<T: DeserializeOwned>(request: RequestBuilder) -> Result<T> {
    let mut response = request.send().await.map_err(|_| NETWORK)?;
    match response.status() {
        StatusCode::OK => (),
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => return Err(EXPIRED),
        _ => return Err(INVALID),
    }
    let mut bytes = Zeroizing::new(Vec::new());
    while let Some(chunk) = response.chunk().await.map_err(|_| NETWORK)? {
        if bytes.len() + chunk.len() > 65536 {
            return Err(INVALID);
        }
        bytes.extend_from_slice(&chunk);
    }
    serde_json::from_slice(&bytes).map_err(|_| INVALID)
}

#[derive(Deserialize)]
struct Profile {
    client_id: String,
    login: String,
}

impl Profile {
    fn name(self, client: &str) -> Result<String> {
        let login = self.login.trim();
        if self.client_id != client || login.is_empty() || login.contains(char::is_control) {
            return Err(INVALID);
        }
        Ok(login.chars().take(100).collect())
    }
}

pub(super) async fn profile(client: &str, token: &str) -> Result<String> {
    if token.is_empty() || !token.bytes().all(|c| c.is_ascii_graphic()) {
        return Err(INVALID);
    }
    let mut auth = header::HeaderValue::from_str(&format!("OAuth {token}")).map_err(|_| INVALID)?;
    auth.set_sensitive(true);
    let request = http()?
        .get("https://login.yandex.ru/info?format=json")
        .header(header::AUTHORIZATION, auth);
    json::<Profile>(request).await?.name(client)
}

pub(super) async fn login_music(window: &WebviewWindow) -> Result<(String, Zeroizing<String>)> {
    let token = super::browser_watch::capture(
        window,
        MUSIC_AUTHORIZE,
        yandex_music_dl::extract_oauth_token,
    )
    .await?;
    let ym = YandexMusic::with_token(token.as_str().to_string());
    let name = ym.check_token().await.map_err(|_| EXPIRED)?;
    Ok((name, token))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn profile_is_bound_to_its_client() {
        let profile = || Profile {
            client_id: "app".into(),
            login: " name ".into(),
        };
        assert_eq!(profile().name("app").unwrap(), "name");
        assert!(profile().name("other").is_err());
    }
}
