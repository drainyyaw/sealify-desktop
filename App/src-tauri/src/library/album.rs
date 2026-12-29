use crate::{catalog, soundcloud::sets::set_path};

pub(super) fn album_art(url: &str) -> bool {
    catalog::artwork(url)
        || (url.len() <= 2048
            && url.starts_with("https://yt3.googleusercontent.com/")
            && !url.contains(['?', '#', '\\'])
            && reqwest::Url::parse(url).is_ok_and(|u| u.as_str() == url))
}

pub(super) fn album_page(page: &str) -> bool {
    use catalog::Provider::*;
    match catalog::provider(page) {
        Some(Yandex | Deezer | Apple | Audiomack) => {
            page.contains("/album/") && !page.contains("/track/") && !page.contains('?')
        }
        Some(Ytmusic) => page.contains("/playlist?list=OLAK5uy_"),
        Some(Archive) => true,
        None => {
            set_path(page).is_some()
                || page.strip_prefix("apple:").is_some_and(|id| {
                    !id.is_empty() && id.len() <= 20 && id.bytes().all(|b| b.is_ascii_digit())
                })
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn album_references_match_catalog_sources() {
        for page in [
            "https://music.youtube.com/playlist?list=OLAK5uy_A123",
            "https://music.apple.com/us/album/test/123",
            "https://www.deezer.com/album/123",
            "https://soundcloud.com/sea/sets/waves",
            "https://archive.org/details/waves/sea.mp3",
            "https://audiomack.com/sea/album/waves",
            "apple:123",
        ] {
            assert!(album_page(page), "{page}");
        }
        assert!(album_art("https://yt3.googleusercontent.com/cover"));
        assert!(!album_art(
            "https://yt3.googleusercontent.com.example/cover"
        ));
        assert!(!album_art("file:///cover.png"));
        assert!(!album_page("apple:"));
        assert!(!album_page("apple:12x"));
        assert!(!album_page("https://music.yandex.ru/album/12/track/1"));
        assert!(!album_page("https://music.apple.com/us/album/test/123?i=3"));
        assert!(!album_page(
            "https://music.youtube.com/playlist?list=PL1234567890"
        ));
    }
}
