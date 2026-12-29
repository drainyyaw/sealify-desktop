use super::{open_settings, remove_test_profile, run_profile, run_with_profile, until};
use serde_json::json;
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};
use tauri::Manager;

#[test]
#[ignore = "isolated WebView2: shared uploader, artist labels and unchanged stored entries"]
fn desktop_recommendation_uploads() {
    fn fixture(profile: &Path) {
        let uploads: Vec<_> = [
            "YUNG MOJO - SHOUT OUT",
            "SEMATARY - COP KILLER MIX FOR LIMP PUMPO 2HR QUARANTINE RAVE",
            "nefudrr — Cloud",
            "Song - (Instrumental)",
        ]
        .into_iter()
        .enumerate()
        .map(|(i, title)| {
            json!({"rss":true,"track":{
                "artist":"t*t", "title":title,"durationMs":181000,
                "url":format!("https://soundcloud.com/shared-uploads/recording-{i}")
            }})
        })
        .collect();
        let shelf = json!({"personal":[{"key":"personal:demo","title":"Подписи","tracks":uploads}],
            "pins":[],"mine":[],"builtin":[]});
        fs::write(profile.join("shelves.json"), shelf.to_string()).unwrap();
    }
    run_with_profile(false, fixture, |window, _, _| async move {
        let root = window
            .path()
            .app_local_data_dir()
            .map_err(|e| e.to_string())?;
        let path = root.join("shelves.json");
        let before = fs::read(&path).unwrap();
        until(&window, "click(one('nav button:nth-child(2)'))").await?;
        until(&window, "click(one('#library-playlists'))").await?;
        until(&window, "click(one('[data-group=mine] .list'))").await?;
        until(&window, "Array.from(document.querySelectorAll('.personal .artistLink'),e=>e.textContent).join('|')==='YUNG MOJO|SEMATARY|nefudrr 💩|t*t'").await?;
        until(&window, "Array.from(document.querySelectorAll('.personal .trackName'),e=>e.title).join('|')==='SHOUT OUT|COP KILLER MIX FOR LIMP PUMPO 2HR QUARANTINE RAVE|Cloud|Song - (Instrumental)' && !one('footer')").await?;
        open_settings(&window, "recommendations").await?;
        until(
            &window,
            "one('[aria-label=\"Исключать перезаливы\"]:enabled')?.ariaChecked==='false'",
        )
        .await?;
        if before != fs::read(&path).unwrap() {
            return Err("Stored uploads changed".into());
        }
        println!(
            "WebView2: four saved uploads, distinct artists, emoji, version preserved; playlist unchanged"
        );
        Ok(())
    });
}

fn prepare(profile: &Path) {
    let wav = crate::imports::tests::silence(36);
    for (n, title, frequency, period) in [
        (1, "Исходный", 130., 24000),
        (2, "Ритм", 132., 24000),
        (3, "Контраст", 6200., 16000),
    ] {
        let path = profile.join("Imports").join(format!("{n:064x}"));
        fs::create_dir_all(&path).unwrap();
        let mut bytes = wav.clone();
        for (i, sample) in bytes[44..].as_chunks_mut::<2>().0.iter_mut().enumerate() {
            let gain = if i % period < 2400 { 7200. } else { 1900. };
            let phase = i as f64 * std::f64::consts::TAU / 48000.;
            let wave = if n == 3 {
                (phase * frequency).sin()
            } else {
                (phase * frequency).sin()
                    + (phase * 262.).sin()
                    + (phase * 330.).sin()
                    + (phase * 392.).sin()
            };
            sample.copy_from_slice(&((wave * gain) as i16).to_le_bytes());
        }
        fs::write(path.join("audio.wav"), bytes).unwrap();
        let info = json!({"title":title,"format":"wav","artist":format!("Band {n}"),
            "durationMs":36000,"added":n});
        fs::write(path.join("info.json"), info.to_string()).unwrap();
    }
    let shelf = json!({"personal":[{"key":"personal:demo","title":"Тест",
        "tracks":[{"local":format!("{:064x}",1)}]}],"pins":[],"mine":[],"builtin":[]});
    fs::write(profile.join("shelves.json"), shelf.to_string()).unwrap();
}

