use super::{run_desktop, until};
use crate::imports::{self, Imports};
use std::fs;
use tauri::{DragDropEvent, Manager, PhysicalPosition, WindowEvent};

#[test]
#[ignore = "isolated WebView2: sort a local playlist and play muted WAVs"]
fn desktop_track_sort() {
    run_desktop(|window, id, _| async move {
        let root = window
            .path()
            .app_local_data_dir()
            .map_err(|e| e.to_string())?;
        assert!(root.ends_with(&id) && id.starts_with("app.sealify.test-"));
        let sample = imports::tests::samples();
        let mut paths = Vec::new();
        for (name, seconds) in [("Трек 10", 13), ("Трек 2", 15), ("Трек 1", 14)] {
            let path = sample.0.join(format!("{name}.wav"));
            fs::write(&path, imports::tests::silence(seconds)).unwrap();
            paths.push(path);
        }
        *window.state::<Imports>().selection.lock().unwrap() = Some(paths);
        until(&window, "click(one('nav button:nth-child(2)'))").await?;
        until(&window, "click(one('#library-import'))").await?;
        window.eval(r#"
            window.dispatchEvent(new KeyboardEvent('keydown',{code:'KeyM'}));
            window.titles=()=>Array.from(document.querySelectorAll('main .trackName'),e=>e.title).join('|');
            window.sortBy=field=>{
                const select=document.querySelector('.trackSort select');
                select.value=field;
                select.dispatchEvent(new Event('change',{bubbles:true}));
                return true;
            };
        "#).map_err(|e| e.to_string())?;
        until(&window, "click(one('[data-import=files]'))").await?;
        until(&window, "click(one('.importList'))").await?;
        until(
            &window,
            "one('.personal .trackSort') && titles()==='Трек 10|Трек 2|Трек 1' && sortBy('title')",
        )
        .await?;
        let saved = fs::read(root.join("shelves.json")).unwrap();
        until(
            &window,
            "titles()==='Трек 1|Трек 2|Трек 10' && sortBy('duration')",
        )
        .await?;
        until(
            &window,
            "titles()==='Трек 10|Трек 1|Трек 2' && click(one('.trackSort button'))",
        )
        .await?;
        until(
            &window,
            "titles()==='Трек 2|Трек 1|Трек 10' && click(one('.trackFilters .listen'))",
        )
        .await?;
        until(&window, "one('footer .song')?.title==='Трек 2' && one('.volume').value==='0' && +clock.value>250 && sortBy('')").await?;
        until(&window, "titles()==='Трек 10|Трек 2|Трек 1' && click(one('footer .skip[aria-label=\"Следующий трек\"]'))").await?;
        until(&window, "one('footer .song').title==='Трек 1' && +clock.value>250 && click(one('footer .queueLink'))").await?;
        until(
            &window,
            "titles()==='Трек 2|Трек 1|Трек 10' && click(one('footer .toggle'))",
        )
        .await?;
        until(
            &window,
            "one('footer .toggle').title==='Воспроизвести' && click(one('#library-playlists'))",
        )
        .await?;
        until(
            &window,
            r#"(() => {
            const cover=one('[data-group=mine] .art');
            if(!cover)return false;
            const r=cover.getBoundingClientRect();
            const target=document.elementFromPoint(r.right-18,r.top+20);
            return target?.closest('button')===cover && click(target);
        })()"#,
        )
        .await?;
        until(&window, "one('footer .song').title==='Трек 10' && +clock.value>250 && click(one('[data-group=mine] .list'))").await?;
        until(&window, "one('.personal .listInfo') && one('footer .toggle').title==='Пауза' && click(one('footer .toggle'))").await?;
        until(
            &window,
            "one('footer .toggle').title==='Воспроизвести' && click(one('nav button:first-child'))",
        )
        .await?;
        until(
            &window,
            r#"(() => {
            const cover=one('.homeLists .playNow');
            if(!cover)return false;
            const r=cover.getBoundingClientRect();
            const target=document.elementFromPoint(r.left+10,r.top+10);
            return target?.closest('button')===cover && click(target);
        })()"#,
        )
        .await?;
        until(&window, "one('footer .song').title==='Трек 10' && one('footer .toggle').title==='Пауза' && +clock.value>250 && click(one('.homeLists .open'))").await?;
        until(&window, "one('.personal .listInfo') && one('footer .toggle').title==='Пауза' && click(one('footer .toggle'))").await?;
        assert_eq!(saved, fs::read(root.join("shelves.json")).unwrap());
        Ok(())
    });
}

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
        until(&window,"document.querySelectorAll('.personal .track').length===2 && one('.customCover')?.naturalWidth===512 && click(one('.returnLists'))").await?;
        until(&window, "click(one('#library-import'))").await?;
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
