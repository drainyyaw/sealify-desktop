use serde::Deserialize;
use std::time::Duration;
use tauri::AppHandle;

use super::extra::genius_page;
use crate::webview_fetch;

const LABEL: &str = "genius-lyrics";
const TIMEOUT: Duration = Duration::from_secs(12);

#[derive(Deserialize)]
pub struct Dom {
    pub url: String,
    pub title: String,
    pub text: String,
}

const EXTRACT: &str = r#"(() => {
    const meta = key => document.querySelector(`head meta[property='${key}']`)?.content ?? '';
    const text = el => {
        let out = '';
        el.childNodes.forEach(node => {
            if (node.nodeType === 3) out += node.nodeValue;
            else if (node.nodeName === 'BR') out += '\n';
            else out += text(node);
        });
        return out;
    };
    const parts = [...document.querySelectorAll("[data-lyrics-container='true']")].map(el => {
        const copy = el.cloneNode(true);
        copy.querySelectorAll("[data-exclude-from-selection],[hidden],script,style,button,aside,noscript,iframe,svg")
            .forEach(node => node.remove());
        return text(copy).trim();
    }).filter(Boolean);
    if (!parts.length || !meta('og:title')) return '';
    return JSON.stringify({ url: meta('og:url'), title: meta('og:title'), text: parts.join('\n\n') });
})()"#;

fn allowed(url: &reqwest::Url) -> bool {
    url.as_str() == "about:blank"
        || (url.scheme() == "https"
            && url.port().is_none()
            && url.username().is_empty()
            && url.password().is_none_or(|p| p.is_empty())
            && url.host_str() == Some("genius.com"))
}

pub async fn fetch(app: &AppHandle, page: &str) -> Result<Dom, &'static str> {
    if !genius_page(page) {
        return Err(super::INVALID);
    }
    let url = page.parse().map_err(|_| super::INVALID)?;
    let raw = webview_fetch::run(app, LABEL, url, allowed, EXTRACT, TIMEOUT).await?;
    serde_json::from_str::<Dom>(&raw).map_err(|_| super::INVALID)
}
