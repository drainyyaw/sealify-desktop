use super::{remove_test_profile, run_profile, until};
use sealify_core::{Action, Player};
use std::{env, fs, path::PathBuf, process::Command, sync::Mutex};
use tauri::{Manager, WebviewWindow};

const PHASE: &str = "SEALIFY_TEST_LISTENING_PHASE";

#[test]
#[ignore = "three separate WebView2 processes sharing a temporary profile and two silent WAVs"]
fn desktop_listening_restart() {
    if let Ok(value) = env::var(PHASE) {
        let (nonce, step) = value.split_once(':').unwrap();
        let nonce = nonce.parse::<u64>().unwrap();
        let step = step.parse::<u8>().unwrap();
        run_profile(
            false,
            |_| {},
            Some(nonce),
            move |window, _, _| exercise(window, step),
        );
        return;
    }

    let nonce = getrandom::u64().unwrap();
    let profile = PathBuf::from(env::var_os("LOCALAPPDATA").unwrap())
        .join(format!("app.sealify.test-{nonce:x}"));
    fs::create_dir(&profile).unwrap();
    fs::write(profile.join("restart-test"), []).unwrap();
    let success = (1..=3).all(|step| {
        Command::new(env::current_exe().unwrap())
            .args([
                "--ignored",
                "--exact",
                "desktop_tests::listening::desktop_listening_restart",
                "--nocapture",
            ])
            .env(PHASE, format!("{nonce}:{step}"))
            .status()
            .is_ok_and(|status| status.success())
    });
    remove_test_profile(&profile);
    assert!(success);
}

fn native_volume(window: &WebviewWindow) -> Result<u8, String> {
    let state = window.state::<Mutex<Player>>();
    let mut player = state.lock().map_err(|e| e.to_string())?;
    Ok(player.control(Action::Status)?.volume)
}

async fn exercise(window: WebviewWindow, step: u8) -> Result<(), String> {
    until(
        &window,
        "one('main[aria-busy=false]') && one('.hero') && !one('footer')",
    )
    .await?;
    let expected = [10, 37, 0][usize::from(step - 1)];
    let volume = native_volume(&window)?;
    if volume != expected {
        return Err(format!(
            "Launch {step}: expected {expected}%, got {volume}%"
        ));
    }
    if step == 1 {
        let sample = crate::imports::tests::samples();
        *window
            .state::<crate::imports::Imports>()
            .selection
            .lock()
            .unwrap() = Some(vec![sample.0.join("Файл.WAV"), sample.0.join("Album")]);
        until(
            &window,
            "!one('main .track') && one('.hero + .sectionHead h2')?.textContent==='Плейлисты' && one('.shelf .album') && click(one('nav button:nth-child(2)'))",
        )
        .await?;
        until(&window, "click(one('#library-import'))").await?;
        until(&window, "click(one('[data-import=files]'))").await?;
        until(&window, "document.querySelectorAll('.importPanel .track').length===2 && click(one('.importPanel .trackPlay'))").await?;
        until(&window, "one('footer .song')?.title==='Файл' && +clock.value>100 && click(one('footer .skip[aria-label=\"Следующий трек\"]'))").await?;
        until(&window, "one('footer .song')?.title==='В папке' && +clock.value>100 && one('.volume').value==='10'").await?;
        window.eval("{const slider=document.querySelector('.volume');for(const n of [21,15,37]){slider.value=n;slider.dispatchEvent(new Event('input',{bubbles:true}));}}")
            .map_err(|e| e.to_string())?;
        println!("Launch 1: played two silent imports; closing after 21%, 15%, 37%");
    } else {
        let titles = if step == 2 {
            "В папке|Файл"
        } else {
            "Файл"
        };
        until(&window, &format!("Array.from(document.querySelectorAll('main .trackName'),e=>e.title).join('|')==='{titles}' && !one('main .shelf,footer') && click(one('nav button:nth-child(2)'))")).await?;
        until(
            &window,
            "parseInt(one('.queueTools .totals')?.textContent)===0 && click(one('nav button:first-child'))",
        )
        .await?;
        until(&window, "click(one('.hero + .sectionHead button'))").await?;
        if step == 2 {
            until(&window, "one('.recentPage .toolsRow')?.textContent.includes('12') && click(one('.recentPage .create:enabled'))").await?;
            until(&window, "one('dialog.editor input[type=text]')?.value==='Недавно слушали' && document.querySelectorAll('dialog.editor .entry[aria-pressed=true]').length===2 && click(one('dialog.editor .bottom .solid:enabled'))").await?;
        } else {
            until(&window, "one('.recentPage .toolsRow button:last-child')?.textContent.trim()==='Лимит: 1' && click(one('nav button:nth-child(2)'))").await?;
            until(&window, "click(one('#library-playlists'))").await?;
            until(
                &window,
                "click(one('[data-group=mine] .playlistCard .list'))",
            )
            .await?;
        }
        until(&window, "one('.personal h2')?.textContent.includes('Недавно слушали') && Array.from(document.querySelectorAll('main .trackName'),e=>e.title).join('|')==='В папке|Файл' && !one('footer') && click(one('nav button:first-child'))").await?;
        until(&window, "click(one('main .trackName[title=\"Файл\"]')?.closest('.track')?.querySelector('.trackPlay'))").await?;
        until(&window, &format!("one('footer .song')?.title==='Файл' && +clock.value>100 && one('.volume').value==='{expected}'")).await?;
        if native_volume(&window)? != expected {
            return Err("Audio level changed on playback".into());
        }
        if step == 2 {
            until(&window, "click(one('.hero + .sectionHead button'))").await?;
            until(
                &window,
                "click(one('.recentPage .toolsRow button:last-child'))",
            )
            .await?;
            until(&window, "one('#recent-limit:enabled')?.value==='12'").await?;
            window.eval("{const limit=document.querySelector('#recent-limit');limit.value='1';limit.dispatchEvent(new Event('input',{bubbles:true}));}").map_err(|e| e.to_string())?;
            until(&window, "click(one('.recentSettings button:enabled'))").await?;
            until(&window, "one('.recentSettings button:disabled') && one('#recent-limit:enabled')?.value==='1' && click(one('nav button:first-child'))").await?;
            until(&window, "document.querySelectorAll('main .trackName').length===1 && one('main .trackName')?.title==='Файл'").await?;
        }
        let start = std::time::Instant::now();
        until(&window, "click(one('footer .level button'))").await?;
        if step == 3 {
            until(&window, "one('.volume').value==='37'").await?;
            while native_volume(&window)? != 37 {
                if start.elapsed() > std::time::Duration::from_secs(1) {
                    return Err("Unmute did not restore 37%".into());
                }
                tokio::time::sleep(std::time::Duration::from_millis(5)).await;
            }
            println!("Unmuted to 37% in {:?}", start.elapsed());
        }
        println!(
            "Launch {step}: {titles}, empty queue, no autoplay, UI and native volume {volume}%, toggled mute"
        );
    }
    Ok(())
}
