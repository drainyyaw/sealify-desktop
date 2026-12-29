use super::{run_desktop, until};
use crate::imports::{Imports, tests};
use std::fs;
use tauri::Manager;

#[test]
#[ignore = "isolated WebView2 with synthetic 120 and 125 BPM WAVs and a muted output device"]
fn desktop_keylock() {
    run_desktop(|window, _, _| async move {
        let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
        let mut tracks = Vec::new();
        for period in [24_000, 23_040] {
            let mut wav = tests::silence(16);
            for (i, sample) in wav[44..].as_chunks_mut::<2>().0.iter_mut().enumerate() {
                let gain = if i % period < 2400 { 11000. } else { 900. };
                let tone = (std::f64::consts::TAU * 440. * i as f64 / 48000.).sin();
                *sample = ((gain * tone) as i16).to_le_bytes();
            }
            let path = dir.path().join(format!("Beat {period}.wav"));
            fs::write(&path, wav).map_err(|e| e.to_string())?;
            tracks.push(path);
        }
        *window.state::<Imports>().selection.lock().unwrap() = Some(tracks);
        until(&window, "click(one('nav button:nth-child(2)'))").await?;
        until(&window, "click(one('#library-import'))").await?;
        window
            .eval("window.dispatchEvent(new KeyboardEvent('keydown',{code:'KeyM'}))")
            .map_err(|e| e.to_string())?;
        until(&window, "click(one('[data-import=files]'))").await?;
        until(&window, "document.querySelectorAll('.importPanel .track').length===2 && click(one('.importPanel .trackPlay'))").await?;
        until(
            &window,
            "clock && +clock.value>100 && one('.volume').value==='0' && click(one('.flowButton'))",
        )
        .await?;
        until(&window, "click(one('#flow-menu:popover-open .open'))").await?;
        until(
            &window,
            "one('.flowEditor .strip') && click(one('.flowEditor [data-effect=beat]'))",
        )
        .await?;
        until(&window, "one('.summaryLine')?.textContent.includes('с сохранением тональности') && one('.flowEditor .cursor:not(.guide)') && one('.toggle')?.title==='Воспроизвести' && click(one('.flowEditor .save:enabled'))").await?;
        until(&window, "!one('dialog[open]') && one('.toggle')?.title==='Пауза' && one('.mixZone') && one('.wave')?.title.includes('По ритму')").await?;
        until(&window, "one('.flowButton .progress') && one('.flowButton')?.title.includes('По ритму · с сохранением тональности') && one('.fadingArt') && +clock.value>100").await?;
        let status = window
            .state::<std::sync::Mutex<sealify_core::Player>>()
            .lock()
            .unwrap()
            .control(sealify_core::Action::Status)?;
        if status.keylock != Some(true) {
            return Err("Missing pitch-preserving render on the live deck".into());
        }
        Ok(())
    });
}
