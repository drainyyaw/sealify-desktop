use super::*;
use serde_json::json;

#[test]
fn search_catalogue_uses_the_query_script() {
    assert_eq!(providers::search_country("КИНО — Группа крови"), "ru");
    assert_eq!(providers::search_country("Ё"), "ru");
    assert_eq!(providers::search_country("MACAN - Кино"), "ru");
    assert_eq!(providers::search_country("The Weeknd"), "us");
}

#[test]
fn validate_public_pages_and_cdn_boundaries() {
    for page in [
        "https://hearthis.at/artist/track",
        "https://archive.org/details/set/1%20Track.mp3",
        "https://ccmixter.org/files/dj/102",
        "https://www.jamendo.com/track/123",
        "https://openverse.org/audio/1367cfd2-e273-4c56-85bc-470f7bfc4183",
        "https://audiomack.com/bleood/song/2k-tip",
        "https://audius.co/name/track",
        "https://music.apple.com/us/album/name/12?i=2",
        "https://open.spotify.com/track/11dFghVXANMlKmJXsNCbNl",
        "https://www.deezer.com/album/1134317221",
        "https://www.youtube.com/watch?v=X0123456789",
    ] {
        assert!(valid_page(page), "{page}");
    }
    for page in [
        "https://user@hearthis.at/artist/track",
        "https://archive.org/details/x/../x/a.mp3",
        "https://archive.org/details/set/a%2Fb.mp3",
        "https://hearthis.at/artist/track?s=value",
        "https://audiomack.com/bleood/song/2k-tip/more",
        "https://ccmixter.org/files/a/0?redirect=test",
        "https://localhost/test/123",
        "https://music.apple.com/us/album/name/12?i=3&x=4",
        "https://www.youtube.com/watch?v=X0123456789&x=4",
        "https://open.spotify.com/track/invalid",
    ] {
        assert!(!valid_page(page), "{page}");
    }
    for url in [
        "https://stream73.hearthis.at.evil.org/a",
        "https://my.hearthis.at/x",
        "http://archive.org/download/id/song.mp3",
        "https://user@ccmixter.org/content/a.mp3",
        "https://127.0.0.1/",
        "https://evil.org/track.mp3",
    ] {
        assert!(media_host(&Url::parse(url).unwrap()).is_none());
    }
}

#[test]
fn hearthis_stream_and_download_are_separate_and_private_to_rust() {
    let mut raw = json!({"title":"Music","user":{"username":"Artist"},"duration":"101","permalink_url":"https://hearthis.at/artist/track/","stream_url":"https://hearthis.app/artist/track/listen/?s=temporary", "download_url":"https://hearthis.app/artist/track/download/","download_filename":"track.mp3","downloadable":"0"});
    raw["playback_count"] = json!("4802");
    let row = providers::hearthis(&raw).unwrap();
    assert_eq!(row.plays, Some(4802));
    assert_eq!(row.duration_ms, Some(101000));
    assert!(!row.catalog.downloadable && row.download.is_none());
    raw["downloadable"] = json!("1");
    let row = providers::hearthis(&raw).unwrap();
    assert!(row.catalog.downloadable && row.download != row.stream);
    let encoded = serde_json::to_string(&row).unwrap();
    assert!(!encoded.contains("hearthis.app") && !encoded.contains("temporary"));
    raw["stream_url"] = json!("https://example.org/music.mp3");
    assert!(providers::hearthis(&raw).is_none());
}

#[test]
fn offline_substitution_requires_permission_and_matching_duration() {
    tauri::async_runtime::block_on(async {
        let client = SearchClient::default();
        let catalog = Catalog::default();
        let page = "https://hearthis.at/artist/track";
        let mut raw = json!({"title":"Music","user":{"username":"Artist"},"duration":"101","permalink_url":page,"stream_url":"https://hearthis.app/artist/track/listen/", "download_url":"https://hearthis.app/artist/track/download/","download_filename":"track.mp3","downloadable":"0"});
        catalog.remember(&[providers::hearthis(&raw).unwrap()]);
        assert!(
            catalog
                .permitted_copy(&client, page, Some(101000))
                .await
                .is_err()
        );
        raw["downloadable"] = json!("1");
        catalog.remember(&[providers::hearthis(&raw).unwrap()]);
        for duration in [None, Some(0), Some(30000), Some(102501)] {
            assert!(
                catalog
                    .permitted_copy(&client, page, duration)
                    .await
                    .is_err()
            );
        }
        for invalid in [
            "https://soundcloud.com/demo/song",
            "https://archive.org/download/demo/01.mp3",
            "https://example.org/music.mp3",
        ] {
            assert!(
                catalog
                    .permitted_copy(&client, invalid, Some(101000))
                    .await
                    .is_err()
            );
        }
        let (url, record) = catalog
            .permitted_copy(&client, page, Some(101022))
            .await
            .unwrap();
        assert_eq!(url, "https://hearthis.app/artist/track/download/");
        assert_eq!(record.url, page);
    });
}

