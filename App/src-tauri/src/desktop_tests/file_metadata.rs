use super::{run_desktop, run_with_profile, until, until_within};
use sha2::{Digest, Sha256};
use std::{collections::BTreeSet, fs, path::Path};
use tauri::Manager;

fn content_id(path: impl AsRef<Path>) -> String {
    Sha256::digest(fs::read(path).unwrap())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn hashes(folder: &Path) -> BTreeSet<String> {
    fs::read_dir(folder)
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|s| s.eq_ignore_ascii_case("mp3")))
        .map(content_id)
        .collect()
}

#[test]
#[ignore = "opt-in folder of 10 tagged MP3s, isolated WebView2 profile"]
fn desktop_file_metadata() {
    let folder =
        std::env::var_os("SEALIFY_METADATA_SAMPLES").expect("set SEALIFY_METADATA_SAMPLES");
    let before = hashes(Path::new(&folder));
    assert_eq!(before.len(), 10);
    run_with_profile(
        false,
        |root| {
            let mut prefs =
                serde_json::to_value(crate::preferences::Preferences::default()).unwrap();
            prefs["disableFileMatching"] = true.into();
            fs::write(root.join("preferences.json"), prefs.to_string()).unwrap();
        },
        move |window, id, _| async move {
            let root = window
                .path()
                .app_local_data_dir()
                .map_err(|e| e.to_string())?;
            assert!(root.ends_with(&id) && !root.join("Imports").exists());
            *window
                .state::<crate::imports::Imports>()
                .selection
                .lock()
                .unwrap() = Some(vec![folder.clone().into()]);
            until(&window, "click(one('nav button:nth-child(2)'))").await?;
            until(&window, "click(one('#library-import'))").await?;
            until(&window, "click(one('[data-import=folder]'))").await?;
            until(&window, "one('.importList img')?.naturalWidth>=256 && one('.importList img').naturalHeight===one('.importList img').naturalWidth && one('.importList small').innerText.includes('10')").await?;
            let shelves = fs::read(root.join("shelves.json")).unwrap();
            let data: serde_json::Value = serde_json::from_slice(&shelves).unwrap();
            let list = &data["personal"][0];
            assert_eq!(
                list["title"],
                Path::new(&folder).file_name().unwrap().to_str().unwrap()
            );
            let ids: BTreeSet<_> = list["tracks"]
                .as_array()
                .unwrap()
                .iter()
                .map(|row| row["local"].as_str().unwrap().to_owned())
                .collect();
            assert_eq!(ids, before);
            let cover = data["details"][list["key"].as_str().unwrap()]["cover"]
                .as_str()
                .unwrap();
            assert!(cover.starts_with("data:image/webp;base64,"));
            println!(
                "Auto playlist: {} · {} IDs · square WebP {} chars",
                list["title"],
                ids.len(),
                cover.len()
            );
            until(&window,"one('.importPanel .status')?.innerText.includes('Добавлено: 10') && click(one('.importPanel .status .minor'))").await?;
            let indexed = "document.querySelectorAll('.track .artistLink [data-logo-source=youtube]').length===10 && one('.refreshFiles:enabled')";
            until(&window, indexed).await?;
            for (title, artist, code) in [
                ("Guillotina (Instrumental)", "Ridiculon", "3ci8NwTQnMY"),
                ("Rush Hour", "Pascal Michael Stiefel", "OXBcBugpHZg"),
                ("Bedroom Community (Karaoke)", "Glass Beach", "wrMHyGZ8Sto"),
                (
                    "Im Gyeong-eop's Theme (Second Half)",
                    "Канал: Fortunato",
                    "bd-yXNEnJwI",
                ),
                ("Canto X Battle Theme C", "Канал: Lunartique", "_GzqzHEV5ek"),
                ("From a Place of Love", "Mili", "xyx8DMlUAQ4"),
                ("Tanc a Lelek", "Turjan Aylahn", "EKRkAEjjhpE"),
                ("Waltz", "Sandi", "W-t1TKGjL4Y"),
                ("Чёрный бумер", "Серёга", "raZhOpHybOU"),
                (
                    "The Man Who Sold the World (2010 Remaster)",
                    "Midge Ure",
                    "mXHKjFKBC0g",
                ),
            ] {
                let quoted = serde_json::to_string(title).unwrap();
                until(&window,&format!("click([...document.querySelectorAll('.trackName')].find(el=>el.title==={quoted}))")).await?;
                until(
                    &window,
                    "one('.trackPage .cover img')?.complete && one('.fileDetails')",
                )
                .await?;
                let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
                window.eval_with_callback("(() => {const one=s=>document.querySelector('.trackPage '+s),img=one('.cover img');return [one('h1').textContent,one('.artistName').textContent,one('.origin')?.title,img.naturalWidth,img.src.slice(0,30),one('.fileTags')?.textContent.slice(0,240)];})()",move |s|{let _=tx.send(s);}).unwrap();
                println!("Card: {}", rx.recv().await.unwrap());
                until(&window,&format!("one('.recording h1')?.textContent.trim()==={quoted} && one('.recording .artistName')?.textContent.trim()==='{artist}' && one('.fileDetails .origin')?.title.endsWith('{code}') && one('.recording .cover img')?.naturalWidth>=480 && one('.recording .cover img').src.startsWith('data:image/png') && one('.fileTags')?.textContent.includes('{code}') && !one('footer')")).await?;
                if artist == "Ridiculon" {
                    until(&window,"one('.information').textContent.includes('Трек 34') && one('.channel').textContent.includes('VideoGameGut5') && one('.fileSound .dynamics') && click(one('.discovery .more button'))").await?;
                    until_within(
                        &window,
                        "one('.pick') && !one('.discovery .spin')",
                        std::time::Duration::from_secs(55),
                    )
                    .await?;
                    if std::env::var_os("SEALIFY_TEST_CATALOG").is_some() {
                        until(&window, "click(one('.findSimilar'))").await?;
                        until(&window,"one('.catalogRow') && one('.fileCatalog').textContent.includes('Похожий исполнитель по данным Deezer') && !one('footer')").await?;
                        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
                        window.eval_with_callback("Array.from(document.querySelectorAll('.catalogRow .text'),t=>t.innerText).slice(0,6)",move |s|{let _=tx.send(s);}).unwrap();
                        println!("Online results: {}", rx.recv().await.unwrap());
                    }
                }
                if artist == "Midge Ure" {
                    until(&window,"['If I Was','1985','2020','Chrysalis Records Limited'].every(t=>one('.information').textContent.includes(t))").await?;
                }
                println!("{artist} · {title} · YouTube {code} · embedded PNG");
                until(&window, "click(one('.goBack'))").await?;
                until(&window, indexed).await?;
            }
            let imports = root.join("Imports");
            for hash in &before {
                let dir = imports.join(hash);
                assert!(dir.join("info.json").is_file());
                assert_eq!(content_id(dir.join("audio.mp3")), *hash);
                fs::remove_file(dir.join(crate::imports::metadata::CACHE)).unwrap();
            }
            window.reload().map_err(|e| e.to_string())?;
            until(
                &window,
                "one('.hero') && click(one('nav button:nth-child(2)'))",
            )
            .await?;
            until(&window, "click(one('#library-playlists'))").await?;
            until(&window, "one('[data-group=mine] .art img')?.naturalWidth>=256 && click(one('[data-group=mine] .list'))").await?;
            until(&window, "document.querySelectorAll('.personal .track').length===10 && one('.personal .customCover')?.naturalWidth>=256 && !one('.libraryBar') && click(one('#library-playlists'))").await?;
            assert_eq!(shelves, fs::read(root.join("shelves.json")).unwrap());
            until(&window, "click(one('#library-tracks'))").await?;
            until(&window, indexed).await?;
            assert!(before.iter().all(|id| {
                imports
                    .join(id)
                    .join(crate::imports::metadata::CACHE)
                    .is_file()
            }));
            assert_eq!(before, hashes(Path::new(&folder)));
            println!(
                "All 10 content IDs, original hashes, managed copies and rebuilt caches verified after reload."
            );
            Ok(())
        },
    );
}