#[test]
#[ignore = "isolated profile: real WAV features, match reasons and saved mode"]
fn desktop_recommendation_audio() {
    run_with_profile(false, prepare, |window, _, _| async move {
        let root = window
            .path()
            .app_local_data_dir()
            .map_err(|e| e.to_string())?;
        let shelf = fs::read(root.join("shelves.json")).unwrap();
        until(&window, "click(one('nav button:nth-child(2)'))").await?;
        until(&window, "click(one('#library-playlists'))").await?;
        until(&window, "click(one('[data-group=mine] .list'))").await?;
        until(&window, "one('.personal .trackName')?.title==='Исходный' && click(one('.discoveryMode button:nth-child(2)'))").await?;
        let start = std::time::Instant::now();
        until(&window, "click(one('.discovery .more button'))").await?;
        until(&window, "one('.pick .text strong')?.textContent==='Ритм' && !one('footer') && click(one('.pick .why'))").await?;
        until(&window, "one('.whyPanel:popover-open')").await?;
        let (send, mut recv) = tokio::sync::mpsc::unbounded_channel();
        window
            .eval_with_callback(
                "document.querySelector('.whyPanel:popover-open').textContent",
                move |text| {
                    let _ = send.send(text);
                },
            )
            .map_err(|e| e.to_string())?;
        let reasons = recv.recv().await.unwrap();
        for expected in [
            "120 и 120 BPM",
            "баланс баса",
            "близкий тембр",
            "тональности: C (8B) и C (8B)",
            "басовые ноты",
        ] {
            if !reasons.contains(expected) {
                return Err(format!("Missing {expected}: {reasons}"));
            }
        }
        println!(
            "Three WAVs, including UI and match reasons: {:?}",
            start.elapsed()
        );
        if fs::read(root.join("shelves.json")).unwrap() != shelf {
            return Err("Recommendation request changed the playlist".into());
        }
        window.reload().map_err(|e| e.to_string())?;
        until(
            &window,
            "one('.hero') && click(one('nav button:nth-child(2)'))",
        )
        .await?;
        until(&window, "click(one('#library-playlists'))").await?;
        until(&window, "click(one('[data-group=mine] .list'))").await?;
        until(&window, "one('.discoveryMode [aria-pressed=true]')?.textContent==='По звуку' && !one('footer,.pick')").await?;
        println!(
            "WAV: matched 120 BPM, timbre, C major (8B) and bass, restored mode; playlist unchanged"
        );
        Ok(())
    });
}