#[test]
fn archive_files_have_independent_keys_and_require_a_license() {
    let mut d = json!({"metadata":{"mediatype":"audio","identifier":"demo","creator":"Artist"},"files":[{"name":"1 First.mp3","length":"1:27"},{"name":"Second.mp3","length":"147.5"},{"name":"private.mp3","private":"true"},{"name":"../bad.mp3"}]});
    assert!(providers::archive(&d, "demo").is_empty());
    d["metadata"]["licenseurl"] = json!("http://creativecommons.org/licenses/by/4.0/");
    d["metadata"]["title"] = json!("Fallback title");
    d["files"][0]["album"] = json!("Tagged title");
    let rows = providers::archive(&d, "demo");
    assert_eq!(rows.len(), 2);
    assert_ne!(rows[0].url, rows[1].url);
    assert_eq!(rows[0].album_title.as_deref(), Some("Tagged title"));
    assert_eq!(rows[1].album_title.as_deref(), Some("Fallback title"));
    assert_eq!(rows[0].duration_ms, Some(87000));
    assert_eq!(rows[1].duration_ms, Some(147500));
    assert_eq!(
        rows[0].stream.as_deref(),
        Some("https://archive.org/download/demo/1%20First.mp3")
    );
    d["metadata"]["access-restricted-item"] = json!(true);
    assert!(providers::archive(&d, "demo").is_empty());
}

#[test]
fn gated_and_preview_sources_are_not_native_downloads() {
    let mut audius = json!({"id":"abcd","user":{"name":"Artist"},"title":"Song","permalink":"/a/song","is_streamable":true,"is_stream_gated":true});
    assert!(providers::audius(&audius).is_none());
    audius["is_stream_gated"] = json!(false);
    audius["play_count"] = json!(128007);
    let row = providers::audius(&audius).unwrap();
    assert_eq!(row.plays, Some(128007));
    assert!(row.stream.is_some() && row.download.is_none());
    let jamendo = json!({"id":"123","name":"Title","artist_name":"Artist","audio":"https://prod-1.storage.jamendo.com/?trackid=123&format=mp32"});
    assert!(providers::jamendo(&jamendo).unwrap().download.is_none());
    let mut open = json!({"id":"1367cfd2-e273-4c56-85bc-470f7bfc4183","title":"Title","creator":"Artist","source":"freesound","filetype":"mp3","url":"https://cdn.freesound.org/previews/a.mp3","license_url":"https://creativecommons.org/licenses/by/3.0/"});
    assert!(providers::openverse(&open).is_none());
    open["source"] = json!("jamendo");
    open["url"] = jamendo["audio"].clone();
    assert!(providers::openverse(&open).unwrap().stream.is_some());
}

#[test]
#[ignore = "public catalogue requests, no playback"]
fn live_catalogs() {
    tauri::async_runtime::block_on(async {
        let catalog = Catalog::default();
        let client = SearchClient::default();
        for (service, query, page) in [
            (Provider::Hearthis, "trap", None),
            (Provider::Archive, "trap", None),
            (Provider::Ccmixter, "trap", None),
            (Provider::Apple, "bleood", None),
            (Provider::Deezer, "bleood cryn innis coupe", None),
            (
                Provider::Apple,
                "",
                Some("https://music.apple.com/ru/album/kill-your-idols/6826454370"),
            ),
            (
                Provider::Audiomack,
                "",
                Some("https://audiomack.com/bleood/song/2k-tip"),
            ),
        ] {
            let response = catalog.fetch(&client, service, query, page).await;
            println!(
                "{service:?}: {:?}",
                response
                    .as_ref()
                    .map(|r| (r.len(), r.first().map(|x| x.title.as_str())))
            );
            if matches!(
                service,
                Provider::Hearthis | Provider::Archive | Provider::Audiomack
            ) {
                assert!(!response.unwrap().is_empty());
            }
        }
    });
}
