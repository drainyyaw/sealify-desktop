use super::{run_desktop, run_with_profile, until};
use std::{fs, path::Path};
use tauri::Manager;

fn seed(dir: &Path) {
    let items = serde_json::json!([
        {"kind":"artist","name":"Море","handle":"sea"},
        {"kind":"album","artist":"Море","title":"Берег","page":"https://music.yandex.ru/album/42","date":"2024"}
    ]);
    fs::write(dir.join("catalog-favorites.json"), items.to_string()).unwrap();
}

#[test]
#[ignore = "live Yandex release, isolated WebView2 profile, no playback"]
fn desktop_album_playlist() {
    run_desktop(|window, id, _| async move {
        let root = window
            .path()
            .app_local_data_dir()
            .map_err(|e| e.to_string())?;
        assert!(root.ends_with(&id) && id.starts_with("app.sealify.test-"));
        until(
            &window,
            "one('main[aria-busy=false]') && click(one('header .search'))",
        )
        .await?;
        until(&window, "input && (input.value='https://music.yandex.ru/album/38330630',input.dispatchEvent(new Event('input',{bubbles:true})),true)").await?;
        until(&window, "click(one('.publication .albumPlaylist:enabled'))").await?;
        until(
            &window,
            "one('.albumSaved') && click(one('.publication .albumPlaylist.saved'))",
        )
        .await?;
        until(&window, "one('.personal .listStats')?.dataset.count==='7' && click(one('.playlistActions [aria-pressed=false]'))").await?;
        until(
            &window,
            "one('header .pins [aria-selected=true]') && !one('footer')",
        )
        .await?;
        let data: serde_json::Value =
            serde_json::from_slice(&fs::read(root.join("shelves.json")).unwrap()).unwrap();
        assert_eq!(data["personal"].as_array().unwrap().len(), 1);
        assert_eq!(
            data["personal"][0]["albumPage"],
            "https://music.yandex.ru/album/38330630"
        );
        assert_eq!(data["personal"][0]["tracks"].as_array().unwrap().len(), 7);
        assert!(!root.join("catalog-favorites.json").exists());
        window.reload().map_err(|e| e.to_string())?;
        until(
            &window,
            "one('.hero') && one('main[aria-busy=false]') && click(one('header [data-pin]'))",
        )
        .await?;
        until(
            &window,
            "document.querySelectorAll('.personal .track').length===7 && !one('footer')",
        )
        .await?;
        Ok(())
    });
}

#[test]
#[ignore = "isolated WebView2 profile: old artist and album bookmarks stay out of liked tracks"]
fn desktop_track_favorites() {
    run_with_profile(false, seed, |window, id, _| async move {
        let root = window
            .path()
            .app_local_data_dir()
            .map_err(|e| e.to_string())?;
        assert!(root.ends_with(&id) && id.starts_with("app.sealify.test-"));
        let legacy = root.join("catalog-favorites.json");
        let original = fs::read(&legacy).unwrap();
        for reload in [false, true] {
            until(
                &window,
                "one('main[aria-busy=false]') && click(one('nav button:nth-child(2)'))",
            )
            .await?;
            until(&window, "click(one('#library-playlists'))").await?;
            until(&window, "click(one('#library-favorites'))").await?;
            until(&window, "one('.collectionHeading .count')?.textContent==='0' && one('#library-content .empty h2')?.textContent==='Здесь будут любимые треки' && !one('[aria-label=\"Разделы избранного\"],.catalogHeart,.favoriteIndex')").await?;
            assert_eq!(fs::read(&legacy).unwrap(), original);
            if !reload {
                window
                    .eval("location.reload()")
                    .map_err(|e| e.to_string())?;
                until(&window, "one('.hero')").await?;
            }
        }
        Ok(())
    });
}