#[test]
#[ignore = "live public catalogue lookup, tagged MP3s, isolated profile and muted local playback"]
fn desktop_file_matches() {
    let folder =
        std::env::var_os("SEALIFY_METADATA_SAMPLES").expect("set SEALIFY_METADATA_SAMPLES");
    let before = hashes(Path::new(&folder));
    assert_eq!(before.len(), 10);
    run_desktop(move |window, id, _| async move {
        let root = window
            .path()
            .app_local_data_dir()
            .map_err(|e| e.to_string())?;
        if !root.ends_with(&id) || root.join("Imports").exists() {
            return Err("Expected a clean test profile".into());
        }
        *window
            .state::<crate::imports::Imports>()
            .selection
            .lock()
            .unwrap() = Some(vec![folder.clone().into()]);
        until(&window, "click(one('nav button:nth-child(2)'))").await?;
        until(&window, "click(one('#library-import'))").await?;
        until(&window, "click(one('[data-import=folder]'))").await?;
        until(
            &window,
            "one('.importList') && click(one('.importPanel .status .minor'))",
        )
        .await?;
        until_within(&window,"one('.refreshFiles:enabled') && document.querySelectorAll('.track').length===10 && !one('.matchingFiles')",std::time::Duration::from_secs(160)).await?;
        let mut covers = 0;
        let mut matched = 0;
        let mut profile_only = 0;
        for hash in &before {
            let dir = root.join("Imports").join(hash);
            if content_id(dir.join("audio.mp3")) != *hash {
                return Err("Changed imported audio".into());
            }
            let Ok(data) = fs::read(dir.join("file-links-v1.json")) else {
                continue;
            };
            let links: serde_json::Value =
                serde_json::from_slice(&data).map_err(|e| e.to_string())?;
            let rows = links["tracks"].as_array().ok_or("Invalid match cache")?;
            let Some(t) = rows.first() else {
                continue;
            };
            let artist_only = links["artistOnly"] == true;
            let cover = links["cover"].is_string();
            println!(
                "Linked: {} · {} · {} · artist only: {artist_only}, offline art: {cover}, pages: {:?}",
                t["artist"],
                t["title"],
                t["albumTitle"],
                rows.iter()
                    .map(|r| r["url"].as_str().unwrap_or_default())
                    .collect::<Vec<_>>()
            );
            if artist_only {
                profile_only += 1;
                continue;
            }
            matched += 1;
            if cover {
                covers += 1;
            }
        }
        println!("Summary: {matched} exact, {profile_only} profile-only, {covers} cached covers");
        if matched < 2 || covers < 2 {
            return Err("Expected at least two live recording and artwork matches".into());
        }
        let shelf = fs::read(root.join("shelves.json")).map_err(|e| e.to_string())?;
        window.reload().map_err(|e| e.to_string())?;
        until(
            &window,
            "one('.hero') && click(one('nav button:nth-child(2)'))",
        )
        .await?;
        until(&window, "click(one('#library-playlists'))").await?;
        until(&window, "click(one('[data-group=mine] .list'))").await?;
        until(&window,&format!("document.querySelectorAll('.personal .track .matchedArtist').length>={matched} && document.querySelectorAll('.personal .trackCover img[src^=\\\"data:image/webp\\\"]').length>={covers}")).await?;
        window
            .eval("window.dispatchEvent(new KeyboardEvent('keydown',{code:'KeyM'}))")
            .map_err(|e| e.to_string())?;
        until(&window,r#"click(one('.personal .trackCover img[src^="data:image/webp"]')?.closest('.track')?.querySelector('.matchedArtist'))"#).await?;
        until(&window,r#"one('.artistHero h1') && click(one('.artistFiles .trackCover img[src^="data:image/webp"]')?.closest('.trackPlay'))"#).await?;
        until(&window,"one('footer .artist:is(button)') && one('.volume')?.value==='0' && Number(clock?.value)>250 && !one('iframe') && (window.testFooter=one('footer'),window.testPosition=Number(clock.value),click(one('footer .song')))").await?;
        until(&window,"one('.matchedPage') && one('.recording .artistName:is(button)') && one('.recording .cover img').src.startsWith('data:image/webp') && click(one('.resetMatch'))").await?;
        until(&window,"one('.recording .cover img')?.src.startsWith('data:image/png') && !one('.matchedPage,iframe') && window.testFooter===one('footer') && Number(clock.value)>window.testPosition && one('.toggle').title==='Пауза'").await?;
        if shelf != fs::read(root.join("shelves.json")).map_err(|e| e.to_string())?
            || hashes(Path::new(&folder)) != before
        {
            return Err("Changed playlist or source audio".into());
        }
        println!(
            "Reload and live reset: cached layout, same local player and clock, unchanged audio and playlist."
        );
        Ok(())
    });
}