#[test]
#[ignore = "three independent player processes; isolated settings, feedback and reset"]
fn desktop_recommendation_restart() {
    const ENV: &str = "SEALIFY_TEST_DISCOVERY_PHASE";
    if let Ok(value) = env::var(ENV) {
        let (nonce, step) = value.split_once(':').unwrap();
        let step = step.parse::<u8>().unwrap();
        let first = step == 1;
        run_profile(
            false,
            |_| {},
            Some(nonce.parse().unwrap()),
            move |window, _, _| async move {
                open_settings(&window, "recommendations").await?;
                until(&window, "one('.master:enabled') && one('.recommendationSettings')?.textContent.includes('для лишней дрочки лирикофилам')").await?;
                if first {
                    until(
                        &window,
                        "click(one('[aria-label=\"Учитывать мои реакции\"]'))",
                    )
                    .await?;
                    until(&window, "click(one('[aria-label=\"Анализ текстов\"]'))").await?;
                }
                until(&window, "one('[aria-label=\"Учитывать мои реакции\"]')?.ariaChecked==='true' && one('[aria-label=\"Анализ текстов\"]')?.ariaChecked==='true'").await?;
                window.eval("{const s=document.querySelector('.scope select');s.value='personal:demo';s.dispatchEvent(new Event('change',{bubbles:true}));}").map_err(|e|e.to_string())?;
                if first {
                    window.eval("{const s=document.querySelector('.sliders input');s.value='76';s.dispatchEvent(new Event('change',{bubbles:true}));}").map_err(|e|e.to_string())?;
                    until(
                        &window,
                        "click(one('[aria-label=\"Исключать перезаливы\"]:enabled'))",
                    )
                    .await?;
                }
                until(
                    &window,
                    "one('[aria-label=\"Исключать перезаливы\"]')?.ariaChecked==='true'",
                )
                .await?;
                until(&window, "one('.sliders input')?.value==='76' && one('.scope select')?.value==='personal:demo'").await?;
                if first {
                    until(&window, "click(one('nav button:nth-child(2)'))").await?;
                    until(&window, "click(one('#library-playlists'))").await?;
                    until(&window, "click(one('[data-group=mine] .list'))").await?;
                    until(
                        &window,
                        "click(one('.personal .track [aria-label=\"Любимые в Sealify\"]'))",
                    )
                    .await?;
                    until(&window, "one('.personal .track .liked')").await?;
                    until(&window, "click(one('.discovery .more button'))").await?;
                    until(&window, "one('.pick .text strong')?.textContent==='Ритм' && click(one('.pick .why'))").await?;
                    until(&window, "click(one('.whyPanel:popover-open .dismiss'))").await?;
                    until(&window, "!one('.pick .text strong') || one('.pick .text strong').textContent!=='Ритм'").await?;
                    open_settings(&window, "recommendations").await?;
                    until(&window, "one('.forget button') && click(one('.master'))").await?;
                } else {
                    until(
                        &window,
                        "one('.master').ariaChecked==='false' && !one('footer')",
                    )
                    .await?;
                    if step == 2 {
                        until(&window, "click(one('.forget button'))").await?;
                        until(&window, "one('.forget button')?.textContent.includes('Удалить оценки') && click(one('.forget button'))").await?;
                    }
                    until(
                        &window,
                        "!one('.forget button') && click(one('nav button:nth-child(2)'))",
                    )
                    .await?;
                    until(&window, "click(one('#library-playlists'))").await?;
                    until(&window, "click(one('[data-group=mine] .list'))").await?;
                    until(
                        &window,
                        "one('.personal .track .liked') && !one('.discovery')",
                    )
                    .await?;
                }
                Ok(())
            },
        );
        return;
    }
    let nonce = getrandom::u64().unwrap();
    let profile = PathBuf::from(env::var_os("LOCALAPPDATA").unwrap())
        .join(format!("app.sealify.test-{nonce:x}"));
    fs::create_dir(&profile).unwrap();
    fs::write(profile.join("restart-test"), []).unwrap();
    prepare(&profile);
    let history = json!({"volume":0,"resumeVolume":37,"recentLimit":12,"recent":[{"local":format!("{:064x}",3)}]});
    fs::write(profile.join("listening.json"), history.to_string()).unwrap();
    let mut snapshots = Vec::new();
    let success = (1..=3).all(|step| {
        let ok = Command::new(env::current_exe().unwrap())
            .args([
                "--ignored",
                "--exact",
                "desktop_tests::recommendations::desktop_recommendation_restart",
                "--nocapture",
            ])
            .env(ENV, format!("{nonce}:{step}"))
            .status()
            .is_ok_and(|s| s.success());
        if ok {
            snapshots.push(fs::read(profile.join("recommendations.json")));
        }
        ok
    });
    let listening = fs::read(profile.join("listening.json"));
    remove_test_profile(&profile);
    assert!(success);
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&listening.unwrap()).unwrap(),
        history
    );
    for (index, saved) in snapshots.into_iter().enumerate() {
        let data: serde_json::Value = serde_json::from_slice(&saved.unwrap()).unwrap();
        assert_eq!(data["enabled"], false);
        assert_eq!(data["lists"]["personal:demo"]["sound"], 76);
        assert_eq!(data["lists"]["personal:demo"]["excludeReuploads"], true);
        assert_eq!(data["base"]["excludeReuploads"], false);
        assert_eq!(data["base"]["sound"], 90);
        let scores = data["feedback"].as_array().unwrap();
        if index == 0 {
            assert!(scores.contains(&json!([format!("song:local:{:064x}", 1), 8])));
            assert!(scores.contains(&json!([format!("no:personal:demo\nlocal:{:064x}", 2), -10])));
        } else {
            assert!(scores.is_empty());
        }
    }
    println!(
        "Restart: disabled master, scoped 76%, base 90%, +8 like, scoped rejection and reset; favorites, history and mute preserved"
    );
}
