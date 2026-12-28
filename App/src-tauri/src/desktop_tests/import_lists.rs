use super::{run_desktop, until};
use crate::imports::{self, Imports};
use std::fs;
use tauri::{DragDropEvent, Manager, PhysicalPosition, WindowEvent};

#[test]
#[ignore = "isolated WebView2, synthetic native drop and picker, local WAV and ZIP"]
fn desktop_import_playlists() {
    run_desktop(|window, id, _| async move {
        let root = window
            .path()
            .app_local_data_dir()
            .map_err(|e| e.to_string())?;
        assert!(root.ends_with(&id) && !root.join("Imports").exists());
        let sample = imports::tests::samples();
        let second = sample.0.join("Лето");
        fs::create_dir(&second).unwrap();
        fs::write(second.join("Река.wav"), imports::tests::silence(9)).unwrap();
        fs::write(
            second.join("cover.webp"),
            include_bytes!("../../../src/Assets/Seals/Seal03-small.webp"),
        )
        .unwrap();
        let paths =
            ["Album", "Лето", "music.ZIP", "Файл.WAV", "Лето/Река.wav"].map(|p| sample.0.join(p));
        let frame = window.as_ref().window();
        let position = PhysicalPosition::new(100., 100.);
        until(&window, "one('main[aria-busy=false]') && one('.hero')").await?;
        imports::window_event(
            &frame,
            &WindowEvent::DragDrop(DragDropEvent::Enter {
                paths: paths.to_vec(),
                position,
            }),
        );
        until(&window, "one('.dropMusic')").await?;
        imports::window_event(
            &frame,
            &WindowEvent::DragDrop(DragDropEvent::Drop {
                paths: paths.to_vec(),
                position,
            }),
        );
        until(&window,"!one('footer,.dropMusic') && document.querySelectorAll('.importList').length===4 && [...document.querySelectorAll('.importList img')].every(i=>i.naturalWidth===512 && i.naturalHeight===512)").await?;
        let read = || fs::read(root.join("shelves.json")).unwrap();
        let saved = read();
        let data: serde_json::Value = serde_json::from_slice(&saved).unwrap();
        let lists = data["personal"].as_array().unwrap();
        assert_eq!(lists.len(), 4);
        for (i, (title, count)) in [("Album", 1), ("Лето", 1), ("music", 2), ("Файл · Река", 2)]
            .into_iter()
            .enumerate()
        {
            if lists[i]["title"] != title
                || lists[i]["tracks"].as_array().map(Vec::len) != Some(count)
            {
                return Err(format!("Expected {title} ({count}), got {}", lists[i]));
            }
            let key = lists[i]["key"].as_str().unwrap();
            assert!(
                data["details"][key]["cover"]
                    .as_str()
                    .unwrap()
                    .starts_with("data:image/webp;base64,")
            );
        }
        assert_eq!(lists[3]["tracks"][0], lists[2]["tracks"][1]);
        assert_eq!(lists[3]["tracks"][1], lists[1]["tracks"][0]);
        assert_eq!(fs::read_dir(root.join("Imports")).unwrap().count(), 4);
        let select = |paths| *window.state::<Imports>().selection.lock().unwrap() = Some(paths);
        select(paths[..2].to_vec());
        until(&window, "click(one('[data-import=folder]:enabled'))").await?;
        until(&window,"document.querySelectorAll('.importList').length===2 && one('.importList small').textContent.includes('Уже в медиатеке')").await?;
        if saved != read() {
            return Err("Reimport changed the saved playlists".into());
        }
        select(paths[3..].to_vec());
        until(&window, "click(one('[data-import=files]:enabled'))").await?;
        until(&window,"document.querySelectorAll('.importList').length===1 && one('.importList strong').textContent==='Файл · Река' && click(one('.importList'))").await?;
        until(&window,"document.querySelectorAll('.personal .track').length===2 && one('.customCover')?.naturalWidth===512 && click(one('#library-import'))").await?;
        select(vec![paths[3].clone()]);
        until(&window, "click(one('.autoLists[aria-checked=true]'))").await?;
        until(&window, "click(one('[data-import=files]:enabled'))").await?;
        until(
            &window,
            "one('.makeLists') && !one('.importList') && !one('footer')",
        )
        .await?;
        if saved != read() {
            return Err("Disabled playlist creation wrote to the shelf".into());
        }
        until(&window, "click(one('.makeLists'))").await?;
        until(
            &window,
            "one('.importList strong')?.textContent==='Файл' && click(one('#library-playlists'))",
        )
        .await?;
        until(
            &window,
            "document.querySelectorAll('[data-group=mine] .list').length===5",
        )
        .await?;
        println!(
            "Native drop: two folders, ZIP and loose selection; four square covers, shared tracks, repeat imports, opt-out and manual save verified."
        );
        Ok(())
    });
}
