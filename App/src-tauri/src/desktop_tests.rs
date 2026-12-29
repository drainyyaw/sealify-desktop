use std::time::{Duration, Instant};
use tauri::{Manager, WebviewWindow};
use tokio::sync::watch;

async fn until(window: &WebviewWindow, condition: &str) -> Result<(), String> {
    until_within(window, condition, Duration::from_secs(25)).await
}

async fn until_within(
    window: &WebviewWindow,
    condition: &str,
    timeout: Duration,
) -> Result<(), String> {
    let script = format!(
        r#"(() => {{
        const one = selector => document.querySelector(selector);
        const alert = one('.error,[role=alert]');
        if (alert) return 'error: ' + alert.textContent.slice(0, 240);
        const input = one('.find input');
        const clock = one('.wave input');
        const row = title => one(`.hit .trackName[title="${{title}}"]`);
        const click = el => el && !el.closest('[inert]') && (el.click(), true);
        const play = title => click(row(title)?.closest('.trackLead')?.querySelector('.trackPlay'));
        return Boolean({condition});
    }})()"#
    );
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        window
            .eval_with_callback(script.clone(), move |value| {
                let _ = tx.send(value);
            })
            .map_err(|e| e.to_string())?;
        match rx.recv().await.as_deref() {
            Some("true") => return Ok(()),
            Some(message) if message.starts_with("\"error:") => {
                return Err(format!("Player reported {message} during: {condition}"));
            }
            _ => tokio::time::sleep(Duration::from_millis(80)).await,
        }
    }
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    window
        .eval_with_callback(
            r#"({
                count:document.querySelectorAll('.hit').length,
                titles:Array.from(document.querySelectorAll('.hit .trackName'),e=>e.title).slice(0,10),
                artists:Array.from(document.querySelectorAll('.artistResults .artistCard'),e=>e.innerText).slice(0,5),
                frames:Array.from(document.querySelectorAll('iframe'),f=>f.title),
                transfer:document.querySelector('.transfer .checking,.transfer .numbers')?.textContent,
                importStatus:document.querySelector('.importPanel .status')?.textContent,
                lists:Array.from(document.querySelectorAll('.importList'),b=>[b.textContent,b.querySelector('img')?.naturalWidth]).slice(0,6),
                editions:document.querySelector('.editions')?.innerText,
                lyricSource:document.querySelector('.lyricsPage .sourceName')?.textContent,
                lyricStatus:document.querySelector('.lyricsPage .missing')?.textContent,
                timedLines:document.querySelectorAll('.lyricsPage .verse .line').length,
                prepared:Array.from(document.querySelectorAll('.hit .streamSource.prepared'),el=>el.closest('.hit').querySelector('.trackName').title),
                selected:document.querySelector('footer .song')?.title,
                state:document.querySelector('footer .toggle')?.title,
                ms:document.querySelector('.wave input')?.value
            })"#,
            move |value| {let _ = tx.send(value);},
        )
        .map_err(|e| e.to_string())?;
    Err(format!("Timed out: {condition}; UI: {:?}", rx.recv().await))
}

fn check_native_outline(window: &WebviewWindow, radius: Option<u8>) -> Result<(), String> {
    use windows_sys::Win32::{
        Graphics::Gdi::{CreateRectRgn, DeleteObject, GetWindowRgn},
        UI::WindowsAndMessaging::{
            GWL_EXSTYLE, GWL_STYLE, GetWindowLongW, WS_CAPTION, WS_EX_NOREDIRECTIONBITMAP,
            WS_THICKFRAME,
        },
    };
    let hwnd = window.hwnd().map_err(|e| e.to_string())?.0;
    // SAFETY: only queries the test HWND and a temporary owned region.
    unsafe {
        let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
        if GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_NOREDIRECTIONBITMAP == 0 {
            return Err("Window has an opaque redirection bitmap".into());
        }
        if style & WS_CAPTION != WS_CAPTION || style & WS_THICKFRAME == 0 {
            return Err(format!("Unexpected window style: {style:x}"));
        }
        let region = CreateRectRgn(0, 0, 0, 0);
        if region.is_null() {
            return Err("Cannot allocate test region".into());
        }
        let kind = GetWindowRgn(hwnd, region);
        DeleteObject(region);
        if kind != 0 {
            return Err("A binary window region will introduce jagged edges".into());
        }
    }
    let size = window.inner_size().map_err(|e| e.to_string())?;
    let scale = window.scale_factor().map_err(|e| e.to_string())? as f32;
    window
        .state::<super::frame::Frame>()
        .check_clip(size, radius.map(|r| f32::from(r) * scale))
}

async fn check_corners(window: &WebviewWindow, maximized: bool, blur: bool) -> Result<(), String> {
    if maximized {
        until(window, "getComputedStyle(one('#app')).clipPath === 'none'").await
    } else {
        until(window, "getComputedStyle(document.documentElement).backgroundColor === 'rgba(0, 0, 0, 0)' && getComputedStyle(one('#app')).clipPath.includes('round 28px')").await
    }?;
    until(
        window,
        &format!(
            "document.documentElement.dataset.outline==='{}:28'",
            if blur { 15 } else { 0 }
        ),
    )
    .await?;
    check_native_outline(window, blur.then_some(if maximized { 0 } else { 28 }))
}

fn check_work_area(window: &WebviewWindow) -> Result<(), String> {
    let monitor = window
        .current_monitor()
        .map_err(|e| e.to_string())?
        .ok_or("Missing window monitor")?;
    let work = monitor.work_area();
    let origin = window.inner_position().map_err(|e| e.to_string())?;
    let outer = window.outer_size().map_err(|e| e.to_string())?;
    let client = window.inner_size().map_err(|e| e.to_string())?;
    println!("Maximized: {origin:?} {outer:?}, client {client:?}, work area {work:?}");
    if origin.x < work.position.x
        || origin.y < work.position.y
        || origin.x + client.width as i32 > work.position.x + work.size.width as i32
        || origin.y + client.height as i32 > work.position.y + work.size.height as i32
        || client.width + 2 < work.size.width
        || client.height + 2 < work.size.height
    {
        return Err("Maximized WebView does not fit the work area".into());
    }
    if outer != client {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            HTTRANSPARENT, SendMessageW, WM_NCHITTEST,
        };
        let hwnd = window.hwnd().map_err(|e| e.to_string())?.0;
        for (x, y) in [
            (origin.x - 1, origin.y),
            (origin.x + client.width as i32, origin.y),
            (origin.x, origin.y - 1),
            (origin.x, origin.y + client.height as i32),
        ] {
            let point = (x as u16 as isize) | ((y as u16 as isize) << 16);
            // SAFETY: a hit test uses packed integer coordinates on our own live window.
            if unsafe { SendMessageW(hwnd, WM_NCHITTEST, 0, point) } != HTTRANSPARENT as isize {
                return Err("Maximized border consumes input outside the work area".into());
            }
        }
    }
    Ok(())
}

async fn check_window(window: &WebviewWindow, blur: bool) -> Result<(), String> {
    until(
        window,
        "one('.caption .close') && one('header').dataset.tauriDragRegion === 'deep'",
    )
    .await?;
    if window.is_decorated().map_err(|e| e.to_string())?
        || !window.is_resizable().map_err(|e| e.to_string())?
    {
        return Err("Expected a resizable window without system decorations".into());
    }
    let original = window.inner_size().map_err(|e| e.to_string())?;
    check_corners(window, false, blur).await?;
    window
        .set_size(tauri::LogicalSize::new(700, 540))
        .map_err(|e| e.to_string())?;
    until(window, "innerWidth <= 701 && innerHeight <= 541 && one('header').scrollWidth <= innerWidth && one('.caption .close').getBoundingClientRect().right <= innerWidth").await?;
    check_corners(window, false, blur).await?;
    let restored = window.outer_position().map_err(|e| e.to_string())?;
    let size = window.outer_size().map_err(|e| e.to_string())?;
    let maximize_start = Instant::now();
    until(window, "click(one('.caption .maximize'))").await?;
    until(
        window,
        "innerWidth > 701 && one('.caption .maximize').title === 'Восстановить'",
    )
    .await?;
    if !window.is_maximized().map_err(|e| e.to_string())? {
        return Err("Maximize failed".into());
    }
    println!("Maximize: {:?}", maximize_start.elapsed());
    check_corners(window, true, blur).await?;
    check_work_area(window)?;
    window.minimize().map_err(|e| e.to_string())?;
    until(window, "document.hidden").await?;
    window.unminimize().map_err(|e| e.to_string())?;
    until(
        window,
        "!document.hidden && innerWidth > 701 && one('.caption.maximized')",
    )
    .await?;
    check_work_area(window)?;
    check_corners(window, true, blur).await?;
    let restore_start = Instant::now();
    window.eval("document.querySelector('header').dispatchEvent(new MouseEvent('mousedown',{button:0,detail:2,bubbles:true}))").map_err(|e| e.to_string())?;
    until(
        window,
        "one('.caption .maximize').title === 'Развернуть' && innerWidth <= 701",
    )
    .await
    .map_err(|e| {
        format!(
            "{e}; native size: {:?}, maximized: {:?}",
            window.inner_size(),
            window.is_maximized()
        )
    })?;
    println!("Restore: {:?}", restore_start.elapsed());
    if window.outer_position().map_err(|e| e.to_string())? != restored
        || window.outer_size().map_err(|e| e.to_string())? != size
    {
        return Err("Restore did not return to the original window bounds".into());
    }
    check_corners(window, false, blur).await?;
    window.set_size(original).map_err(|e| e.to_string())?;
    until(window, "innerWidth > 701 && click(one('.caption button'))").await?;
    let deadline = Instant::now() + Duration::from_secs(4);
    while !window.is_minimized().map_err(|e| e.to_string())? {
        if Instant::now() > deadline {
            return Err("Minimize failed".into());
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    until(window, "document.hidden").await?;
    check_native_outline(window, None)?;
    window.unminimize().map_err(|e| e.to_string())?;
    until(
        window,
        "!document.hidden && one('.caption .maximize').title === 'Развернуть'",
    )
    .await?;
    check_corners(window, false, blur).await?;
    println!(
        "Window: {original:?}, 700x540, corners, maximize, header double-click, minimize and restore OK"
    );
    Ok(())
}

type Presence = watch::Receiver<Option<serde_json::Value>>;

async fn expect_status(presence: &mut Presence, title: &str, paused: bool) -> Result<(), String> {
    tokio::time::timeout(
        Duration::from_secs(3),
        presence.wait_for(|activity| {
            activity.as_ref().is_some_and(|a| {
                let timing = if paused {
                    a.get("timestamps").is_none()
                        && a["state"]
                            .as_str()
                            .is_some_and(|s| s.starts_with("⏸ На паузе"))
                } else {
                    a["timestamps"]["start"].is_number() && a["name"] != a["state"]
                };
                a["type"] == 0
                    && a["details"] == title
                    && a["name"].is_string()
                    && a["name"] != "Sealify"
                    && timing
                    && a["buttons"]
                        .as_array()
                        .is_some_and(|buttons| buttons.len() == 1)
                    && a["buttons"][0]["label"] == "ВКИНУТЬСЯ"
                    && a["buttons"][0]["url"]
                        .as_str()
                        .is_some_and(super::catalog::valid_page)
                    && a["details_url"] == a["buttons"][0]["url"]
            })
        }),
    )
    .await
    .map_err(|_| format!("RPC did not update to {title:?}, paused={paused}"))?
    .map_err(|e| e.to_string())?;
    Ok(())
}

async fn check_album_tabs(window: &WebviewWindow) -> Result<(), String> {
    until(window,"one('[data-edition=all]').ariaSelected==='true' && !one('[data-edition=deezer] b,[data-edition=audiomack] b,[data-edition=yandex] b,[data-edition=ytmusic] b')").await?;
    for source in [
        "apple",
        "soundcloud",
        "yandex",
        "ytmusic",
        "deezer",
        "audiomack",
        "archive",
        "all",
    ] {
        let start = Instant::now();
        until(window, &format!("click(one('[data-edition={source}]'))")).await?;
        until(window,&format!("one('[data-edition={source}]').ariaSelected==='true' && one('#edition-tracks').ariaBusy==='false' && document.querySelectorAll('#edition-tracks .hit').length===17 && row('2k tip')?.dataset.source==='soundcloud' && !one('dialog[open],footer,#soundcloud-player')")).await?;
        if matches!(source, "yandex" | "ytmusic") {
            until(window,"['slimegetem','fullychop'].every(guest=>row('2k tip')?.closest('.hit')?.querySelector('.artistLink')?.textContent.toLowerCase().includes(guest))").await?;
        }
        println!("Tab {source}: 17 matched songs after {:?}", start.elapsed());
    }
    Ok(())
}

async fn play_album(window: &WebviewWindow) -> Result<(), String> {
    until(window,"document.querySelectorAll('.artistPage .hit').length===17 && (window.albumRows=[...document.querySelectorAll('.artistPage .hit .trackName')].map(e=>e.title),click(one('.listenAll')))").await?;
    for index in 0..17 {
        let start = Instant::now();
        if index > 0 {
            until(
                window,
                "click(one('footer .skip[aria-label=\"Следующий трек\"]'))",
            )
            .await?;
        }
        until(window,&format!("one('footer .song').title===window.albumRows[{index}] && one('.toggle').title==='Пауза' && Number(clock.max)>70000 && Number(clock.value)>250 && one('.volume').value==='0' && !one('dialog[open]')")).await?;
        if index == 0 {
            until(window,"(window.initialClock=Number(clock.value),window.firstPlayer=one('#soundcloud-player iframe'),click(one('[data-edition=deezer]')))").await?;
            until(window,"one('[data-edition=deezer]').ariaSelected==='true' && document.querySelectorAll('#edition-tracks .hit').length===17 && one('#soundcloud-player iframe')===window.firstPlayer && Number(clock.value)>window.initialClock && click(one('[data-edition=all]'))").await?;
            println!("Cached edition switch: playback advanced in the original frame");
        }
        println!(
            "Album track {}/17: clock >250ms after {:?}",
            index + 1,
            start.elapsed()
        );
    }
    until(
        window,
        "click(one('footer .skip[aria-label=\"Предыдущий трек\"]'))",
    )
    .await?;
    until(window,"one('footer .song').title===window.albumRows[15] && Number(clock.value)>250 && click(one('.toggle'))").await?;
    until(window, "one('.toggle').title==='Воспроизвести'").await?;
    println!("Album: Next through 17 tracks, Back and pause OK");
    Ok(())
}

async fn open_settings(window: &WebviewWindow, tab: &str) -> Result<(), String> {
    until(
        window,
        "!one('header .more,#sealify-menu') && click(one('nav button:nth-child(3)'))",
    )
    .await?;
    until(window, &format!("click(one('#settings-{tab}'))")).await?;
    until(window, &format!("one('#settings-{tab}').ariaSelected==='true' && one('#settings-content').getAttribute('aria-labelledby')==='settings-{tab}'")).await
}

async fn exercise(window: WebviewWindow, id: String, mut presence: Presence) -> Result<(), String> {
    let root = window
        .path()
        .app_local_data_dir()
        .map_err(|e| e.to_string())?;
    if !root.ends_with(&id) || root.join("Offline").exists() {
        return Err("Test requires a fresh app data folder".into());
    }
    check_window(&window, false).await?;
    until(
        &window,
        r#"one('.hero .lyric') && !/[«»"]/.test(one('.hero .lyric').innerText)"#,
    )
    .await?;
    open_settings(&window, "services").await?;
    until(
        &window,
        "one('.discord').ariaChecked === 'true' && click(one('.discord'))",
    )
    .await?;
    until(&window, "one('.discord').ariaChecked === 'false'").await?;
    if !root.join("discord-disabled").is_file() {
        return Err("Missing Discord opt-out".into());
    }
    until(&window, "click(one('.discord'))").await?;
    until(
        &window,
        "one('.discord').ariaChecked === 'true' && click(one('nav button:first-child'))",
    )
    .await?;
    if root.join("discord-disabled").exists() {
        return Err("Discord opt-out not cleared".into());
    }
    until(
        &window,
        "!one('footer') && one('main').getBoundingClientRect().bottom === innerHeight && !one(':popover-open')",
    )
    .await?;
    window
        .eval("window.dispatchEvent(new KeyboardEvent('keydown', {code:'KeyM'}))")
        .map_err(|e| e.to_string())?;
    until(&window, "click(one('header .search'))").await?;
    until(&window, "click(one('.sourcePicker'))").await?;
    until(&window, "click(one('[data-service=soundcloud]'))").await?;
    until(&window, "input && (input.value='bleood', input.dispatchEvent(new Event('input',{bubbles:true})), true)").await?;
    until(&window, "row('cryn innis coupe') && row('yung vocaloid') && row('overwatch (feat. ApolloRed1)') && row('bpd') && row('she loves me i hate her') && row('2k tip') && !one('#soundcloud-player,dialog[open],footer,.online')").await?;
    println!("Artist search: RSS and verified SoundCloud tracks, no playback");
    until(&window, "click(one('.artistCard[title=bleood]'))").await?;
    until(&window,"one('.artistHero h1')?.textContent==='bleood' && one('.label')?.naturalWidth>0 && one('.release[data-release=\"6826454370\"]') && click(one('.release[data-release=\"6810510239\"]'))").await?;
    until(&window,"one('.albumHero h1')?.textContent==='haunted hills' && document.querySelectorAll('.artistPage .hit').length===5 && row('cryn innis coupe') && row('yung vocaloid') && !one('footer,#soundcloud-player,dialog[open]')").await?;
    println!("Profile: artist artwork, albums and 5 playable EP tracks in Sealify");
    until(&window, "click(one('.goBack'))").await?;
    until(
        &window,
        "one('.profileTabs') && click(one('[data-release=\"6826454370\"]'))",
    )
    .await?;
    until(&window,"one('.albumHero h1')?.textContent==='KILL YOUR IDOLS' && document.querySelectorAll('.artistPage .hit').length===17 && row('aw02 angel cry') && row('2k tip') && !one('footer,#soundcloud-player,.creditRow,dialog[open]')").await?;
    println!("KILL YOUR IDOLS: 17/17 playable rows; no player started during discovery");
    if std::env::var_os("SEALIFY_TEST_FULL_ALBUM").is_some() {
        check_album_tabs(&window).await?;
        until(&window, r#"['apple','soundcloud','yandex','ytmusic','deezer','audiomack','archive'].every(s=>one(`[data-edition="${s}"] b`)?.textContent==='17') && one('.saveRelease')?.innerText.includes('Скачать релиз') && click(one('.saveRelease'))"#).await?;
        until(&window, "one('dialog[open]')?.textContent.includes('Файлов: 17') && click(one('dialog[open] .solid'))").await?;
        until(&window, "!one('dialog[open],footer,#soundcloud-player')").await?;
        if root.join("Offline").exists() {
            return Err("Unconfirmed archive files saved".into());
        }
        println!(
            "Merged 17 recordings from Apple Music, SoundCloud, Audiomack, Deezer and Archive; cancel left storage untouched"
        );
    }
    until(&window, "click(one('.goBack'))").await?;
    until(&window, "one('.profileTabs') && click(one('.goBack'))").await?;
    until(
        &window,
        "input?.value==='bleood' && row('cryn innis coupe') && !one('footer')",
    )
    .await?;
    if presence.borrow().is_some() {
        return Err("Preload published an inactive song".into());
    }
    until(&window, "input && (input.value='https://soundcloud.com/bleoodbath/she-loves-me-i-hate-her',input.dispatchEvent(new Event('input',{bubbles:true})),true)").await?;
    let start = Instant::now();
    until(
        &window,
        "!one('footer') && (window.fullHeight = one('main').clientHeight, click(one('.find [type=submit]')))",
    )
    .await?;
    until(&window, "one('footer') && one('.volume').value === '0' && (window.listHeight = one('main').clientHeight) + one('footer').offsetHeight === window.fullHeight").await?;
    until(
        &window,
        "one('#soundcloud-player iframe') && getComputedStyle(one('#soundcloud-player iframe')).visibility==='hidden' && !one('dialog[open]') && one('main').clientHeight === window.listHeight && Number(clock.max)>0 && Number(clock.value)>200",
    )
    .await?;
    println!(
        "Online: bleood, click to >200 ms on clock: {:?}",
        start.elapsed()
    );
    expect_status(&mut presence, "she loves me i hate her", false).await?;
    if root.join("Offline").exists() {
        return Err("Widget created a local download".into());
    }
    until(&window, r#"one('.toggle').title==='Пауза' && (()=>{
        window.frozen=clock.value;
        window.pauseTime=null;
        const started=performance.now();
        const listen=e=>{
            if(e.source!==one('#soundcloud-player iframe')?.contentWindow || e.origin!=='https://w.soundcloud.com')return;
            if(JSON.parse(e.data).method!=='pause')return;
            window.pauseTime=performance.now()-started;
            removeEventListener('message',listen);
        };
        addEventListener('message',listen);
        return click(one('.toggle'));
    })()"#).await?;
    until(&window,"one('.toggle').title==='Воспроизвести' && window.pauseTime!==null && clock.value===window.frozen").await?;
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    window
        .eval_with_callback("Math.round(window.pauseTime)", move |value| {
            let _ = tx.send(value);
        })
        .map_err(|e| e.to_string())?;
    println!(
        "SoundCloud pause: {} ms to provider confirmation, position frozen",
        rx.recv().await.unwrap_or_default()
    );
    expect_status(&mut presence, "she loves me i hate her", true).await?;
    until(
        &window,
        "(clock.value=20000,clock.dispatchEvent(new Event('change',{bubbles:true})),true)",
    )
    .await?;
    until(&window, "click(one('.toggle'))").await?;
    until(&window, "one('.toggle').title==='Пауза' && Number(clock.value)>20200 && getComputedStyle(one('#soundcloud-player iframe')).visibility==='hidden'").await?;
    expect_status(&mut presence, "she loves me i hate her", false).await?;
    println!("Single transport: pause, seek to 20 s and resume OK, list height unchanged");
    until(&window, "click(one('header .search'))").await?;
    until(&window, "input && (input.value='https://music.apple.com/us/album/cryn-innis-coupe/6810510239?i=6810510240',input.dispatchEvent(new Event('input',{bubbles:true})),true)").await?;
    until(&window, "row('cryn innis coupe')?.dataset.source==='soundcloud' && !one('dialog[open],iframe[src*=\"apple.com\"]') && one('.toggle').title==='Пауза' && play('cryn innis coupe')").await?;
    let start = Instant::now();
    until(
        &window,
        "!one('#soundcloud-player') && !one('[data-widget-id]:popover-open') && one('main').clientHeight === window.listHeight && one('.song').title==='cryn innis coupe' && Number(clock.value)>0",
    )
    .await?;
    println!(
        "Apple Music link: matching full RSS track playing in Sealify after {:?}",
        start.elapsed()
    );
    until(&window,"Number(clock.max)>150000 && !one('dialog[open]') && document.querySelectorAll('footer').length===1").await?;
    expect_status(&mut presence, "cryn innis coupe", false).await?;
    until(&window, "row('cryn innis coupe')?.closest('.hit').querySelector('button.queued')?.textContent.includes('Офлайн')").await?;
    let saved = super::library::folder(
        window.app_handle(),
        "https://soundcloud.com/bleoodbath/cryn-innis-coupe-1",
    )?;
    let file = super::library::audio_file(&saved).ok_or("Offline MP3 missing")?;
    let size = file.metadata().map_err(|e| e.to_string())?.len();
    println!("Native: {size} bytes saved after {:?}", start.elapsed());
    until(&window, "click(one('footer .artist'))").await?;
    until(&window,"one('.artistPage') && one('.toggle').title==='Пауза' && click(one('[data-release=\"6810510239\"]'))").await?;
    until(&window,"one('.albumHero') && document.querySelectorAll('.artistPage .hit').length===5 && click(one('.listenAll'))").await?;
    until(&window,"one('.toggle').title==='Пауза' && one('.song').title==='cryn innis coupe' && Number(clock.value)>0 && click(one('.goBack'))").await?;
    until(&window, "one('.profileTabs') && click(one('.goBack'))").await?;
    until(&window,"input?.value.includes('music.apple.com') && one('.toggle').title==='Пауза' && !one('dialog[open]')").await?;
    println!("Profile opened from transport; album starts in sequence; search restored");
    until(&window, "click(one('.toggle'))").await?;
    until(&window, "one('.toggle').title==='Воспроизвести'").await?;
    expect_status(&mut presence, "cryn innis coupe", true).await?;
    until(&window, "input && (input.value='https://hearthis.at/trap-savage/doingme/', input.dispatchEvent(new Event('input',{bubbles:true})), true)").await?;
    until(&window, "row('Doing Me')?.closest('.hit').querySelector('.origin.prepared') && one('.toggle').title==='Воспроизвести'").await?;
    expect_status(&mut presence, "cryn innis coupe", true).await?;
    let start = Instant::now();
    until(&window, "click(one('.find [type=submit]'))").await?;
    until(&window, "one('.song').title==='Doing Me' && Number(clock.value)>0 && one('.volume').value === '0' && one('footer .provider').textContent==='HearThis'").await?;
    println!(
        "HearThis: prepared link click to UI clock {:?}",
        start.elapsed()
    );
    expect_status(&mut presence, "Doing Me", false).await?;
    until(&window, "click(one('.toggle'))").await?;
    expect_status(&mut presence, "Doing Me", true).await?;
    let dir = super::library::folder(
        window.app_handle(),
        "https://hearthis.at/trap-savage/doingme",
    )?;
    if dir.exists() {
        return Err("Streaming unexpectedly created a local copy".into());
    }
    until(
        &window,
        "click(row('Doing Me').closest('.hit').querySelector('button.queued'))",
    )
    .await?;
    until(&window, "row('Doing Me').closest('.hit').querySelector('button.queued')?.textContent.includes('Офлайн')").await?;
    if super::library::audio_file(&dir).is_none() {
        return Err("Missing HearThis offline copy".into());
    }
    super::library::remove_download(
        window.app_handle().clone(),
        "https://hearthis.at/trap-savage/doingme".into(),
    )
    .await?;
    open_settings(&window, "services").await?;
    let paused = presence.borrow().clone().unwrap();
    until(
        &window,
        "one('.voiceIcon').ariaChecked === 'true' && click(one('.voiceIcon'))",
    )
    .await?;
    until(&window, "one('.voiceIcon').ariaChecked === 'false'").await?;
    let mut listening = paused.clone();
    listening["type"] = serde_json::json!(2);
    if !root.join("discord-listening").is_file() || presence.borrow().as_ref() != Some(&listening) {
        return Err("Listening preference did not update the active card".into());
    }
    until(&window, "click(one('.voiceIcon'))").await?;
    until(&window, "one('.voiceIcon').ariaChecked === 'true'").await?;
    if root.join("discord-listening").exists() || presence.borrow().as_ref() != Some(&paused) {
        return Err("Restoring the voice icon changed the track or paused position".into());
    }
    until(&window, "click(one('.discord'))").await?;
    until(&window, "one('.discord').ariaChecked === 'false'").await?;
    if presence.borrow().is_some() {
        return Err("Disabling sharing did not clear the paused track".into());
    }
    println!(
        "Discord: artist, track links, online and RSS playback, pause, resume, voice icon toggle and clear on opt-out OK"
    );
    if std::env::var_os("SEALIFY_TEST_FULL_ALBUM").is_some() {
        until(&window, "click(one('header .search'))").await?;
        until(&window,"input && (input.value='https://music.apple.com/us/album/kill-your-idols/6826454370',input.dispatchEvent(new Event('input',{bubbles:true})),true)").await?;
        until(&window,"document.querySelectorAll('.hit').length===17 && one('.hit .trackName').title==='aw02 angel cry' && row('2k tip')?.dataset.source==='soundcloud' && one('.toggle').title==='Воспроизвести'").await?;
        for page in [
            "https://audiomack.com/bleood/album/kill-your-idols",
            "https://www.deezer.com/album/1134317221",
        ] {
            until(&window,&format!("input && (input.value='{page}',input.dispatchEvent(new Event('input',{{bubbles:true}})),true)")).await?;
            until(&window,"document.querySelectorAll('.hit').length===17 && one('.hit .trackName').title==='aw02 angel cry' && document.querySelectorAll('.hit .trackName')[13].title==='2k tip' && one('.toggle').title==='Воспроизвести'").await?;
            println!("Matched album link: {page}");
        }
        until(&window,"input && (input.value='https://audiomack.com/bleood/song/2k-tip',input.dispatchEvent(new Event('input',{bubbles:true})),true)").await?;
        until(&window,"document.querySelectorAll('.hit').length===1 && row('2k tip')?.dataset.source==='soundcloud' && play('2k tip')").await?;
        until(&window,"one('footer .song').title==='2k tip' && Number(clock.max)>131000 && Number(clock.value)>250 && one('.toggle').title==='Пауза' && click(one('.toggle'))").await?;
        until(
            &window,
            "one('.toggle').title==='Воспроизвести' && !one('dialog[open]')",
        )
        .await?;
        println!(
            "Apple Music album link: 17 results in order; Audiomack 2k tip link: full SoundCloud recording playing"
        );
        until(&window,"input && (input.value='bleood',input.dispatchEvent(new Event('input',{bubbles:true})),true)").await?;
        until(&window, "click(one('.artistCard[title=bleood]'))").await?;
        until(&window, "click(one('[data-release=\"6826454370\"]'))").await?;
        play_album(&window).await?;
        if presence.borrow().is_some() {
            return Err("Album shared despite opt-out".into());
        }
        until(&window, "click(one('.goBack'))").await?;
        until(&window, "click(one('[data-release=\"6847350045\"]'))").await?;
        until(&window,"one('.albumHero h1')?.textContent==='rascal 51' && document.querySelectorAll('.artistPage .hit').length===11 && one('.hit .trackName')?.dataset.source==='archive' && click(one('.listenAll'))").await?;
        until(&window,"one('footer .provider')?.textContent==='Internet Archive' && one('.toggle').title==='Пауза' && Number(clock.max)>155000 && Number(clock.value)>250 && click(one('.toggle'))").await?;
        println!("rascal 51: 11/11, missing first track playing through Internet Archive");
        let bookmark = "https://soundcloud.com/bleoodbath/bpd-10";
        let source = "https://archive.org/details/rascal-51-bleood/10%20bpd.mp3";
        let app = window.app_handle();
        let track = serde_json::from_value(
            serde_json::json!({"title":"bpd","artist":"bleood","url":bookmark,"durationMs":99000}),
        )
        .map_err(|e| e.to_string())?;
        super::library::download_track(
            app.clone(),
            track,
            Some(source.into()),
            None,
            tauri::ipc::Channel::new(|_| Ok(())),
            None,
            None,
        )
        .await?;
        let restored = serde_json::to_value(super::library::saved_tracks(app.clone()).await?)
            .map_err(|e| e.to_string())?;
        if !restored.as_array().unwrap().iter().any(|r| {
            r["offline"] == true
                && r["track"]["url"] == bookmark
                && r["copySource"]["url"] == source
        }) {
            return Err("Source attribution missing from SoundCloud bookmark".into());
        }
        let dir = super::library::folder(app, bookmark)?;
        let file = super::library::audio_file(&dir).ok_or("Missing alternative offline MP3")?;
        let mut player = sealify_core::Player::default();
        player.control(sealify_core::Action::Volume(0))?;
        let start = Instant::now();
        let track = sealify_core::Prepared::open(&file, Duration::ZERO)?;
        player.play_network(track, Duration::ZERO, false)?;
        while player.control(sealify_core::Action::Status)?.position_ms == 0 {
            if start.elapsed() > Duration::from_secs(3) {
                return Err("Offline clock did not advance".into());
            }
            tokio::task::yield_now().await;
        }
        println!(
            "bpd: Internet Archive copy restored under SoundCloud bookmark, local clock advancing after {:?}",
            start.elapsed()
        );
        player.control(sealify_core::Action::Stop)?;
        super::library::remove_download(app.clone(), bookmark.into()).await?;
    }
    super::library::remove_download(
        window.app_handle().clone(),
        "https://soundcloud.com/bleoodbath/cryn-innis-coupe-1".into(),
    )
    .await
}

#[test]
#[ignore = "isolated WebView2: fractional EQ gain, native save and reload"]
fn desktop_equalizer_tenths() {
    run_desktop(|window, id, _| async move {
        let root = window
            .path()
            .app_local_data_dir()
            .map_err(|e| e.to_string())?;
        assert!(root.ends_with(&id) && id.starts_with("app.sealify.test-"));
        open_settings(&window, "sound").await?;
        until(&window, "one('.bands input:enabled')?.step==='0.1'").await?;
        window
            .eval(
                r#"{
            const bands=document.querySelectorAll('.bands input');
            const point=document.querySelector('.plot .point:last-child');
            const label=document.querySelector('.bands label:last-child span');
            window.eqFrames=[];
            new MutationObserver(()=>{
                const db=12-parseFloat(point.style.top)*.24;
                const text=parseFloat(label.textContent.replace(',','.'));
                window.eqFrames.push({db,text,target:bands[9].valueAsNumber});
            }).observe(point,{attributes:true,attributeFilter:['style']});
            for(const [index, level] of [[0,0.1],[5,-3.7],[9,11.9]]) {
                const band=bands[index];
                band.value=level;
                band.dispatchEvent(new Event('input',{bubbles:true}));
                band.dispatchEvent(new Event('change',{bubbles:true}));
            }
        }"#,
            )
            .map_err(|e| e.to_string())?;
        let fractional = "one('.saveState svg') && one('.equalizer [role=switch]')?.ariaChecked==='true' && one('.bands input')?.value==='0.1' && one('.bands label:nth-child(6) input')?.value==='-3.7' && one('.bands label:last-child input')?.value==='11.9'";
        until(&window, fractional).await?;
        until(&window, "!one('.point.changing') && window.eqFrames.at(-1)?.text===11.9 && window.eqFrames.every(f=>f.target===11.9 && Math.abs(f.text-f.db)<.051) && (document.documentElement.dataset.motion==='off' || window.eqFrames.some(f=>f.db>0 && f.db<11.9))").await?;
        let bytes = std::fs::read(root.join("preferences.json")).map_err(|e| e.to_string())?;
        let saved: serde_json::Value = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
        assert_eq!(saved["equalizer"]["bands"][5].as_f64(), Some(-3.7));
        window.reload().map_err(|e| e.to_string())?;
        until(&window, "one('.hero') && !one('.startup')").await?;
        open_settings(&window, "sound").await?;
        until(&window, fractional).await?;
        until(&window, "click(one('.equalizer .reset:enabled'))").await?;
        until(&window, "one('.saveState svg') && one('.equalizer .reset:disabled') && !one('.point.changing') && [...document.querySelectorAll('.bands input')].every(el=>el.value==='0') && [...document.querySelectorAll('.point')].every(el=>el.style.top==='50%')").await
    });
}

#[test]
#[ignore = "isolated WebView2: cover-derived accent and saved manual colour"]
fn desktop_cover_accent() {
    fn prepare(profile: &std::path::Path) {
        let dir = profile.join("Imports").join("a".repeat(64));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("audio.wav"), super::imports::tests::silence(20)).unwrap();
        std::fs::write(
            dir.join("cover.webp"),
            include_bytes!("../../src/Assets/Fern.webp"),
        )
        .unwrap();
        std::fs::write(
            dir.join("info.json"),
            br#"{"title":"Fern","format":"wav","durationMs":20000,"added":1,"coverExt":"webp"}"#,
        )
        .unwrap();
    }
    run_with_profile(false, prepare, |window, id, _| async move {
        let root = window
            .path()
            .app_local_data_dir()
            .map_err(|e| e.to_string())?;
        assert!(root.ends_with(&id) && id.starts_with("app.sealify.test-"));
        until(&window, "click(one('nav button:nth-child(2)'))").await?;
        until(&window, "click(one('#library-playlists'))").await?;
        until(&window, "click(one('#library-tracks'))").await?;
        window
            .eval("window.dispatchEvent(new KeyboardEvent('keydown',{code:'KeyM'}))")
            .map_err(|e| e.to_string())?;
        until(
            &window,
            "one('.trackName')?.title==='Fern' && click(one('.trackPlay'))",
        )
        .await?;
        until(&window, "one('footer .artwork img')?.src.startsWith('data:image/webp') && +clock.value>100 && one('.volume').value==='0' && click(one('.toggle'))").await?;
        open_settings(&window, "custom").await?;
        until(&window, "click(one('.swatches .swatch:nth-child(3)'))").await?;
        until(
            &window,
            "one('.saveState svg') && click(one('#cover-background:enabled'))",
        )
        .await?;
        until(&window, "one('.coverBackground.active') && one('[data-accent-mode=off]')?.ariaPressed==='true' && click(one('[data-accent-mode=artwork]'))").await?;
        until(&window, "one('.saveState svg') && one('.swatches .custom').title.includes('#975EF3') && document.documentElement.style.getPropertyValue('--accent')!=='#975ef3'").await?;
        let bytes = std::fs::read(root.join("preferences.json")).map_err(|e| e.to_string())?;
        let saved: serde_json::Value = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
        assert_eq!(saved["glass"]["coverAccent"], "artwork");
        assert_eq!(saved["accent"], "#975ef3");
        window.reload().map_err(|e| e.to_string())?;
        until(&window, "one('.hero') && !one('footer')").await?;
        open_settings(&window, "custom").await?;
        until(&window, "one('[data-accent-mode=artwork]')?.ariaPressed==='true' && document.documentElement.style.getPropertyValue('--accent')==='#975ef3'").await?;
        Ok(())
    });
}

#[test]
#[ignore = "reads a real public Spotify playlist in a hidden WebView2"]
fn desktop_spotify_playlist_window() {
    run_desktop(|window, _, _| async move {
        let app = window.app_handle().clone();
        let page =
            crate::catalog::music::spotify_window::open(&app, "37i9dQZF1DXcBWIGoYBM5M").await?;
        println!(
            "Spotify window: {} tracks of {:?}",
            page.tracks.len(),
            page.title
        );
        assert!(page.tracks.len() > 10, "expected the public list");
        assert!(page.tracks.iter().all(|row| row.duration_ms.is_some()));
        Ok(())
    });
}

#[test]
#[ignore = "fetches a real Genius page in a hidden WebView2"]
fn desktop_genius_lyrics() {
    run_desktop(|window, _, _| async move {
        let app = window.app_handle().clone();
        let dom =
            crate::lyrics::genius_window::fetch(&app, "https://genius.com/Waera-redeye-lyrics")
                .await?;
        assert_eq!(dom.url, "https://genius.com/Waera-redeye-lyrics");
        assert!(dom.title.contains("REDEYE"), "{}", dom.title);
        println!("---8<---\n{}\n---8<---", dom.text);
        assert!(
            dom.text.lines().count() > 5,
            "expected lyrics, got {} bytes",
            dom.text.len()
        );
        Ok(())
    });
}

#[test]
#[ignore = "isolated WebView2 and native taskbar icon resources"]
fn desktop_logos() {
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        ICON_BIG, ICON_SMALL, LoadIconW, SendMessageW, WM_GETICON,
    };
    run_desktop(|window, _, _| async move {
        open_settings(&window, "services").await?;
        until(
            &window,
            "click(one('.services .discord[aria-checked=true]'))",
        )
        .await?;
        until(&window, "one('.services .discord[aria-checked=false]')").await?;
        until(&window, "click(one('#settings-custom'))").await?;
        let brand_matches = "one('.brand img').naturalWidth>0 && one('.brand img').src===one('[data-logo-target=taskbar] [aria-pressed=true] img')?.src";
        until(
            &window,
            &format!("one('.logos [data-logo=classic]:enabled') && {brand_matches}"),
        )
        .await?;
        let icon = |size: u32| -> Result<isize, String> {
            let hwnd = window.hwnd().map_err(|e| e.to_string())?.0;
            // SAFETY: query the test window synchronously; no pointer is passed.
            Ok(unsafe { SendMessageW(hwnd, WM_GETICON, size as usize, 0) })
        };
        let original = icon(ICON_BIG)?;
        // SAFETY: LoadIconW reads a shared icon resource in the test executable.
        let classic = unsafe {
            LoadIconW(
                GetModuleHandleW(std::ptr::null()),
                super::logos::Logo::Classic as u16 as usize as _,
            ) as isize
        };
        if classic == 0 || original != classic || icon(ICON_SMALL)? != classic {
            return Err("Expected the original Classic resource at startup".into());
        }
        let mut handles = std::collections::HashSet::from([original]);
        for name in [
            "sakura", "pirate", "rasta", "sleepy", "crown", "devil", "jester",
        ] {
            until(
                &window,
                &format!("click(one('[data-logo-target=taskbar] [data-logo={name}]'))"),
            )
            .await?;
            until(&window, &format!("one('.saveState svg') && one('[data-logo-target=taskbar] [data-logo={name}]').ariaPressed==='true' && {brand_matches}")).await?;
            let big = icon(ICON_BIG)?;
            if big == 0 || !handles.insert(big) || icon(ICON_SMALL)? != big {
                return Err(format!(
                    "Expected a distinct taskbar icon in both sizes for {name}"
                ));
            }
        }
        let selected = icon(ICON_BIG)?;
        until(&window, "click(one('.swatches .swatch:nth-child(3)'))").await?;
        until(&window, "one('.saveState svg') && one('.swatches .custom').title.includes('#975EF3') && click(one('.fine'))").await?;
        until(&window, "one('#glass-preview:popover-open') && document.querySelectorAll('#glass-preview input[type=range]').length===4").await?;
        window.eval(r##"{
            const change=(selector,value)=>{
                const control=document.querySelector(selector);
                control.value=value;
                for (const event of ['input','change']) control.dispatchEvent(new Event(event,{bubbles:true}));
            };
            change('[data-glass-setting=shine]',67);
            document.querySelector('#glass-preview .done').click();
            document.querySelector('.swatches .custom').click();
            change('.accentPicker .hex input','#2585db');
        }"##).map_err(|e| e.to_string())?;
        until(&window, "click(one('.accentPicker[open] .apply:enabled'))").await?;
        until(&window, "one('.saveState svg') && getComputedStyle(document.documentElement).getPropertyValue('--accent').trim()==='#2585db'").await?;
        window.reload().map_err(|e| e.to_string())?;
        until(
            &window,
            "one('.hero') && click(one('nav button:nth-child(3)'))",
        )
        .await?;
        until(&window, "click(one('#settings-custom'))").await?;
        until(&window, "one('[data-logo-target=taskbar] [data-logo=jester]')?.ariaPressed==='true' && !one('[data-logo-target=discord], .logos .link')").await?;
        until(&window, "one('.swatches .custom')?.title.includes('#2585DB') && one('[data-glass-setting=shine]').value==='67' && getComputedStyle(document.documentElement).getPropertyValue('--accent').trim()==='#2585db'").await?;
        until(&window, brand_matches).await?;
        if icon(ICON_BIG)? != selected {
            return Err("The selected Windows icon did not survive reload".into());
        }
        until(
            &window,
            "click(one('[data-logo-target=taskbar] [data-logo=pirate]'))",
        )
        .await?;
        until(&window, "one('.saveState svg') && one('[data-logo-target=taskbar] [data-logo=pirate]').ariaPressed==='true'").await?;
        until(&window, brand_matches).await?;
        until(&window, "click(one('.logos .panelTitle button'))").await?;
        until(
            &window,
            "one('.saveState svg') && one('.logos [data-logo=classic]').ariaPressed==='true'",
        )
        .await?;
        until(&window, brand_matches).await?;
        if icon(ICON_BIG)? != classic || icon(ICON_SMALL)? != classic {
            return Err("Default icon was not restored".into());
        }
        Ok(())
    });
}

#[test]
#[ignore = "isolated WebView2 profile; checks storage locations without opening Explorer"]
fn desktop_storage_paths() {
    fn prepare(profile: &std::path::Path) {
        let install = profile.join("Мой плеер");
        std::fs::create_dir(&install).unwrap();
        super::library::locations::prepare(profile, &install);
    }
    run_with_profile(false, prepare, |window, id, _| async move {
        let root = window
            .path()
            .app_local_data_dir()
            .map_err(|e| e.to_string())?;
        let data = root.join(r"Мой плеер\SealifyData");
        let downloads = data.join("Offline");
        if !root.ends_with(&id) || !downloads.is_dir() {
            return Err("Expected a library next to the player".into());
        }
        open_settings(&window, "services").await?;
        let expected = serde_json::json!(downloads);
        until(
            &window,
            &format!("one('[data-folder=downloads] .path')?.textContent==={expected}"),
        )
        .await?;
        let cache = data.join("WebCache");
        if !cache.is_dir() {
            return Err("Missing WebView2 disk cache in the test profile".into());
        }
        let expected = serde_json::json!(cache);
        until(
            &window,
            &format!("one('[data-folder=cache] .path')?.textContent==={expected}"),
        )
        .await?;
        if !cache.join("Cache_Data").is_dir() {
            return Err("WebView2 did not initialize the relocated disk cache".into());
        }
        if downloads
            .read_dir()
            .map_err(|e| e.to_string())?
            .next()
            .is_some()
        {
            return Err("Viewing settings wrote files to the library".into());
        }
        Ok(())
    });
}

#[test]
#[ignore = "requires Windows WebView2; isolated registry key outside Windows startup"]
fn desktop_autostart() {
    run_desktop(|window, _, _| async move {
        open_settings(&window, "services").await?;
        let off = ".autostart:enabled[aria-checked=false]";
        let on = ".autostart:enabled[aria-checked=true]";
        until(&window, &format!("click(one('{off}'))")).await?;
        until(&window, &format!("one('{on}')")).await?;
        window.reload().map_err(|e| e.to_string())?;
        until(&window, "one('.hero')").await?;
        open_settings(&window, "services").await?;
        until(&window, &format!("click(one('{on}'))")).await?;
        until(&window, &format!("one('{off}')")).await?;
        window.reload().map_err(|e| e.to_string())?;
        until(&window, "one('.hero')").await?;
        open_settings(&window, "services").await?;
        until(&window, &format!("one('{off}')")).await
    });
}

#[test]
#[ignore = "live public SoundCloud sign-in page; isolated WebView2, no credentials"]
fn desktop_soundcloud_site() {
    run_desktop(|window, id, _| async move {
        let root = window
            .path()
            .app_local_data_dir()
            .map_err(|e| e.to_string())?;
        if !root.ends_with(&id) || root.join("SoundCloudSite").exists() {
            return Err("Expected a fresh, isolated WebView2 profile".into());
        }
        open_settings(&window, "accounts").await?;
        let login = r#"click(one('.accounts [data-account=soundcloud] button[aria-label="Войти в SoundCloud"]:enabled'))"#;
        let idle = r#"one('[data-account=soundcloud] .status')?.textContent==='Вход на сайте' && !one('[data-account=soundcloud] .linked, [data-account=soundcloud] details[open]')"#;
        for _ in 0..2 {
            until(&window, login).await?;
            until(&window, idle).await?;
            let site = window
                .get_webview_window("soundcloud-site")
                .ok_or("Missing site window")?;
            until(&site, r#"location.origin==='https://soundcloud.com' && location.pathname==='/signin' && one('iframe[src^="https://secure.soundcloud.com/web-auth"]')?.clientHeight>100"#).await?;
            if !root.join("SoundCloudSite").is_dir() || root.join("SoundCloudProfile").exists() {
                return Err("Unexpected SoundCloud profile path".into());
            }
            until(&window, login).await?;
            until(&window, idle).await?;
            if window.webview_windows().len() != 2
                || window.get_webview_window("soundcloud-site").as_ref() != Some(&site)
            {
                return Err("Expected the same SoundCloud window".into());
            }
            site.close().map_err(|e| e.to_string())?;
            tokio::time::timeout(Duration::from_secs(5), async {
                while window.get_webview_window("soundcloud-site").is_some() {
                    tokio::time::sleep(Duration::from_millis(50)).await;
                }
            })
            .await
            .map_err(|_| "Site did not close")?;
        }
        Ok(())
    });
}

#[test]
#[ignore = "isolated WebView2, no credentials or playback"]
fn desktop_source_menu_and_profile() {
    run_desktop(|window, _, _| async move {
        until(&window, "click(one('header .search'))").await?;
        until(
            &window,
            "input && !one('[data-profile],.profileStrip') && click(one('.sourcePicker'))",
        )
        .await?;
        until(&window, "one('#source-menu:popover-open [data-service=yandex] svg path')?.getTotalLength()>0 && click(one('#source-menu [data-service=yandex]'))").await?;
        until(&window, "one('.sourcePicker')?.innerText.includes('Яндекс Музыка') && !one('.profileStrip') && click(one('nav button:nth-child(2)'))").await?;
        until(&window, "one('.library.index #library-queue-card') && !one('.library [data-profile],.profileStrip,.libraryTabs')").await?;
        open_settings(&window, "services").await?;
        until(&window, "['yandex','discord'].every(id=>{const p=one(`.accounts [data-logo-source=${id}] svg path`);return p?.getTotalLength()>0 && getComputedStyle(p).fill==='rgb(221, 96, 61)' && getComputedStyle(p).pointerEvents==='none'})").await?;
        until(
            &window,
            "click(one('.accounts [data-account=yandex] .profileLink'))",
        )
        .await?;
        until(&window, "one('.serviceProfile [data-account=yandex] .primaryLink:enabled') && !one('.profileStrip,.serviceProfile [data-profile],footer')").await?;
        println!(
            "Search, library and Yandex profile: no strip; source menu and account settings accessible"
        );
        Ok(())
    });
}

#[test]
#[ignore = "requires Windows WebView2; isolated settings, no SoundCloud account"]
fn desktop_account_settings() {
    run_desktop(|window, id, _| async move {
        let root = window
            .path()
            .app_local_data_dir()
            .map_err(|e| e.to_string())?;
        if !root.ends_with(&id) {
            return Err("Expected isolated settings".into());
        }
        open_settings(&window, "services").await?;
        until(
            &window,
            "click(one('.archive input:enabled:not(:checked)'))",
        )
        .await?;
        until(&window, "one('.archive input:enabled:checked')").await?;
        let flag = root.join("archive-auto-download");
        if !flag.is_file() {
            return Err("Missing Archive opt-in".into());
        }
        until(&window, "click(one('.archive input:checked'))").await?;
        until(&window, "one('.archive input:enabled:not(:checked)')").await?;
        if flag.exists() {
            return Err("Archive opt-in not cleared".into());
        }
        until(&window, "click(one('#settings-accounts'))").await?;
        until(&window, "one('.accounts [data-account=spotify]') && one('.accounts [data-account=yandex]') && one('.accounts [data-account=soundcloud]') && !one('.services')").await?;
        until(
            &window,
            r#"one('button[aria-label="Открыть SoundCloud в браузере"]:enabled') && click(one('.accounts [data-account=soundcloud] summary'))"#,
        )
        .await?;
        until(&window, "one('.accounts [data-account=soundcloud] .setup[role=status]') && !one('[data-account=soundcloud] input') && click(one('[data-account=soundcloud] .setupKeys:enabled'))").await?;
        until(&window, "one('[data-account=soundcloud] .status')?.textContent==='Вход на сайте' && one('[data-account=soundcloud] .primaryLink:enabled')").await?;
        until(
            &window,
            "!one('dialog[open],:popover-open,iframe,footer') && click(one('#settings-sound'))",
        )
        .await?;
        until(&window, "one('#band-0:enabled') && one('.eqHeader') && !one('.services,.appearance,.flowPanel,.frameGlass,.presets,input[type=color]')").await?;
        window
            .eval(
                r#"window.setLevels = levels=>{for(const [selector, level] of levels) {
          const input=document.querySelector(selector);
          input.value=level;
          input.dispatchEvent(new Event('input',{bubbles:true}));
          input.dispatchEvent(new Event('change',{bubbles:true}));
        }}; window.setLevels([['#band-0',6],['#preamp',-4]])"#,
            )
            .map_err(|e| e.to_string())?;
        until(&window, "one('.saveState svg') && one('.power').ariaChecked==='true' && one('#band-0').value==='6' && one('#preamp').value==='-4' && click(one('#settings-custom'))").await?;
        until(
            &window,
            "!one('.equalizer') && click(one('.appearance button[data-tone=dark]'))",
        )
        .await?;
        until(&window, "one('#sleeve-intensity').value==='100'").await?;
        window.eval("window.setLevels([['[data-glass-setting=radius]',24],['[data-glass-setting=blur]',12],['#animation-speed',150],['#sleeve-intensity',35]])").map_err(|e|e.to_string())?;
        until(&window, "one('.saveState svg') && getComputedStyle(one('#app')).clipPath.includes('round 24px') && document.documentElement.dataset.outline==='12:24'").await?;
        let bytes = std::fs::read(root.join("preferences.json")).map_err(|e| e.to_string())?;
        let value: serde_json::Value = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
        if value.get("accent").is_some()
            || value.get("custom").is_some()
            || value["equalizer"]["bands"][0] != 6
            || value["equalizer"]["preamp"] != -4
            || value["equalizer"]["enabled"] != true
            || value["glass"]["radius"] != 24
            || value["glass"]["tone"] != "dark"
            || value["animationSpeed"] != 150
            || value["sleeveIntensity"] != 35
        {
            return Err("Unexpected player preferences".into());
        }
        window.reload().map_err(|e| e.to_string())?;
        until(
            &window,
            "one('.hero') && click(one('nav button:nth-child(3)'))",
        )
        .await?;
        until(&window, "one('.power')?.ariaChecked==='true' && one('#band-0').value==='6' && one('#preamp').value==='-4' && click(one('#settings-custom'))").await?;
        until(&window, "one('[data-glass-setting=radius]')?.value==='24' && document.documentElement.dataset.outline==='12:24'").await?;
        until(
            &window,
            "one('#animation-speed').value==='150' && one('#sleeve-intensity').value==='35'",
        )
        .await?;
        until(&window, "document.documentElement.dataset.tone==='dark' && one('.appearance button[data-tone=dark]').ariaPressed==='true' && getComputedStyle(one('#app')).colorScheme==='dark'").await?;
        if windows_version::OsVersion::current().build >= 18362 {
            check_native_outline(&window, Some(24))?;
            until(&window, "click(one('.glassSwitch'))").await?;
            until(
                &window,
                "one('.saveState svg') && document.documentElement.dataset.outline==='0:24'",
            )
            .await?;
            check_native_outline(&window, None)?;
            until(&window, "click(one('.glassSwitch'))").await?;
            until(
                &window,
                "one('.saveState svg') && document.documentElement.dataset.outline==='12:24'",
            )
            .await?;
            check_native_outline(&window, Some(24))?;
        }
        Ok(())
    });
}

mod favorites;
mod file_metadata;
mod frame_pixels;
mod import_lists;
mod keylock;
mod listening;
mod logo_tap;
mod recommendations;
mod startup;
mod updates;

#[test]
#[ignore = "isolated WebView2; Wallpaper Engine running on the monitor with Sealify"]
fn desktop_wallpaper_cards() {
    run_desktop(|window, _, _| async move {
        open_settings(&window, "custom").await?;
        until(&window, r#"(() => {
            const cards = [...document.querySelectorAll('.materials[data-wallpaper=engine] canvas')];
            if (cards.length !== 3 || cards.some(c => getComputedStyle(c).opacity !== '1')) return false;
            const samples = cards.map(c => c.getContext('2d').getImageData(0,0,c.width,c.height).data);
            return samples[0].length === 512*288*4 && samples[0].some((n,i) => i%4 !== 3 && n > 0)
              && samples[0].every((n,i) => n === samples[1][i] && n === samples[2][i]);
        })()"#).await?;
        until(&window, "click(one('.fine'))").await?;
        until(&window, "one('#glass-preview:popover-open') && getComputedStyle(one('.landscape canvas')).visibility==='hidden'").await?;
        Ok(())
    });
}

fn check_notice_position(
    main: &WebviewWindow,
    popup: &WebviewWindow,
    anchor: &str,
) -> Result<(), String> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{GWL_EXSTYLE, GetWindowLongW, WS_EX_TOPMOST};
    let monitor = main
        .current_monitor()
        .map_err(|e| e.to_string())?
        .ok_or("Missing notice monitor")?;
    let area = monitor.work_area();
    let pos = popup.outer_position().map_err(|e| e.to_string())?;
    let size = popup.outer_size().map_err(|e| e.to_string())?;
    let right = area.position.x + area.size.width as i32 - pos.x - size.width as i32;
    let top = pos.y - area.position.y;
    let inset = (8.0 * monitor.scale_factor()).round() as i32;
    println!("Notice: {pos:?}, {size:?}, work area {area:?}, top {top}, right {right}");
    let dx = area.size.width as i32 - size.width as i32;
    let dy = area.size.height as i32 - size.height as i32;
    let (expected_right, expected_top) = match anchor {
        "topRight" => (inset, inset),
        "bottomLeft" => (dx - inset, dy - inset),
        "center" => (dx / 2, dy / 2),
        _ => return Err("Unknown test position".into()),
    };
    if (top - expected_top).abs() > 1 || (right - expected_right).abs() > 1 {
        return Err(format!("Notice is not at {anchor}"));
    }
    let hwnd = popup.hwnd().map_err(|e| e.to_string())?.0;
    // SAFETY: read the actual style of our own live test popup, not Tao's cached flags.
    let style = unsafe { GetWindowLongW(hwnd, GWL_EXSTYLE) } as u32;
    if style & WS_EX_TOPMOST == 0 {
        return Err("Windows did not place the notice above other windows".into());
    }
    if !popup.is_visible().map_err(|e| e.to_string())?
        || popup.is_focused().map_err(|e| e.to_string())?
    {
        return Err("Notice must be visible without taking focus".into());
    }
    Ok(())
}

#[test]
#[ignore = "isolated WebView2; silent screamer and persistent shortcut setting"]
fn desktop_screamer() {
    run_desktop(|window, _, _| async move {
        open_settings(&window, "custom").await?;
        until(&window, "one('.screamer') && !one('.screamerSetting')").await?;
        window
            .eval(
                r#"{
                    window.clipStarts=0;
                    const start=AudioBufferSourceNode.prototype.start;
                    AudioBufferSourceNode.prototype.start=function(...args){
                        window.clipStarts++;
                        window.clipDuration=this.buffer.duration;
                        return start.apply(this,args);
                    };
                }"#,
            )
            .map_err(|e| e.to_string())?;
        let shortcut = "window.dispatchEvent(new KeyboardEvent('keydown',{code:'KeyG',key:'п'}))";
        window.eval(shortcut).map_err(|e| e.to_string())?;
        until(&window, "one('.screamer:modal .picture')?.naturalWidth>0 && one('.screamer').offsetWidth===innerWidth && one('.screamer').offsetHeight===innerHeight").await?;
        until(&window, "Math.abs(window.clipDuration-7.38)<.02").await?;
        window
            .eval("window.initialPicture=document.querySelector('.screamer .picture').src")
            .map_err(|e| e.to_string())?;
        window.eval(shortcut).map_err(|e| e.to_string())?;
        until(&window, "window.clipStarts===2 && one('.screamer:modal .picture')?.naturalWidth>0 && one('.screamer .picture').src!==window.initialPicture && getComputedStyle(one('.screamer .picture')).objectFit==='fill'").await?;
        until(&window, "!one('.screamer[open]') && one('.saveState svg') && click(one('.screamerSetting[aria-checked=true]'))").await?;
        until(&window, "!one('.screamer') && one('.saveState svg') && one('.screamerSetting[aria-checked=false]')").await?;
        window.reload().map_err(|e| e.to_string())?;
        until(&window, "one('.hero') && !one('.startup')").await?;
        open_settings(&window, "custom").await?;
        until(
            &window,
            "!one('.screamer') && click(one('.screamerSetting[aria-checked=false]'))",
        )
        .await?;
        until(&window, "one('.screamer') && one('.saveState svg')").await?;
        window.eval(shortcut).map_err(|e| e.to_string())?;
        until(&window, "click(one('.screamer:modal button'))").await?;
        until(
            &window,
            "!one('.screamer img') && one('#settings-custom[aria-selected=true]')",
        )
        .await?;
        Ok(())
    });
}

#[test]
#[ignore = "isolated WebView2; real zoom, compact viewport and preferences reload"]
fn desktop_ui_scale() {
    run_desktop(|window, _, _| async move {
        open_settings(&window, "custom").await?;
        until(&window, "one('#ui-scale:enabled')?.value==='100'").await?;
        let original = window.inner_size().map_err(|e| e.to_string())?;
        window
            .eval(
                r#"{
            window.initialWidth=innerWidth;
            const scale=document.querySelector('#ui-scale');
            scale.value='125';scale.dispatchEvent(new Event('change',{bubbles:true}));
        }"#,
            )
            .map_err(|e| e.to_string())?;
        until(&window, "one('.saveState svg') && one('#ui-scale').value==='125' && Math.abs(innerWidth*1.25-window.initialWidth)<2 && one('header').scrollWidth<=innerWidth+1").await?;
        if window.inner_size().map_err(|e| e.to_string())? != original {
            return Err("Zoom resized the outer frame".into());
        }
        window.reload().map_err(|e| e.to_string())?;
        until(&window, "one('.hero') && !one('.startup')").await?;
        open_settings(&window, "custom").await?;
        until(&window, "one('#ui-scale')?.value==='125' && document.documentElement.style.getPropertyValue('--ui-zoom')==='1.25'").await?;
        window
            .set_size(tauri::LogicalSize::new(700, 540))
            .map_err(|e| e.to_string())?;
        until(&window, "one('.scaleSetting [role=status]') && one('#ui-scale').value==='125' && Math.abs(innerWidth-700)<=1 && one('.caption .close').getBoundingClientRect().right<=innerWidth").await?;
        window.set_size(original).map_err(|e| e.to_string())?;
        until(&window, "!one('.scaleSetting [role=status]') && document.documentElement.style.getPropertyValue('--ui-zoom')==='1.25'").await?;
        window
            .eval("window.dispatchEvent(new KeyboardEvent('keydown',{code:'Digit0',ctrlKey:true}))")
            .map_err(|e| e.to_string())?;
        until(&window, "one('.saveState svg') && one('#ui-scale').value==='100' && document.documentElement.style.getPropertyValue('--ui-zoom')==='1'").await?;
        Ok(())
    });
}

#[test]
#[ignore = "two isolated WebView2 windows, silent local playback and notice controls"]
fn desktop_track_notice() {
    run_desktop(|window, _, _| async move {
        open_settings(&window, "notifications").await?;
        until(&window, "click(one('[data-design=poster]'))").await?;
        until(
            &window,
            "!one('.trackNotice:not(.sample)') && one('.saveState svg') && !document.hidden",
        )
        .await?;
        let popup = tokio::time::timeout(Duration::from_secs(8), async {
            loop {
                if let Some(popup) = window.get_webview_window(super::notice::LABEL) {
                    break popup;
                }
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        })
        .await
        .map_err(|_| "Missing desktop preview")?;
        until(&popup, "one('#notice-window .desktop[data-look=poster][data-wave=bottom][data-buttons=under]') && !one('footer')").await?;
        until(
            &popup,
            "Math.abs(one('.desktop').getBoundingClientRect().width-357.5)<2",
        )
        .await?;
        check_notice_position(&window, &popup, "topRight")?;
        until(&window, r#"click(one('[data-notice-scale="150"]'))"#).await?;
        until(&popup, "Math.abs(one('.desktop').getBoundingClientRect().width-429)<2 && one('.dismiss').getBoundingClientRect().right<=innerWidth").await?;
        check_notice_position(&window, &popup, "topRight")?;
        until(&window, "click(one('[data-phase=exit]'))").await?;
        until(&window, "click(one('.motions [data-motion=cascade]'))").await?;
        until(
            &window,
            "click(one('.options [data-notice-accent=palette]'))",
        )
        .await?;
        until(&popup, "one('.desktop[data-cover-accent=palette]')").await?;
        popup.eval("document.querySelector('.desktop .keys button').dispatchEvent(new MouseEvent('contextmenu',{bubbles:true,cancelable:true}))").map_err(|e|e.to_string())?;
        until(
            &window,
            "click(one('.piecePanel:popover-open[data-settings-piece=keys] [data-large-keys]'))",
        )
        .await?;
        until(&popup, "one('.desktop .keys.large')").await?;
        until(&window, "click(one('.piecePanel .icon'))").await?;
        until(
            &window,
            "!one('.piecePanel:popover-open') && click(one('.noticeSettings .details'))",
        )
        .await?;
        until(&window, "one('dialog[open] [data-position=wave]')").await?;
        window.eval(r#"for(const [selector,value] of [['[data-position=wave]','cover'],['[data-position=buttons]','middle']]) {
            const field=document.querySelector(selector);field.value=value;field.dispatchEvent(new Event('change',{bubbles:true}));
        }"#).map_err(|e|e.to_string())?;
        until(
            &window,
            "one('.saveState svg') && one('.motions [data-motion=cascade]').ariaPressed==='true' && click(one('.noticeSettings dialog .icon'))",
        )
        .await?;
        until(
            &popup,
            "one('.desktop[data-wave=cover][data-buttons=middle]') && click(one('.dismiss'))",
        )
        .await?;
        until(&popup, "!one('.trackNotice')").await?;
        window.reload().map_err(|e| e.to_string())?;
        until(&window, "one('.hero') && !one('.startup')").await?;
        open_settings(&window, "notifications").await?;
        until(&window, "click(one('[data-phase=exit]'))").await?;
        until(&window, "one('[data-design=poster]').ariaPressed==='true' && one('.motions [data-motion=cascade]').ariaPressed==='true' && one('[data-position=wave]').value==='cover' && one('[data-position=buttons]').value==='middle' && one('[data-large-keys]').ariaChecked==='true' && one('.options [data-notice-accent=palette]').ariaPressed==='true'").await?;
        until(
            &window,
            r#"one('[data-notice-scale="150"]').ariaPressed==='true'"#,
        )
        .await?;
        let sample = super::imports::tests::samples();
        *window
            .state::<super::imports::Imports>()
            .selection
            .lock()
            .unwrap() = Some(vec![sample.0.join("Файл.WAV"), sample.0.join("Album")]);
        until(&window, "click(one('nav button:nth-child(2)'))").await?;
        until(&window, "click(one('#library-import'))").await?;
        until(&window, "click(one('[data-import=files]'))").await?;
        until(
            &window,
            "document.querySelectorAll('.importPanel .track').length===2",
        )
        .await?;
        window.minimize().map_err(|e| e.to_string())?;
        until(
            &window,
            "document.hidden && click(one('.importPanel .trackPlay'))",
        )
        .await?;
        until(&window, "one('footer .toggle')?.title==='Пауза' && (window.firstTitle=one('footer .song').title,true)").await?;
        until(&popup, "one('#notice-window .desktop[data-look=poster][data-wave=cover][data-buttons=middle]') && !one('footer') && click(one('.keys button:nth-child(2)'))").await?;
        check_notice_position(&window, &popup, "topRight")?;
        until(
            &window,
            "document.hidden && one('footer .toggle').title==='Воспроизвести'",
        )
        .await?;
        until(
            &popup,
            "one('.trackNotice.paused') && click(one('.keys button:last-child'))",
        )
        .await?;
        until(&window, "document.hidden && one('footer .song').title!==window.firstTitle && one('footer .toggle').title==='Пауза'").await?;
        until(
            &popup,
            "one('.trackNotice:not(.paused)') && click(one('.dismiss'))",
        )
        .await?;
        until(&popup, "!one('.trackNotice')").await?;
        until(
            &window,
            "document.hidden && +clock.value>200 && click(one('footer .toggle'))",
        )
        .await?;
        until(&window, "one('footer .toggle').title==='Воспроизвести'").await?;
        if popup.is_visible().map_err(|e| e.to_string())? {
            return Err("Closed desktop notice still intercepts clicks".into());
        }
        until(&window, "click(one('footer .skip'))").await?;
        until(&popup, "one('.desktop .trackTitle') && !document.hidden").await?;
        until(&popup, "!one('.trackNotice')").await?;
        until(&window, "document.hidden && +clock.value>4500").await?;
        if popup.is_visible().map_err(|e| e.to_string())? {
            return Err("Desktop notice remained visible after its timeout".into());
        }
        window.unminimize().map_err(|e| e.to_string())?;
        until(
            &window,
            "!document.hidden && !one('.trackNotice:not(.sample)') && click(one('footer .skip'))",
        )
        .await?;
        until(&popup, "one('.desktop .trackTitle') && !document.hidden").await?;
        check_notice_position(&window, &popup, "topRight")?;
        open_settings(&window, "notifications").await?;
        until(&window, "click(one('[data-mode=always]'))").await?;
        until(&popup, "one('.desktop.pinned')").await?;
        window.eval("{const field=document.querySelector('.anchor select');field.value='bottomLeft';field.dispatchEvent(new Event('change',{bubbles:true}));}").map_err(|e|e.to_string())?;
        until(&window, "click(one('.noticeSettings .details'))").await?;
        until(&window, "click(one('dialog[open] [data-show-wave]'))").await?;
        until(&window, "click(one('.noticeSettings dialog .icon'))").await?;
        until(
            &popup,
            "one('.desktop.pinned[data-wave=off]') && !one('canvas')",
        )
        .await?;
        check_notice_position(&window, &popup, "bottomLeft")?;
        window.eval("{const field=document.querySelector('.anchor select');field.value='center';field.dispatchEvent(new Event('change',{bubbles:true}));}").map_err(|e|e.to_string())?;
        until(
            &window,
            "one('.saveState svg') && click(one('footer .toggle'))",
        )
        .await?;
        until(&popup, "one('.desktop.pinned.paused')").await?;
        window.minimize().map_err(|e| e.to_string())?;
        until(&window, "document.hidden").await?;
        until(&popup, "!document.hidden && one('.desktop.pinned.paused') && !one('.countdown').getAnimations().length").await?;
        check_notice_position(&window, &popup, "center")?;
        until(&popup, "click(one('.keys button:last-child'))").await?;
        until(
            &popup,
            "one('.desktop.pinned:not(.paused)') && !one('canvas')",
        )
        .await?;
        until(&window, "document.hidden && +clock.value>5200").await?;
        check_notice_position(&window, &popup, "center")?;
        window.unminimize().map_err(|e| e.to_string())?;
        until(&window, "!document.hidden && click(one('footer .toggle'))").await?;
        until(&popup, "one('.desktop.pinned.paused')").await?;
        window.reload().map_err(|e| e.to_string())?;
        until(&window, "one('.hero') && !one('.startup')").await?;
        open_settings(&window, "notifications").await?;
        until(&window, "one('[data-mode=always]').ariaPressed==='true' && one('.anchor select').value==='center' && one('[data-show-wave]').ariaChecked==='false'").await?;
        until(&window, "click(one('nav button:nth-child(2)'))").await?;
        until(&window, "click(one('#library-playlists'))").await?;
        until(&window, "click(one('#library-tracks'))").await?;
        until(&window, "click(one('#library-content .trackPlay'))").await?;
        until(&popup, "one('.desktop.pinned[data-wave=off]:not(.paused)')").await?;
        check_notice_position(&window, &popup, "center")?;
        open_settings(&window, "notifications").await?;
        until(&window, "click(one('[data-mode=off]'))").await?;
        until(&popup, "!one('.trackNotice')").await?;
        Ok(())
    });
}

#[test]
#[ignore = "isolated WebView2, silent local playback across minimize and restore"]
fn desktop_minimize_playback() {
    run_desktop(|window, _, _| async move {
        let sample = super::imports::tests::samples();
        *window
            .state::<super::imports::Imports>()
            .selection
            .lock()
            .unwrap() = Some(vec![sample.0.join("Файл.WAV"), sample.0.join("Album")]);
        until(&window, "click(one('nav button:nth-child(2)'))").await?;
        until(&window, "click(one('#library-import'))").await?;
        until(&window, "click(one('[data-import=files]'))").await?;
        until(&window, "document.querySelectorAll('.importPanel .track').length===2 && click(one('.importPanel .trackPlay'))").await?;
        until(
            &window,
            "clock && +clock.value>100 && one('.wave path') && click(one('#library-playlists'))",
        )
        .await?;
        for round in 0..3 {
            until(&window, "!document.hidden && (window.before=+clock.value,window.transport=one('footer'),true)").await?;
            if round == 0 {
                until(&window, "click(one('.caption button'))").await?;
            } else {
                window.minimize().map_err(|e| e.to_string())?;
            }
            tokio::time::sleep(Duration::from_millis(600)).await;
            if !window.is_minimized().map_err(|e| e.to_string())? {
                return Err("Window failed to minimize".into());
            }
            let (tx, rx) = tokio::sync::oneshot::channel();
            window
                .with_webview(move |webview| {
                    let mut visible = windows_core::BOOL::default();
                    // SAFETY: called on the WebView2 owner thread with a live output.
                    let result = unsafe { webview.controller().IsVisible(&mut visible) };
                    let _ = tx.send(result.map(|_| visible.as_bool()));
                })
                .map_err(|e| e.to_string())?;
            let visible = rx
                .await
                .map_err(|e| e.to_string())?
                .map_err(|e| e.to_string())?;
            if visible {
                return Err("WebView2 controller still visible while minimized".into());
            }
            until(&window, "document.hidden").await?;
            window.unminimize().map_err(|e| e.to_string())?;
            until(&window, "!document.hidden && one('footer')===window.transport && +clock.value>=window.before+450 && one('.toggle').title==='Пауза'").await?;
        }
        until(&window, "(window.firstTitle=one('footer .song').title,clock.value=clock.max-1400,clock.dispatchEvent(new Event('change',{bubbles:true})),true)").await?;
        until(
            &window,
            "+clock.value>=clock.max-1400 && click(one('.caption button'))",
        )
        .await?;
        until(&window, "document.hidden && one('footer .song').title!==window.firstTitle && one('.toggle').title==='Пауза' && +clock.value>0").await?;
        let popup = window
            .get_webview_window(super::notice::LABEL)
            .ok_or("No desktop notice on auto-advance")?;
        until(
            &popup,
            "!document.hidden && one('.desktop .trackTitle')?.textContent==='В папке'",
        )
        .await?;
        check_notice_position(&window, &popup, "topRight")?;
        until(&window, "!one('.wave path') && one('.wave .rail')").await?;
        window.unminimize().map_err(|e| e.to_string())?;
        until(
            &window,
            "!document.hidden && one('.wave path') && click(one('.toggle'))",
        )
        .await?;
        until(&window, "one('.toggle').title==='Воспроизвести'").await?;
        Ok(())
    });
}

#[test]
#[ignore = "isolated WebView2 window; tests position, size and title bar controls"]
fn desktop_window_movement() {
    run_desktop(|window, _, _| async move {
        check_window(&window, false).await?;
        let blur = windows_version::OsVersion::current().build >= 18362;
        if blur {
            open_settings(&window, "custom").await?;
            until(
                &window,
                "one('.appearance [data-glass-setting=blur]:enabled')",
            )
            .await?;
            window
                .eval(
                    r#"{
                const slider = document.querySelector('.appearance [data-glass-setting=blur]');
                slider.value=15;
                slider.dispatchEvent(new Event('input',{bubbles:true}));
                slider.dispatchEvent(new Event('change',{bubbles:true}));
            }"#,
                )
                .map_err(|e| e.to_string())?;
            check_window(&window, true).await?;
        }
        until(&window, "one('header').dataset.tauriDragRegion==='deep' && getComputedStyle(one('header')).webkitAppRegion!=='drag' && !one('header button[data-tauri-drag-region]')").await?;
        let original = window.outer_position().map_err(|e| e.to_string())?;
        let size = window.inner_size().map_err(|e| e.to_string())?;
        let start = Instant::now();
        for i in (0..24).chain((0..24).rev()) {
            let pos = tauri::PhysicalPosition::new(original.x + i * 3, original.y + i);
            window.set_position(pos).map_err(|e| e.to_string())?;
            if window.outer_position().map_err(|e| e.to_string())? != pos {
                return Err("Window did not reach the requested position".into());
            }
        }
        println!(
            "48 window moves and position reads in {:?}",
            start.elapsed()
        );
        if window.inner_size().map_err(|e| e.to_string())? != size {
            return Err("Moving the window changed the viewport size".into());
        }
        check_native_outline(&window, blur.then_some(28))
    });
}

#[test]
#[ignore = "public artist search with spaces and typos, isolated WebView2, no playback"]
fn desktop_artist_search_priority() {
    run_desktop(|window, _, _| async move {
        until(&window, "click(one('header .search'))").await?;
        for term in [
            "destroy the system",
            "destory the system",
            "destroythesystem",
        ] {
            let start = Instant::now();
            until(&window, &format!("input && (input.value='{term}',input.dispatchEvent(new Event('input',{{bubbles:true}})),true)")).await?;
            until(
                &window,
                r#"one('.artistResults .artistCard')?.title.toLowerCase()==='destroythesystem' && one('.artistResults .artistCard small')?.textContent==='@destroythesystemxd' && !one('footer')"#,
            )
            .await?;
            println!(
                "{term}: @destroythesystemxd first after {:?}",
                start.elapsed()
            );
            if term == "destroy the system" {
                until(&window, "one('.artistResults ~ section[aria-label=Альбомы]') && one('.artistResults ~ section .hit') && one('.artistResults .artistCard small')?.textContent==='@destroythesystemxd'").await?;
            }
        }
        until(&window, "click(one('.artistResults .artistCard'))").await?;
        until(&window, "one('.artistHero h1')?.textContent.toLowerCase()==='destroythesystem' && one('.profileTabs') && !one('footer')").await?;
        Ok(())
    });
}

#[test]
#[ignore = "isolated WebView2, keyboard layout, typo and public artist search, no playback"]
fn desktop_smart_search() {
    run_desktop(|window, _, _| async move {
        until(&window, "click(one('header .search'))").await?;
        for term in ["vbcnth vjlthfnjh", "мистер модертор"] {
            until(&window, &format!("input && (input.value='{term}',input.dispatchEvent(new Event('input',{{bubbles:true}})),true)")).await?;
            until(&window, &format!("input.value==='{term}' && one('.searchCorrection bdi')?.textContent==='мистер модератор' && one('.artistCard small')?.textContent==='@mrmoderator' && row('занозы') && !one('footer')")).await?;
        }
        until(&window, "input && (input.value='говно',input.dispatchEvent(new Event('input',{bubbles:true})),true)").await?;
        until(&window, "one('.artistCard small')?.textContent==='@nefudrr' && one('.hit .trackName')?.dataset.source==='soundcloud' && one('.hit .artistLink')?.textContent.toLowerCase().includes('nefudrr') && !one('footer')").await?;
        until(&window, "click(one('.artistCard'))").await?;
        until(&window, "one('.artistHero h1')?.textContent.toLowerCase().includes('nefudrr') && !one('footer')").await?;
        Ok(())
    });
}

#[test]
#[ignore = "live SoundCloud @title and namesake profile in isolated WebView2"]
fn desktop_at_title_search() {
    run_desktop(|window, _, _| async move {
        until(&window, "click(one('header .search'))").await?;
        until(&window, "input && (input.value='@stalkers',input.dispatchEvent(new Event('input',{bubbles:true})),true)").await?;
        until(&window, "one('.artistCard small')?.textContent==='@stalkers' && row('@stalkers - tewiq, alicecrime, ak0 (speed up)')?.dataset.source==='soundcloud'").await?;
        until(&window, r#"one('section[aria-label="Результаты поиска"][aria-busy=false]') && input.value==='@stalkers' && [...document.querySelectorAll('.hit .trackName')].every(el=>el.title.toLowerCase().includes('@stalkers')) && !one('footer')"#).await?;
        println!("@stalkers: SoundCloud profile and literal speed up recording, no playback");
        Ok(())
    });
}

#[test]
#[ignore = "isolated WebView2: live artist charts and popularity sort, no playback"]
fn desktop_artist_popularity() {
    run_desktop(|window, _, _| async move {
        until(&window, "click(one('header .search'))").await?;
        until(&window, "input && (input.value='bleood',input.dispatchEvent(new Event('input',{bubbles:true})),true)").await?;
        until(
            &window,
            r#"click(one('.artistResults .artistCard[title="bleood"]'))"#,
        )
        .await?;
        until(&window, "click([...document.querySelectorAll('.profileTabs button')].find(b=>b.textContent==='Треки'))").await?;
        until(&window, "(() => {const s=one('.trackSort select');if(!s)return false;s.value='popularity';s.dispatchEvent(new Event('change',{bubbles:true}));return true})()").await?;
        until(&window, r#"!one('.popularityBar .spin') && one('.popularityBar [data-logo-source=apple]') && one('.popularityBar [data-logo-source=yandex]') && click(one('.popularityBar [data-logo-source=yandex]').closest('button'))"#).await?;
        until(&window, "one('.track .popularityBadge')?.title.includes('Яндекс Музыка') && one('.track .popularityBadge').innerText.includes('№1') && !one('footer')").await?;
        until(
            &window,
            "click(one('.popularityBar [data-logo-source=apple]').closest('button'))",
        )
        .await?;
        until(&window, "one('.track .popularityBadge')?.title.includes('Apple Music') && one('.track .popularityBadge').innerText.includes('№1')").await?;
        until(
            &window,
            "click(one('.popularityBar [data-logo-source=soundcloud]')?.closest('button'))",
        )
        .await?;
        until(&window, "one('.track .popularityBadge')?.title.includes('SoundCloud') && one('.track .popularityBadge').title.includes('прослушивания:') && !one('footer')").await?;
        until(&window, "click(one('.popularityBar button'))").await?;
        until(
            &window,
            "one('.track .popularityBadge .metric:nth-child(2)') && !one('footer')",
        )
        .await?;
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        window.eval_with_callback(r#"({sources:document.querySelector('.popularityBar').innerText,first:Array.from(document.querySelectorAll('main .track'),t=>[t.querySelector('strong').innerText,t.querySelector('.popularityBadge')?.title]).slice(0,4)})"#,move |s|{let _=tx.send(s);}).map_err(|e|e.to_string())?;
        println!("Artist popularity: {:?}", rx.recv().await);
        Ok(())
    });
}

#[test]
#[ignore = "live SoundCloud song searches, isolated WebView2 and no playback"]
fn desktop_song_search() {
    run_desktop(|window, _, _| async move {
        until(&window, "click(one('header .search'))").await?;
        for (term, title) in [
            ("Кино — Группа крови", "группа крови"),
            ("Скриптонит положение", "положение"),
            ("Земфира Искала", "искала"),
            ("Звезда по имени Солнце", "звезда по имени солнце"),
        ] {
            let start = Instant::now();
            until(&window, &format!("input && (input.value='{term}',input.dispatchEvent(new Event('input',{{bubbles:true}})),true)")).await?;
            until(&window, &format!("!one('footer') && one('.hit .trackName')?.title.toLowerCase().includes('{title}')")).await?;
            println!("{term}: first playable match after {:?}", start.elapsed());
        }
        until(&window, "input && (input.value='bleood',input.dispatchEvent(new Event('input',{bubbles:true})),true)").await?;
        until(
            &window,
            "one('.artistResults .artistCard')?.title==='bleood' && one('.artistResults .artistCard small')?.textContent==='@bleoodbath' && row('she loves me i hate her')?.dataset.source==='soundcloud' && !one('footer')",
        )
        .await?;
        Ok(())
    });
}

#[test]
#[ignore = "live SoundCloud and WebView2; requires an audio device, output muted"]
fn desktop_online_to_native() {
    run_desktop(exercise);
}

#[test]
#[ignore = "isolated WebView2, live publisher MP3, muted playback + cancel, retry and offline reuse"]
fn desktop_soundcloud_warm_save() {
    use crate::{library, network};
    use sealify_core::{Action, Player, Prepared};
    use std::sync::Mutex;
    use tauri::ipc::Channel;
    run_desktop(|window, id, _| async move {
        until(&window, "one('main[aria-busy=false]')").await?;
        let app = window.app_handle();
        let profile = app.path().app_local_data_dir().map_err(|e| e.to_string())?;
        assert!(profile.ends_with(&id));
        let page = "https://soundcloud.com/sulvyr/toxic-dope17-p-nxtty";
        let dir = library::folder(app, page)?;
        let track: library::Track = serde_json::from_value(serde_json::json!({
            "url":page, "title":"Test", "artist":"Test"
        }))
        .unwrap();
        let player = app.state::<Mutex<Player>>();
        let audio = app.state::<network::Network>();
        player.lock().unwrap().control(Action::Volume(0))?;
        network::warm_audio(app.clone(), page.into(), Some(true), None, app.state()).await?;
        assert!(!dir.exists());
        let before = audio.prime_hits();
        let start = Instant::now();
        let ticket = network::load_audio(
            window.clone(),
            app.clone(),
            page.into(),
            0,
            None,
            app.state(),
        )
        .await?;
        assert_eq!(audio.prime_hits(), before + 1);
        let state =
            network::start_audio(app.clone(), ticket, false, None, app.state(), app.state())
                .await?;
        assert!(state.playing && state.volume == 0 && audio.has_publisher_media(page));
        while player.lock().unwrap().control(Action::Status)?.position_ms == 0 {
            tokio::task::yield_now().await;
            assert!(start.elapsed() < Duration::from_secs(5));
        }
        let elapsed = start.elapsed();
        let cancel = Channel::new(move |body| {
            if body.deserialize::<u8>().unwrap() > 0 {
                library::transfers::cancel_download(801);
            }
            Ok(())
        });
        let result = library::download_track(
            app.clone(),
            track.clone(),
            None,
            None,
            cancel,
            None,
            Some(801),
        )
        .await;
        assert_eq!(result.err().as_deref(), Some("Загрузка отменена"));
        assert!(library::audio_file(&dir).is_none());
        assert!(
            !std::fs::read_dir(&dir)
                .unwrap()
                .flatten()
                .any(|f| f.path().extension().is_some_and(|ext| ext == "part"))
        );
        assert!(player.lock().unwrap().control(Action::Status)?.playing);
        let save = |request| {
            library::download_track(
                app.clone(),
                track.clone(),
                None,
                None,
                Channel::new(|_| Ok(())),
                None,
                Some(request),
            )
        };
        let (a, b) = futures_util::future::join(save(802), save(803)).await;
        a?;
        b?;
        assert!(player.lock().unwrap().control(Action::Status)?.playing);
        player.lock().unwrap().control(Action::Stop)?;
        audio.stop();
        let path = library::audio_file(&dir).ok_or("saved MP3 missing")?;
        assert_eq!(path.file_name().unwrap(), "audio.mp3");
        let modified = path.metadata().unwrap().modified().unwrap();
        save(804).await?;
        assert_eq!(path.metadata().unwrap().modified().unwrap(), modified);
        assert_eq!(library::saved_tracks(app.clone()).await?.len(), 1);
        Prepared::open(&path, Duration::from_secs(30))?;
        println!(
            "Prepared RSS decoder to advancing clock {elapsed:?}; cancel during play, cleanup, concurrent retry, offline reuse and seek OK"
        );
        Ok(())
    });
}

#[test]
#[ignore = "isolated WebView2, muted local WAV and simulated Discord named pipe"]
fn desktop_discord_link() {
    use super::discord::tests::{linked_rpc, next_activity, switch_app};
    run_desktop(|window, id, _| async move {
        let root = window
            .path()
            .app_local_data_dir()
            .map_err(|e| e.to_string())?;
        if !root.ends_with(&id) {
            return Err("Expected an isolated Discord profile".into());
        }
        open_settings(&window, "services").await?;
        let link = r#".accounts .discordLink[aria-label="Привязать Discord"]:enabled"#;
        let unlink = r#".accounts .discordLink[aria-label="Отвязать Discord"]:enabled"#;
        until(&window, &format!("click(one('{unlink}'))")).await?;
        until(
            &window,
            &format!("one('{link}') && click(one('nav button:nth-child(2)'))"),
        )
        .await?;
        until(&window, "click(one('#library-import'))").await?;
        let sample = super::imports::tests::samples();
        *window
            .state::<super::imports::Imports>()
            .selection
            .lock()
            .unwrap() = Some(vec![sample.0.join("Файл.WAV")]);
        window
            .eval("window.dispatchEvent(new KeyboardEvent('keydown',{code:'KeyM'}))")
            .map_err(|e| e.to_string())?;
        until(&window, "click(one('[data-import=files]'))").await?;
        until(&window, "click(one('.importPanel .trackPlay'))").await?;
        until(
            &window,
            "Number(clock?.value)>250 && click(one('footer .toggle'))",
        )
        .await?;
        until(&window, "one('.toggle').title==='Воспроизвести'").await?;

        open_settings(&window, "services").await?;
        let action = format!("!one('header .discordLink') && click(one('{link}'))");
        let click = until(&window, &action);
        let (server, clicked) = tokio::time::timeout(
            Duration::from_secs(10),
            futures_util::future::join(linked_rpc(), click),
        )
        .await
        .map_err(|_| "No Discord activity after link")?;
        clicked?;
        let mut server = server.map_err(|e| e.to_string())?;
        let mut card = next_activity(&mut server)
            .await
            .map_err(|e| e.to_string())?;
        if card["details"] != "Файл"
            || card.get("buttons").is_some()
            || card.get("details_url").is_some()
            || !card["state"]
                .as_str()
                .is_some_and(|s| s.starts_with("⏸ На паузе"))
        {
            return Err(format!("Expected the paused local file, got {card}"));
        }
        let file = root.join("discord-account.json");
        if !file.is_file() {
            return Err("Discord link was not saved".into());
        }
        until(
            &window,
            &format!(
                "one('{unlink}')?.title.includes('@listener') && click(one('#settings-custom'))"
            ),
        )
        .await?;
        let (classic, variants) = super::discord::VOICE_APPS.split_first().unwrap();
        for &(logo, app_id) in variants.iter().chain([classic]) {
            let key = logo.asset();
            let selector = match key.strip_prefix("sealify_") {
                Some(name) => format!("[data-logo-target=taskbar] [data-logo={name}]"),
                None => "[data-logo-target=taskbar] [data-logo=classic]".to_owned(),
            };
            until(&window, &format!("click(one('{selector}'))")).await?;
            switch_app(&mut server, app_id)
                .await
                .map_err(|e| e.to_string())?;
            let updated = next_activity(&mut server)
                .await
                .map_err(|e| e.to_string())?;
            card["assets"]["large_image"] = key.into();
            if updated != card {
                return Err(format!(
                    "Expected only the badge to change to {key}, got {updated}"
                ));
            }
        }
        until(&window, "click(one('#settings-services'))").await?;
        until(&window, "one('.discord[aria-checked=true]')").await?;
        until(&window, &format!("click(one('{unlink}'))")).await?;
        until(&window, &format!("one('{link}')")).await?;
        if file.exists() {
            return Err("Discord account left on disk after unlink".into());
        }
        Ok(())
    });
}

#[test]
#[ignore = "live RSS and album metadata, muted output with captured Discord activity"]
fn desktop_discord_album() {
    run_desktop(|window, _, mut presence| async move {
        until(&window, "click(one('header .search'))").await?;
        window
            .eval("window.dispatchEvent(new KeyboardEvent('keydown',{code:'KeyM'}))")
            .map_err(|e| e.to_string())?;
        until(&window, "input && (input.value='@bleoodbath',input.dispatchEvent(new Event('input',{bubbles:true})),true)").await?;
        until(&window, "!one('footer') && play('codiene tears')").await?;
        until(&window, "one('footer .song').title==='codiene tears' && one('.volume').value==='0' && Number(clock.value)>250").await?;
        tokio::time::timeout(
            Duration::from_secs(18),
            presence.wait_for(|activity| {
                activity.as_ref().is_some_and(|a| {
                    a["name"] == "bleood"
                        && a["details"] == "codiene tears"
                        && a["state"] == "PROTAGONIST"
                        && a["timestamps"]["start"].is_number()
                        && a["buttons"][0]["url"]
                            == "https://soundcloud.com/bleoodbath/codiene-tears-3"
                })
            }),
        )
        .await
        .map_err(|_| "Missing PROTAGONIST in Discord activity")?
        .map_err(|e| e.to_string())?;
        expect_status(&mut presence, "codiene tears", false).await?;
        println!("Captured Discord: bleood / codiene tears / PROTAGONIST; one track button");
        until(&window, "click(one('.toggle'))").await?;
        expect_status(&mut presence, "codiene tears", true).await?;
        if !presence.borrow().as_ref().unwrap()["state"]
            .as_str()
            .unwrap()
            .ends_with(" · PROTAGONIST")
        {
            return Err("Album missing while paused".into());
        }
        until(&window, "click(one('.toggle'))").await?;
        expect_status(&mut presence, "codiene tears", false).await?;
        if presence.borrow().as_ref().unwrap()["state"] != "PROTAGONIST" {
            return Err("Album missing on resume".into());
        }
        until(&window, "play('yung vocaloid')").await?;
        until(
            &window,
            "one('footer .song').title==='yung vocaloid' && Number(clock.value)>250",
        )
        .await?;
        tokio::time::timeout(
            Duration::from_secs(6),
            presence.wait_for(|activity| {
                activity.as_ref().is_some_and(|a| {
                    a["details"] == "yung vocaloid"
                        && a["state"] == "haunted hills"
                        && a["buttons"][0]["url"]
                            != "https://soundcloud.com/bleoodbath/codiene-tears-3"
                })
            }),
        )
        .await
        .map_err(|_| "Missing second album")?
        .map_err(|e| e.to_string())?;
        expect_status(&mut presence, "yung vocaloid", false).await?;
        println!("Pause, resume and next release: bleood / yung vocaloid / haunted hills");
        Ok(())
    });
}

#[test]
#[ignore = "live public VK, YouTube and Yandex embeds, isolated profile, muted playback"]
fn desktop_service_controls() {
    run_desktop(|window, _, _| async move {
        for (source, link) in [
            ("vk", "https://vk.ru/music/playlist/-147845620_5"),
            ("ytmusic", "https://music.youtube.com/watch?v=BnPSlU0EimI"),
        ] {
            open_settings(&window, "services").await?;
            until(&window,&format!("(() => {{const s=one('select[data-playback]:enabled'); if(!s) return false; s.value='{source}'; s.dispatchEvent(new Event('change',{{bubbles:true}}));return true}})()")).await?;
            until(&window, "click(one('header .search'))").await?;
            until(&window,&format!("input && (input.value='{link}',input.dispatchEvent(new Event('input',{{bubbles:true}})),true)")).await?;
            until(&window,&format!("one('.publication[data-provider={source}] .hit') && click(one('.publication .trackPlay'))")).await?;
            until(&window,&format!("one('.serviceFrame iframe') && one('.hit.current .trackName')?.dataset.source==='{source}' && Number(clock.value)>350 && click(one('footer .toggle'))")).await?;
            until(
                &window,
                "one('.toggle').title==='Воспроизвести' && (window.at=Number(clock.value),true)",
            )
            .await?;
            until(&window, "click(one('footer .toggle'))").await?;
            until(
                &window,
                "one('.serviceFrame iframe') && Number(clock.value)>window.at+400",
            )
            .await?;
            println!("{source}: embed playing, pause/resume and clock OK");
            until(&window, "click(one('.serviceFrame button:last-child'))").await?;
            until(&window, "!one('.serviceFrame iframe')").await?;
        }
        open_settings(&window, "services").await?;
        until(&window,"(() => {const s=one('select[data-playback]:enabled'); if(!s) return false; s.value='yandex';s.dispatchEvent(new Event('change',{bubbles:true}));return true})()").await?;
        until(&window, "click(one('header .search'))").await?;
        until(&window,"input && (input.value='https://music.yandex.ru/album/43964694/track/155796931',input.dispatchEvent(new Event('input',{bubbles:true})),true)").await?;
        until(&window,"one('.publication[data-provider=yandex] .hit') && click(one('.publication .trackPlay'))").await?;
        until(
            &window,
            "one('.serviceFrame iframe')?.src.includes('music.yandex.ru/iframe/')",
        )
        .await?;
        until(
            &window,
            "Number(clock.value)>350 && Number(clock.max)>150000 && click(one('footer .toggle'))",
        )
        .await?;
        println!("Yandex Music: full recording or fallback, no short preview");
        Ok(())
    });
}

#[test]
#[ignore = "live public music links, muted playback, captured Discord activity"]
fn desktop_music_links() {
    run_desktop(|window, _, presence| async move {
        until(&window, "click(one('header .search'))").await?;
        window
            .eval("window.dispatchEvent(new KeyboardEvent('keydown',{code:'KeyM'}))")
            .map_err(|e| e.to_string())?;
        let enter = |page: &str| {
            format!(
                "input && (input.value='{page}',input.dispatchEvent(new Event('input',{{bubbles:true}})),true)"
            )
        };
        until(
            &window,
            &enter("https://music.yandex.ru/album/43964694?utm_source=share"),
        )
        .await?;
        until(&window,"one('.publication[data-provider=yandex]') && document.querySelectorAll('.publication .hit').length===5 && !one('footer') && play('cryn innis coupe')").await?;
        until(&window,"one('footer .song').title==='cryn innis coupe' && one('.volume').value==='0' && Number(clock.value)>250 && (window.before=Number(clock.value),window.transport=one('footer'),true)").await?;
        println!("Yandex Music: haunted hills, five matching tracks and clock advancing");
        until(
            &window,
            &enter("https://music.youtube.com/watch?v=Al9KSIRa4mc&si=share"),
        )
        .await?;
        until(&window,"one('.publication[data-provider=ytmusic]') && row('fuk 12')?.dataset.source==='soundcloud' && one('footer')===window.transport && Number(clock.value)>window.before && play('fuk 12')").await?;
        until(&window,"one('footer .song').title==='fuk 12' && Number(clock.value)>250 && click(one('.toggle'))").await?;
        until(
            &window,
            "one('.toggle').title==='Воспроизвести' && (window.frozen=clock.value,true)",
        )
        .await?;
        println!("YouTube Music: fuk 12, matching full recording and pause OK");
        until(
            &window,
            &enter("https://vk.com/music/playlist/-147845620_5"),
        )
        .await?;
        until(&window,"one('.publication[data-provider=vk] .track') && one('.publication h2').innerText.length>0 && window.transport===one('footer') && one('.toggle').title==='Воспроизвести' && clock.value===window.frozen").await?;
        if presence
            .borrow()
            .as_ref()
            .is_some_and(|a| a["details"] != "fuk 12")
        {
            return Err("Browsing VK changed playback activity".into());
        }
        println!("VK Music: public playlist in Sealify, no autoplay; previous song paused");
        until(&window,"one('.publication[data-provider=vk]') && !one('.publication .summary .spin') && clock.value===window.frozen").await?;
        until(&window,"row('этой ночью')?.dataset.source==='soundcloud' && clock.value===window.frozen && play('этой ночью')").await?;
        until(&window,"one('footer .song').title==='этой ночью' && one('footer')===window.transport && Number(clock.max)>126000 && Number(clock.value)>250 && one('.volume').value==='0' && click(one('.toggle'))").await?;
        println!("VK Music: KIRILIK / этой ночью, full recording with advancing clock");
        until(
            &window,
            &enter(
                "https://music.youtube.com/playlist?list=OLAK5uy_kAvJaj7D8seKE0iownsCOZExkhwHWBev0",
            ),
        )
        .await?;
        until(&window,"one('.publication[data-provider=ytmusic]') && one('.publication h2').innerText==='haunted hills' && document.querySelectorAll('.publication .hit').length===5 && row('cryn innis coupe') && click(one('.find .solid'))").await?;
        until(&window,"one('footer .song').title==='cryn innis coupe' && Number(clock.value)>250 && one('.volume').value==='0' && click(one('.toggle'))").await?;
        println!("YouTube Music: five public album rows; Play All started in order");
        Ok(())
    });
}

async fn find_banner_artist(window: &WebviewWindow) -> Result<(), String> {
    until(window, "click(one('.hero .solid'))").await?;
    until(window, "input && document.activeElement===input && (input.value='bleood',input.dispatchEvent(new Event('input',{bubbles:true})),true)").await?;
    until(window, "click(one('.artistCard[title=bleood]'))").await
}

#[test]
#[ignore = "live progressive playback, isolated Archive opt-in, muted audio and captured Discord"]
fn desktop_primed_album() {
    run_desktop(|window, id, mut presence| async move {
        let root = window
            .path()
            .app_local_data_dir()
            .map_err(|e| e.to_string())?;
        if !root.ends_with(&id) || root.join("Offline").exists() {
            return Err("Expected an empty test library".into());
        }
        until(
            &window,
            "one('.hero .eyebrow')?.textContent.includes('bleood')",
        )
        .await?;
        open_settings(&window, "services").await?;
        until(
            &window,
            "click(one('.archive input:enabled:not(:checked)'))",
        )
        .await?;
        until(
            &window,
            "one('.archive input:enabled:checked') && click(one('nav button:first-child'))",
        )
        .await?;
        until(&window, "!one(':popover-open') && window.dispatchEvent(new KeyboardEvent('keydown',{code:'KeyM'}))").await?;
        find_banner_artist(&window).await?;
        until(&window,"click([...document.querySelectorAll('.profileTabs button')].find(b=>b.textContent==='Альбомы и EP'))").await?;
        until(&window, "click(one('[data-release=\"6826454370\"]'))").await?;
        until(&window,"row('LEAD NEVER FOLLOW') && row('she loves me i hate her') && (row('LEAD NEVER FOLLOW').scrollIntoView({block:'center'}),true)").await?;
        until(&window,"['LEAD NEVER FOLLOW','she loves me i hate her'].every(title=>row(title)?.closest('.hit').querySelector('.streamSource.prepared')?.textContent.includes('Internet Archive')) && !one('footer,#soundcloud-player')").await?;
        if presence.borrow().is_some() || root.join("Offline").exists() {
            return Err("Prediction changed activity or saved an offline track".into());
        }
        let app = window.app_handle();
        let player = app.state::<std::sync::Mutex<sealify_core::Player>>();
        let network = app.state::<super::network::Network>();
        for title in ["LEAD NEVER FOLLOW", "she loves me i hate her"] {
            let hits = network.prime_hits();
            let before = Instant::now();
            until(&window, &format!("play('{title}')")).await?;
            let position = loop {
                let state = player
                    .lock()
                    .unwrap()
                    .control(sealify_core::Action::Status)?;
                if state.playing && state.position_ms > 0 && network.prime_hits() > hits {
                    assert_eq!(state.volume, 0);
                    break state.position_ms;
                }
                if before.elapsed() > Duration::from_secs(3) {
                    return Err(format!("No cached playback for {title}"));
                }
                tokio::task::yield_now().await;
            };
            println!(
                "{title}: click to advancing native clock {:?} ({position} ms), primed decoder used",
                before.elapsed()
            );
            until(&window,&format!("one('footer .song').title==='{title}' && one('footer .provider')?.textContent==='Internet Archive' && Number(clock.value)>250 && !one('#soundcloud-player')")).await?;
            expect_status(&mut presence, title, false).await?;
            until(&window,&format!("row('{title}')?.closest('.hit').textContent.includes('Офлайн') && Number(clock.value)>1600 && click(one('.toggle'))")).await?;
            until(&window, "one('.toggle').title==='Воспроизвести'").await?;
            println!(
                "{title}: verified offline file after {:?}, playback past decoded head",
                before.elapsed()
            );
        }
        until(
            &window,
            "(clock.value=35000,clock.dispatchEvent(new Event('change',{bubbles:true})),true)",
        )
        .await?;
        until(&window,"one('.toggle').title==='Воспроизвести' && Number(clock.value)>=35000 && click(one('.toggle'))").await?;
        until(
            &window,
            "Number(clock.value)>35500 && click(one('.toggle'))",
        )
        .await?;
        let tracks = serde_json::to_value(super::library::saved_tracks(app.clone()).await?)
            .map_err(|e| e.to_string())?;
        let tracks = tracks.as_array().ok_or("No saved tracks")?;
        assert_eq!(tracks.len(), 2);
        for track in tracks {
            assert_eq!(track["copySource"]["catalog"]["provider"], "archive");
            let url = track["track"]["url"].as_str().ok_or("No bookmark")?;
            assert!(url.starts_with("https://soundcloud.com/bleoodbath/"));
            super::library::remove_download(app.clone(), url.into()).await?;
        }
        Ok(())
    });
}

#[test]
#[ignore = "public SoundCloud, Deezer and Yandex album lists, no playback"]
fn desktop_merged_discography() {
    run_desktop(|window, _, _| async move {
        until(&window, "click(one('header .search'))").await?;
        until(&window, "click(one('.sourcePicker'))").await?;
        until(&window, "click(one('[data-service=soundcloud]'))").await?;
        until(&window, "input && (input.value='@destroythesystemxd',input.dispatchEvent(new Event('input',{bubbles:true})),true)").await?;
        until(
            &window,
            r#"click(one('.artistResults .artistCard[title="destroythesystem"]'))"#,
        )
        .await?;
        until(&window, "click([...document.querySelectorAll('.profileTabs button')].find(b=>b.textContent==='Альбомы и EP'))").await?;
        until(&window, r#"one('[data-disc=soundcloud] b')?.textContent==='5' && one('[data-disc=deezer]') && one('.release[title="God Damn Mix 2"]') && !one('.crumbs .spin,footer')"#).await?;
        until(&window, r#"document.querySelectorAll('.release').length===6 && one('.release[title="project_1"]') && one('.release[title="aloha hawaii"]') && one('.release[title="destroy mixtape"]') && click(one('[data-disc=soundcloud]'))"#).await?;
        println!("destroythesystem: 6 albums and EPs, including 5 SoundCloud albums");
        until(&window, r#"document.querySelectorAll('.release').length===5 && click(one('.release[title="destroy mixtape 2"]'))"#).await?;
        until(&window, r#"one('[data-edition=soundcloud] b')?.textContent==='22' && one('#edition-tracks .trackName')?.title.includes('jane cocaine') && one('.listTitle').innerText.includes('22 из 22') && !one('footer')"#).await?;
        println!("destroy mixtape 2: 22 tracks available, order starts with the first album track");
        until(&window, "click(one('.goBack'))").await?;
        until(&window, r#"one('[data-disc=soundcloud]')?.ariaPressed==='true' && click(one('.release[title="Destroy EP 1"]'))"#).await?;
        until(&window, "one('[data-edition=soundcloud] b')?.textContent==='4' && click(one('[data-edition=yandex]'))").await?;
        until(&window, "one('[data-edition=yandex] b')?.textContent==='4' && document.querySelectorAll('#edition-tracks .track').length===4 && click(one('[data-edition=deezer]'))").await?;
        until(&window, "one('[data-edition=deezer] b')?.textContent==='4' && document.querySelectorAll('#edition-tracks .track').length===4 && !one('footer')").await?;
        println!("Destroy EP 1: one card with SoundCloud, Yandex Music and Deezer editions");
        Ok(())
    });
}

#[test]
#[ignore = "live public SoundCloud artist profiles and catalogue metadata, no playback"]
fn desktop_artist_discographies() {
    run_desktop(|window, _, _| async move {
        until(&window, "click(one('header .search'))").await?;
        until(&window, "click(one('.sourcePicker'))").await?;
        until(&window, "click(one('[data-service=soundcloud]'))").await?;
        for (handle, name, expected, release, count) in [
            ("semataryy", "SEMATARY", 12, "Bloody Angel", 16),
            ("che", "che", 8, "Sayso Says", 17),
        ] {
            until(&window, &format!("input && (input.value='@{handle}',input.dispatchEvent(new Event('input',{{bubbles:true}})),true)")).await?;
            until(
                &window,
                &format!(r#"click(one('.artistResults .artistCard[title="{name}"]'))"#),
            )
            .await?;
            until(&window, "click([...document.querySelectorAll('.profileTabs button')].find(b=>b.textContent==='Альбомы и EP'))").await?;
            until(&window, &format!(r#"document.querySelectorAll('.artistPage > .releases .release').length>={expected} && !one('.namesakes,footer,.crumbs .spin') && one('.release[data-release^="1"]') && one('.release[title="{release}"]')"#)).await?;
            until(&window, r#"!one('.artistPage > .releases [title="Lord Of Ephraim"],.artistPage > .releases [title="Christmas Carols"],.artistPage > .releases [title*="Mixmag China"]') && document.querySelectorAll('.release[title="Grave House"]').length<=1"#).await?;
            let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
            window
                .eval_with_callback(
                    "Array.from(document.querySelectorAll('.artistPage > .releases .release'),b=>b.title)",
                    move |value| {
                        let _ = tx.send(value);
                    },
                )
                .map_err(|e| e.to_string())?;
            println!("{name} @{handle}: {}", rx.recv().await.unwrap_or_default());
            until(
                &window,
                &format!(r#"click(one('.release[title="{release}"]'))"#),
            )
            .await?;
            until(&window, "click(one('[data-edition=yandex]'))").await?;
            until(&window,&format!("one('[data-edition=yandex] b')?.textContent==='{count}' && document.querySelectorAll('#edition-tracks .track').length==={count} && !one('footer')")).await?;
            println!("{name}: {release}, {count} Yandex tracks");
            until(&window, "click(one('.goBack'))").await?;
            until(&window, "one('.profileTabs') && click(one('.goBack'))").await?;
        }
        Ok(())
    });
}

#[test]
#[ignore = "live public album discovery and provider tabs in isolated WebView2, no playback"]
fn desktop_album_search() {
    run_desktop(|window, _, _| async move {
        until(&window, "click(one('header .search'))").await?;
        until(&window, "input && (input.value='мистер модератор paradox',input.dispatchEvent(new Event('input',{bubbles:true})),true)").await?;
        let hit = r#"click(one('[data-album="https://music.yandex.ru/album/38330630"]'))"#;
        until(&window, hit).await?;
        let tracks = "one('.albumHero h1')?.textContent==='paradox' && document.querySelectorAll('#edition-tracks .hit').length===7 && one('#edition-tracks .trackName')?.title.startsWith('метатели колёс') && !one('footer')";
        until(&window, tracks).await?;
        println!("All sources → Yandex result: paradox, 7 tracks");
        until(&window, "click(one('.goBack'))").await?;
        until(&window, "input?.value==='мистер модератор paradox' && (input.value='мистер модератор',input.dispatchEvent(new Event('input',{bubbles:true})),true)").await?;
        until(
            &window,
            r#"click(one('.artistResults .artistCard[title="мистер модератор"]'))"#,
        )
        .await?;
        until(&window, r#"click(one('.release[title="paradox"]'))"#).await?;
        until(&window, "one('[data-edition=all]')?.ariaSelected==='true' && document.querySelectorAll('#edition-tracks .hit').length===7 && !one('footer')").await?;
        until(&window, "click(one('[data-edition=yandex]'))").await?;
        until(
            &window,
            &format!("one('[data-edition=yandex] b')?.textContent==='7' && {tracks}"),
        )
        .await?;
        println!("Artist → paradox → Yandex: 7 tracks with producer credits");
        until(&window, "click(one('[data-edition=search]'))").await?;
        until(&window, r#"one('.albumFinder input')?.value==='мистер модератор paradox' && one('[data-album^="https://www.deezer.com/album/"]')"#).await?;
        until(&window, hit).await?;
        until(&window, tracks).await?;
        until(&window, "click(one('.goBack'))").await?;
        until(&window, "one('[data-edition=search]')?.ariaSelected==='true' && one('.albumFinder input')?.value==='мистер модератор paradox' && !one('footer')").await?;
        println!("Search tab: Yandex and Deezer results; Back restores the query");
        Ok(())
    });
}

#[test]
#[ignore = "live Apple and Yandex album metadata in isolated WebView2, no playback"]
fn desktop_yandex_album_editions() {
    run_desktop(|window, _, _| async move {
        until(&window, "click(one('header .search'))").await?;
        until(&window, "click(one('.sourcePicker'))").await?;
        until(&window, "click(one('[data-service=apple]'))").await?;
        until(&window, "input && (input.value='Che',input.dispatchEvent(new Event('input',{bubbles:true})),true)").await?;
        until(&window, r#"click([...document.querySelectorAll('.artistCard[title="Che"]')].find(b=>b.innerText.includes('Hip-Hop/Rap'))) || click(one('.artistResults .sectionHead [aria-expanded=false]')) && false"#).await?;
        until(&window, "click([...document.querySelectorAll('.profileTabs button')].find(b=>b.textContent==='Альбомы и EP'))").await?;
        for (id, count, title, check) in [
            (
                6791303918u64,
                5,
                "Empty Clip",
                "row('Tuesday')?.dataset.source==='yandex' && !row('2sday')",
            ),
            (
                1860438163,
                32,
                "REST IN BASS: ENCORE",
                "row('DIOR LEOPARD')?.closest('.trackLead').innerText.includes('Osamason') && row('SLAM PUNK')?.closest('.trackLead').querySelector('.num').textContent==='01'",
            ),
            (
                1825919475,
                18,
                "REST IN BASS",
                "one('#edition-tracks .trackName')?.title==='LIP FILLER'",
            ),
        ] {
            until(&window, &format!(r#"click(one('[data-release="{id}"]'))"#)).await?;
            until(&window, "click(one('[data-edition=yandex]'))").await?;
            until(&window,&format!("one('[data-edition=yandex] b')?.textContent==='{count}' && document.querySelectorAll('#edition-tracks .track').length==={count} && !one('footer') && {check}")).await?;
            println!("Che / {title}: Yandex tab, {count} tracks");
            until(&window, "click(one('[data-edition=apple]'))").await?;
            until(&window,&format!("one('[data-edition=apple]').ariaSelected==='true' && document.querySelectorAll('#edition-tracks .track').length==={count} && click(one('.goBack'))")).await?;
        }
        Ok(())
    });
}

#[test]
#[ignore = "live album tabs and SoundCloud, isolated profile and muted output"]
fn desktop_album_tabs() {
    run_desktop(|window, _, presence| async move {
        until(&window, r#"one('.hero .lyric') && !/[«»"]/.test(one('.hero .lyric').innerText) && one('.hero .eyebrow').textContent.includes('bleood')"#).await?;
        window
            .eval("window.dispatchEvent(new KeyboardEvent('keydown',{code:'KeyM'}))")
            .map_err(|e| e.to_string())?;
        find_banner_artist(&window).await?;
        until(&window,"click([...document.querySelectorAll('.profileTabs button')].find(b=>b.textContent==='Альбомы и EP'))").await?;
        until(&window, "click(one('[data-release=\"6810510239\"]'))").await?;
        for source in ["yandex", "ytmusic"] {
            until(&window, &format!("click(one('[data-edition={source}]'))")).await?;
            until(&window,&format!("one('[data-edition={source}]').ariaSelected==='true' && one('#edition-tracks').ariaBusy==='false' && document.querySelectorAll('#edition-tracks .hit').length===5 && row('yung vocaloid')?.dataset.source==='soundcloud' && !one('footer')")).await?;
            println!("Tab {source}: haunted hills, 5 matching recordings");
        }
        until(&window, "click(one('.goBack'))").await?;
        until(&window, "click(one('[data-release=\"6826454370\"]'))").await?;
        until(&window,"one('[data-edition=all]').ariaSelected==='true' && document.querySelectorAll('#edition-tracks .hit').length===17 && !one('footer')").await?;
        if presence.borrow().is_some() {
            return Err("Opening album published a track".into());
        }
        check_album_tabs(&window).await?;
        until(&window,"(window.expectedNext=document.querySelectorAll('#edition-tracks .hit .trackName')[12].title,click(one('[data-edition=deezer]')))").await?;
        until(
            &window,
            "one('[data-edition=deezer]').ariaSelected==='true' && play('NO NEW FRENS')",
        )
        .await?;
        until(&window,"one('footer .song').title==='NO NEW FRENS' && one('.volume').value==='0' && Number(clock.value)>250 && one('#soundcloud-player iframe') && (window.original=one('#soundcloud-player iframe'),window.from=Number(clock.value),click(one('[data-edition=audiomack]')))").await?;
        until(&window,"one('[data-edition=audiomack]').ariaSelected==='true' && one('#soundcloud-player iframe')===window.original && Number(clock.value)>window.from && click(one('footer .skip[aria-label=\"Следующий трек\"]'))").await?;
        until(&window,"one('footer .song').title===window.expectedNext && Number(clock.value)>250 && click(one('.toggle'))").await?;
        until(
            &window,
            "one('.toggle').title==='Воспроизвести' && click(one('[data-edition=archive]'))",
        )
        .await?;
        until(&window,"one('[data-edition=archive]').ariaSelected==='true' && one('.toggle').title==='Воспроизвести' && document.querySelectorAll('footer').length===1 && !one('dialog[open]')").await?;
        println!(
            "NO NEW FRENS played from the Deezer tab. Same player through Audiomack; next and pause through Archive OK."
        );
        if std::env::var_os("SEALIFY_TEST_FULL_ALBUM").is_some() {
            until(&window, "click(one('[data-edition=all]'))").await?;
            play_album(&window).await?;
        }
        Ok(())
    });
}

#[test]
#[ignore = "isolated WebView2, local WAV decks and muted device"]
fn desktop_flow() {
    run_desktop(|window, _, _| async move {
        let sample = super::imports::tests::samples();
        *window
            .state::<super::imports::Imports>()
            .selection
            .lock()
            .unwrap() = Some(vec![sample.0.join("Файл.WAV"), sample.0.join("Album")]);
        until(&window, "click(one('nav button:nth-child(2)'))").await?;
        until(&window, "click(one('#library-import'))").await?;
        window
            .eval("window.dispatchEvent(new KeyboardEvent('keydown',{code:'KeyM'}))")
            .map_err(|e| e.to_string())?;
        until(&window, "click(one('[data-import=files]'))").await?;
        until(&window,"document.querySelectorAll('.importPanel .track').length===2 && click(one('.importPanel .trackPlay'))").await?;
        until(
            &window,
            "clock && +clock.value>100 && one('.volume').value==='0' && click(one('.flowButton'))",
        )
        .await?;
        until(&window, "click(one('#flow-menu:popover-open .open'))").await?;
        until(
            &window,
            "one('.flowEditor .strip') && click(one('.flowEditor [data-effect=echo]'))",
        )
        .await?;
        window
            .eval(
                r#"{
            const sliders = document.querySelectorAll('.flowEditor .fades input');
            for (const [i, ms] of [2000, 4200].entries()) {
                sliders[i].value = ms;
                sliders[i].dispatchEvent(new Event('input', {bubbles:true}));
            }
        }"#,
            )
            .map_err(|e| e.to_string())?;
        until(&window, "one('.flowEditor .end.out').offsetLeft < one('.flowEditor .end.in').offsetLeft && one('.flowEditor .duration').textContent.includes('4,2 с')").await?;
        until(&window,"!one('.slot .channel,.legend b') && one('.flowEditor .cursor:not(.guide)') && one('.toggle').title==='Воспроизвести' && click(one('.stems.first [data-stem=instrumental]')) && click(one('.stems:not(.first) [data-stem=vocals]'))").await?;
        until(&window,"one('.stems.first [data-stem=instrumental][aria-pressed=true]') && one('.stems:not(.first) [data-stem=vocals][aria-pressed=true]') && one('.flowEditor .cursor:not(.guide)') && !one('.summaryLine [role=status]')").await?;
        until(&window,"one('.toggle').title==='Воспроизвести' && one('.audition').textContent.includes('Стоп') && click(one('.audition'))").await?;
        until(
            &window,
            "one('.toggle').title==='Пауза' && click(one('.flowEditor .save:enabled'))",
        )
        .await?;
        until(
            &window,
            "!one('dialog[open]') && one('.mixZone') && one('.flowButton.enabled')",
        )
        .await?;
        until(&window,"one('.flowButton .progress') && one('.fadingArt') && +clock.value>100 && click(one('.toggle'))").await?;
        until(
            &window,
            "one('.toggle').title==='Воспроизвести' && one('.progress') && click(one('.toggle'))",
        )
        .await?;
        until(&window,"one('.toggle').title==='Пауза' && +clock.value>2300 && !one('.fadingArt') && one('.flowButton .progress') && (clock.value=500,clock.dispatchEvent(new Event('change',{bubbles:true})),true)").await?;
        until(
            &window,
            "!one('.flowButton .progress') && +clock.value>=500 && one('.volume').value==='0'",
        )
        .await?;
        window.reload().map_err(|e| e.to_string())?;
        until(
            &window,
            "one('.hero') && click(one('nav button:nth-child(3)'))",
        )
        .await?;
        until(&window, "click(one('#settings-flow'))").await?;
        until(&window,"one('.flowPanel .flowSwitch')?.ariaChecked==='true' && one('.flowPanel .saved')?.textContent.includes('Эхо · A 2 с · B 4,2 с · Инструментал → Вокал') && localStorage.length===0").await?;
        until(&window, "click(one('nav button:nth-child(2)'))").await?;
        until(&window, "click(one('#library-playlists'))").await?;
        until(&window, "click(one('#library-tracks'))").await?;
        until(&window, "one('.track + .flowLink.linked + .track') && one('.flowLink .custom')?.textContent.includes('Эхо') && click(one('.flowLink .custom'))").await?;
        until(&window, "one('.flowEditor[open] [data-effect=echo][aria-pressed=true]') && Array.from(document.querySelectorAll('.flowEditor .fades input'), el=>el.value).join(',')==='2000,4200' && Array.from(document.querySelectorAll('.stems button[aria-pressed=true]'), el=>el.dataset.stem).join(',')==='instrumental,vocals' && click(one('.flowEditor .heading button'))").await?;
        println!(
            "WAV pair 2 s / 4.2 s: automatic restart, local separation, playback past fade-out, pause, seek and reload OK"
        );
        Ok(())
    });
}

#[test]
#[ignore = "isolated WebView2 with animations enabled and muted native playback"]
fn desktop_lyrics_rhythm() {
    run_desktop(|window, _, _| async move {
        window
            .state::<std::sync::Mutex<sealify_core::Player>>()
            .lock()
            .unwrap()
            .control(sealify_core::Action::Volume(0))?;
        let sample = super::imports::tests::samples();
        let path = sample.0.join("Файл.WAV");
        let mut wav = std::fs::read(&path).map_err(|e| e.to_string())?;
        for ms in [1500, 2120, 3200] {
            for i in 0..4800 {
                let at = 44 + 2 * (ms * 48 + i);
                let t = i as f32 / 48000.;
                let x =
                    (24000. * (std::f32::consts::TAU * 65. * t).sin() * (-28. * t).exp()) as i16;
                wav[at..at + 2].copy_from_slice(&x.to_le_bytes());
            }
        }
        std::fs::write(&path, wav).map_err(|e| e.to_string())?;
        *window
            .state::<super::imports::Imports>()
            .selection
            .lock()
            .unwrap() = Some(vec![path]);
        until(&window, "click(one('nav button:nth-child(2)'))").await?;
        until(&window, "click(one('#library-import'))").await?;
        until(&window, "click(one('[data-import=files]'))").await?;
        until(&window, "click(one('.importPanel .trackPlay'))").await?;
        until(&window,"clock && document.documentElement.dataset.motion==='on' && click(one('footer .artwork'))").await?;
        until(&window, "one('.lyricsPage .sleeve') && !document.hidden").await?;
        window
            .eval(
                r#"{
            const cover=document.querySelector('.lyricsPage .sleeve');
            const clock=document.querySelector('.wave input');
            window.hits=[];
            let above=false;
            new MutationObserver(()=>{
                const m=new DOMMatrix(getComputedStyle(cover).transform);
                if (m.a>1.002 && !above) window.hits.push(+clock.value);
                above=m.a>1.002;
            }).observe(cover,{attributes:true,attributeFilter:['style']});
        }"#,
            )
            .map_err(|e| e.to_string())?;
        until(
            &window,
            "+clock.value>3750 && !one('.sleeve').style.transform && click(one('.toggle'))",
        )
        .await?;
        until(&window, "one('.toggle').title==='Воспроизвести'").await?;
        until(&window,"window.hits.length===3 && [1500,2120,3200].every((ms,i)=>Math.abs(ms-window.hits[i])<110)").await?;
        until(
            &window,
            "(clock.value=2600,clock.dispatchEvent(new Event('change',{bubbles:true})),true)",
        )
        .await?;
        until(
            &window,
            "+clock.value===2600 && (window.hits=[],click(one('.toggle')))",
        )
        .await?;
        until(
            &window,
            "+clock.value>3700 && window.hits.length===1 && Math.abs(window.hits[0]-3200)<110",
        )
        .await?;
        Ok(())
    });
}

#[test]
#[ignore = "isolated timed lyrics with native WAV playback, muted and captured Discord"]
fn desktop_lyrics() {
    run_desktop(|window, id, presence| async move {
        let root = window
            .path()
            .app_local_data_dir()
            .map_err(|e| e.to_string())?;
        if !root.ends_with(&id) || root.join("Lyrics").exists() {
            return Err("Expected isolated profile".into());
        }
        let sample = super::imports::tests::samples();
        let file = sample.0.join("sample.lrc");
        std::fs::write(&file,"[00:00.00]<00:00.00>Первый <00:01.80>такт\n[00:03.20]Куплет\n[00:05.00]Припев\n[00:08.00]Финал").map_err(|e|e.to_string())?;
        *window
            .state::<super::imports::Imports>()
            .selection
            .lock()
            .unwrap() = Some(vec![sample.0.join("Файл.WAV"), sample.0.join("Album")]);
        *window
            .state::<super::lyrics::Lyrics>()
            .selection
            .lock()
            .unwrap() = Some(file.clone());
        until(&window, "click(one('nav button:nth-child(2)'))").await?;
        until(&window, "click(one('#library-import'))").await?;
        window
            .eval("window.dispatchEvent(new KeyboardEvent('keydown',{code:'KeyM'}))")
            .map_err(|e| e.to_string())?;
        until(&window, "click(one('[data-import=files]'))").await?;
        until(
            &window,
            "one('.importPanel .trackName') && click(one('.importPanel .status .minor'))",
        )
        .await?;
        until(&window, "click(one('.trackPlay'))").await?;
        until(&window,"one('footer .song').title==='Файл' && one('.volume').value==='0' && Number(clock.value)>100 && (window.bar=one('footer'),click(one('footer .artwork')))").await?;
        until(
            &window,
            "one('.lyricsPage .missing') && click(one('.lyricsPage .toolsRow button'))",
        )
        .await?;
        until(&window,"one('.lyricsPage .now')?.textContent==='такт' && Number(clock.value)>=1800 && click(one('.toggle'))").await?;
        until(&window,"one('.toggle').title==='Воспроизвести' && click(document.querySelectorAll('.verse button')[2])").await?;
        until(&window,"Number(clock.value)===5000 && one('.verse [aria-current]')?.textContent==='Припев' && click(one('.offset button:last-child'))").await?;
        until(&window,"one('.verse [aria-current]')?.textContent==='Куплет' && click(one('.lyricsPage .goBack'))").await?;
        std::fs::remove_file(file).map_err(|e| e.to_string())?;
        until(&window,"one('.collectionHeading h2')?.textContent.includes('скачэные') && one('footer')===window.bar && clock.value==='5000' && click(one('footer .artwork'))").await?;
        until(&window,"one('.offset .value')?.textContent==='+0,1 с' && one('.verse [aria-current]')?.textContent==='Куплет'").await?;
        open_settings(&window, "custom").await?;
        until(&window, "click(one('#lyrics-sync[aria-checked=true]'))").await?;
        until(&window, "one('.saveState svg') && one('#lyrics-sync[aria-checked=false]') && click(one('footer .artwork'))").await?;
        until(&window, "one('.lyricsPage .plain')?.textContent==='Первый такт\\nКуплет\\nПрипев\\nФинал' && !one('.verse,.offset') && clock.value==='5000'").await?;
        open_settings(&window, "custom").await?;
        until(&window, "click(one('#lyrics-sync[aria-checked=false]'))").await?;
        until(&window, "one('.saveState svg') && one('#lyrics-sync[aria-checked=true]') && click(one('footer .artwork'))").await?;
        until(&window,"one('.offset .value')?.textContent==='+0,1 с' && one('.verse [aria-current]')?.textContent==='Куплет' && click(one('.toggle'))").await?;
        until(&window,"one('.verse [aria-current]')?.textContent==='Припев' && Number(clock.value)>5300 && click(one('footer .skip[aria-label=\"Следующий трек\"]'))").await?;
        until(&window,"one('.lyricsPage h1')?.textContent==='В папке' && !one('.verse') && one('.lyricsPage .missing') && Number(clock.value)>200 && window.bar===one('footer') && click(one('.toggle'))").await?;
        if presence
            .borrow()
            .as_ref()
            .is_some_and(|card| card.to_string().contains("Припев"))
        {
            return Err("Unexpected lyrics in RPC".into());
        }
        println!(
            "Native clock, word timing, paused seek, 100ms shift, restore without source, Next and a single transport OK"
        );
        Ok(())
    });
}

#[test]
#[ignore = "isolated WebView2, local LyricsSync and its Russian speech fixture"]
fn desktop_lyrics_auto_sync() {
    check_lyrics_sync("example.wav")
}

#[test]
#[ignore = "isolated WebView2, a spoken chorus missing from the supplied text"]
fn desktop_lyrics_repeats() {
    check_lyrics_sync("repeat.wav")
}

#[test]
#[ignore = "isolated WebView2, local LyricsSync with Silero and a 17 s musical intro"]
fn desktop_lyrics_intro() {
    check_lyrics_sync("intro.wav")
}

fn check_lyrics_sync(fixture: &'static str) {
    run_desktop(move |window, _, _| async move {
        let audio = super::lyrics::alignment::test_target()
            .join("lyrics-sync-build")
            .join(fixture);
        let repeated = fixture == "repeat.wav";
        let intro = fixture == "intro.wav";
        let tmp = super::imports::tests::samples();
        let file = tmp.0.join("lines.txt");
        let text = "я:\nНичьих не требуя похвал\nСчастлив уж я надеждой сладкой\nЧто дева с трепетом любви\n\nгриша:\nПосмотрит может быть украдкой\nНа песни грешные мои\nУ лукоморья дуб зелёный";
        let text = if intro {
            format!("tekst\n{text}")
        } else if repeated {
            text.to_owned()
        } else {
            format!(
                "Это сообщение для слушателей о нашем следующем концерте и новых песнях\n\n{text}"
            )
        };
        std::fs::write(&file, text).map_err(|e| e.to_string())?;
        *window
            .state::<super::imports::Imports>()
            .selection
            .lock()
            .unwrap() = Some(vec![audio]);
        *window
            .state::<super::lyrics::Lyrics>()
            .selection
            .lock()
            .unwrap() = Some(file);
        until(&window, "click(one('nav button:nth-child(2)'))").await?;
        until(&window, "click(one('#library-import'))").await?;
        window
            .eval("window.dispatchEvent(new KeyboardEvent('keydown',{code:'KeyM'}))")
            .map_err(|e| e.to_string())?;
        until(&window, "click(one('[data-import=files]'))").await?;
        until(&window, "click(one('.importPanel .trackPlay'))").await?;
        until(
            &window,
            "one('.volume').value==='0' && Number(clock.value)>100 && click(one('footer .toggle'))",
        )
        .await?;
        until(&window, "one('.toggle').title==='Воспроизвести' && (window.pausedAt=clock.value,click(one('footer .artwork')))").await?;
        until(
            &window,
            "one('.lyricsPage .missing') && click(one('.lyricsPage .toolsRow button'))",
        )
        .await?;
        let count = if repeated || intro { 6 } else { 7 };
        if intro {
            until(&window, "click(one('.quickSync:enabled'))").await?;
            until(&window, "one('.previewKind')?.textContent==='По голосу ≈' && !one('.verse [aria-current]') && one('.rest') && document.querySelectorAll('.line.uncertain').length===6 && click(one('.previewKind').nextElementSibling)").await?;
            println!(
                "Quick voice preview: six estimated rows, instrumental rest and cancellation OK"
            );
        }
        until(&window, &format!(r#"one('.plain')?.textContent.includes('У лукоморья') && !one('.plain').textContent.includes(':') && one('.plain').textContent.split('\n').filter(Boolean).length==={count} && click(one('.autoSync:enabled'))"#)).await?;
        if intro {
            until(&window, "one('.previewKind')?.textContent==='По вокалу' && !one('.verse [aria-current]') && !one('.verse').textContent.includes('tekst') && one('.rest') && clock.value===window.pausedAt && click(one('.saveMarks'))").await?;
            until(
                &window,
                "one('.recalculate') && click(one('.verse button'))",
            )
            .await?;
            until(&window, "Math.abs(+clock.value-17000)<250 && one('.line[aria-current]')?.textContent.includes('Ничьих') && click(one('.rest'))").await?;
            until(&window, "+clock.value>22000 && +clock.value<23500 && one('.rest[aria-current]') && click(one('.rest').nextElementSibling)").await?;
            until(&window, "Math.abs(+clock.value-28280)<350 && one('.line[aria-current]')?.textContent.includes('Посмотрит') && click(one('.recalculate'))").await?;
            until_within(&window, "one('.previewKind')?.textContent==='По вокалу' && one('.toggle').title==='Воспроизвести'", Duration::from_secs(2)).await?;
            println!("17 s intro, 6 s rest, paused seeks and cached recalculation OK");
            return Ok(());
        }
        if repeated {
            until(&window, "one('.previewKind')?.textContent.includes('+2') && document.querySelectorAll('.verse .line').length===8 && clock.value===window.pausedAt && click(document.querySelectorAll('.verse button')[4])").await?;
            until(&window, "Math.abs(Number(clock.value)-7080)<450 && one('.line[aria-current]')?.textContent.includes('Счастлив') && click(one('.saveMarks'))").await?;
            until(
                &window,
                "one('.recalculate') && click(one('footer .artwork'))",
            )
            .await?;
            until(
                &window,
                "!one('.lyricsPage') && click(one('footer .artwork'))",
            )
            .await?;
            until(&window, "one('.offset') && !one('.verse').textContent.includes(':') && document.querySelectorAll('.verse button').length===8 && click(document.querySelectorAll('.verse button')[1])").await?;
            until(&window, "Math.abs(Number(clock.value)-1640)<450 && one('.line[aria-current]')?.textContent.includes('Счастлив') && one('.toggle').title==='Воспроизвести'").await?;
            println!(
                "Six source rows, eight events: second and first chorus independently seekable after cache round trip"
            );
            return Ok(());
        }
        until(&window, "one('.previewKind')?.textContent.includes('пропущено: 1') && !one('.verse').textContent.includes('сообщение') && document.querySelectorAll('.verse .line').length===6 && clock.value===window.pausedAt && click(one('.verse button:last-child'))").await?;
        until(&window, "Math.abs(Number(clock.value)-9120)<450 && one('.line[aria-current]')?.textContent.includes('У лукоморья') && click(one('.saveMarks'))").await?;
        until(&window, "one('.offset') && click(one('footer .artwork'))").await?;
        until(
            &window,
            "!one('.lyricsPage') && click(one('footer .artwork'))",
        )
        .await?;
        until(&window, "one('.offset') && !one('.autoSync') && one('.line[aria-current]')?.textContent.includes('У лукоморья') && one('.toggle').title==='Воспроизвести'").await?;
        until(&window, "!one('.verse').textContent.includes('сообщение') && document.querySelectorAll('.verse button').length===6").await?;
        until(&window, "one('.verse button') && (one('.verse button').dispatchEvent(new MouseEvent('contextmenu',{bubbles:true,cancelable:true})),true)").await?;
        until(&window, "one('.lineEditor input') && (window.nextMark=document.querySelectorAll('.timeline time')[1].textContent,one('.lineEditor input').value='0:01,100',one('.lineEditor input').dispatchEvent(new Event('input',{bubbles:true})),true)").await?;
        until(&window, "one('.timeline time')?.textContent==='0:01,100' && click(one('.saveLineTimes:enabled'))").await?;
        until(&window, "one('.verse') && (clock.value=800,clock.dispatchEvent(new Event('change',{bubbles:true})),true)").await?;
        until(
            &window,
            "+clock.value===800 && !one('.verse [aria-current]') && click(one('footer .artwork'))",
        )
        .await?;
        until(
            &window,
            "!one('.lyricsPage') && click(one('footer .artwork'))",
        )
        .await?;
        until(
            &window,
            "one('.verse') && !one('.verse [aria-current]') && click(one('.editTimes'))",
        )
        .await?;
        until(&window, "one('.timeline time')?.textContent==='0:01,100' && document.querySelectorAll('.timeline time')[1].textContent===window.nextMark && click(one('.lineEditor .minor'))").await?;
        until(&window, "click(one('.verse button'))").await?;
        until(&window, "+clock.value===1100 && one('.verse [aria-current]')?.textContent.includes('Ничьих') && one('.toggle').title==='Воспроизвести'").await?;
        println!(
            "First line moved to 1100 ms; no highlight at 800 ms, unchanged next line, paused seek and reopen OK"
        );
        println!(
            "Plain TXT: omitted unperformed message, six vocal marks, paused seek, save and reopen OK"
        );
        Ok(())
    });
}

#[test]
#[ignore = "Home quotes from a public favorite; isolated profile without playback"]
fn desktop_home_quotes() {
    run_desktop(|window, id, _| async move {
        let root = window
            .path()
            .app_local_data_dir()
            .map_err(|e| e.to_string())?;
        if !root.ends_with(&id) || root.join("Offline").exists() {
            return Err("Expected isolated profile".into());
        }
        until(
            &window,
            "one('main[aria-busy=false]') && one('.hero .lyric')?.innerText==='i love sealify bitch' && !one('footer')",
        )
        .await?;
        let track = serde_json::from_value(serde_json::json!({
            "artist":"bleood & Pz'", "title":"LEAD NEVER FOLLOW",
            "url":"https://soundcloud.com/bleoodbath/lead-never-follow", "durationMs":124990
        }))
        .map_err(|e| e.to_string())?;
        super::library::set_favorite(window.app_handle().clone(), track, true).await?;
        window.reload().map_err(|e| e.to_string())?;
        until(&window, "one('.hero .eyebrow')?.textContent.includes('LEAD NEVER FOLLOW') && !one('footer') && !/[\\[\\]<>]/.test(one('.lyric').textContent) && (window.firstQuote=one('.lyric').textContent,click(one('.hero .refresh')))").await?;
        until(&window, "one('.lyric')?.textContent!==window.firstQuote && one('.hero .eyebrow')?.textContent.includes('LEAD NEVER FOLLOW') && click(one('nav button:nth-child(2)'))").await?;
        until(&window, "click(one('#library-playlists'))").await?;
        until(&window, "click(one('#library-favorites'))").await?;
        until(&window, "click(one('.library .track .liked'))").await?;
        until(
            &window,
            "!one('.library .track') && click(one('nav button:nth-child(1)'))",
        )
        .await?;
        until(&window, "one('.hero .eyebrow')?.textContent.includes('bleood · i <3 seals') && one('.hero .lyric')?.innerText==='i love sealify bitch' && !one('footer')").await?;
        println!("Home: two live excerpts, built-in fallback after unlike, no transport");
        Ok(())
    });
}

#[test]
#[ignore = "full public whyflow recording with a sparse SoundCloud lyric sheet"]
fn desktop_lyrics_whyflow() {
    run_desktop(|window, _, _| async move {
        until(&window, "click(one('header .search'))").await?;
        window
            .eval("window.dispatchEvent(new KeyboardEvent('keydown',{code:'KeyM'}))")
            .map_err(|e| e.to_string())?;
        until(&window, "input && (input.value='https://soundcloud.com/whyflow/thx',input.dispatchEvent(new Event('input',{bubbles:true})),true)").await?;
        until(&window, "click(one('.find [type=submit]'))").await?;
        until(&window, "one('footer .song')?.title.toLowerCase().startsWith('thx') && one('.volume').value==='0' && Number(clock.value)>100 && click(one('footer .toggle'))").await?;
        until(
            &window,
            "one('.toggle').title==='Воспроизвести' && click(one('footer .song'))",
        )
        .await?;
        until(&window, "click(one('.description .sectionTitle button'))").await?;
        until(&window, r#"one('.plain')?.textContent.includes('курю сиги на концерте') && one('.plain').textContent.split('\n').filter(Boolean).length===17 && click(one('.autoSync:enabled'))"#).await?;
        println!("whyflow / thx: 17 source lines, paused playback");
        until_within(
            &window,
            "one('.saveMarks,.lyricsPage .warning,.draftTimes')",
            Duration::from_secs(248),
        )
        .await?;
        until(&window, "one('.previewKind')?.textContent.includes('+16') && one('.previewKind').title.includes('шараут') && !one('.lyricsPage .warning') && !one('.verse').textContent.includes('шараут') && document.querySelectorAll('.verse button:not(.rest)').length===32 && click(one('.editTimes'))").await?;
        until(&window, "one('.lineEditor') && (window.times=[...document.querySelectorAll('.timeline time')].map(el=>el.textContent),click(one('.lineEditor .minor')))").await?;
        until(&window, "window.times[0].startsWith('0:11,') && window.times[17].startsWith('1:04,') && one('.rest') && click(one('.saveMarks'))").await?;
        until(&window, "one('.offset') && click(one('footer .artwork'))").await?;
        until(
            &window,
            "!one('.lyricsPage') && click(one('footer .artwork'))",
        )
        .await?;
        until(&window, "one('.offset') && click(one('.editTimes'))").await?;
        until(&window, "one('.lineEditor') && JSON.stringify(window.times)===JSON.stringify([...document.querySelectorAll('.timeline time')].map(el=>el.textContent))").await?;
        println!("whyflow / thx: editable preview, save and exact timeline round trip OK");
        Ok(())
    });
}

#[test]
#[ignore = "public SoundCloud description with an introductory note; optional full-track alignment"]
fn desktop_lyrics_formanta() {
    run_desktop(|window, _, _| async move {
        until(&window, "click(one('header .search'))").await?;
        window
            .eval("window.dispatchEvent(new KeyboardEvent('keydown',{code:'KeyM'}))")
            .map_err(|e| e.to_string())?;
        until(&window, "input && (input.value='https://soundcloud.com/transgendersoulja/formanta',input.dispatchEvent(new Event('input',{bubbles:true})),true)").await?;
        until(&window, "click(one('.find [type=submit]'))").await?;
        until(&window, "one('footer .song')?.title.startsWith('Форманта') && one('.volume').value==='0' && Number(clock.value)>100 && click(one('footer .toggle'))").await?;
        until(
            &window,
            "one('.toggle').title==='Воспроизвести' && click(one('footer .song'))",
        )
        .await?;
        until(&window, "click(one('.description .sectionTitle button'))").await?;
        until(&window, r#"one('.sourceName')?.textContent==='SoundCloud · Из описания' && one('.plain')?.textContent.split('\n').filter(Boolean).length===28 && !/над микро|prod fumiko/i.test(one('.plain').textContent)"#).await?;
        println!("Formanta: 28 lines, no introductory note or producer credits");
        if std::env::var_os("SEALIFY_TEST_ALIGN").is_some() {
            until(&window, "click(one('.lyricsPage .autoSync'))").await?;
            until_within(
                &window,
                "one('.lyricsPage .saveMarks,.lyricsPage .warning')",
                Duration::from_secs(200),
            )
            .await?;
            until(&window, "one('.previewKind')?.textContent.includes('По вокалу') && document.querySelectorAll('.verse button:not(.rest)').length>=28 && !/над микро|prod fumiko/i.test(one('.verse').textContent) && click(one('.saveMarks'))").await?;
            until(&window, "one('.offset') && click(one('.goBack'))").await?;
            until(
                &window,
                "one('.trackPage') && click(one('footer .artwork'))",
            )
            .await?;
            until(&window, "one('.offset') && document.querySelectorAll('.verse button:not(.rest)').length>=28 && !/над микро|prod fumiko/i.test(one('.verse').textContent)").await?;
            println!("Formanta: vocal timeline saved and reopened");
        }
        Ok(())
    });
}

#[test]
#[ignore = "public SoundCloud description during muted playback in an isolated profile"]
fn desktop_lyrics_description() {
    run_desktop(|window, _, _| async move {
        until(&window, "click(one('header .search'))").await?;
        window
            .eval("window.dispatchEvent(new KeyboardEvent('keydown',{code:'KeyM'}))")
            .map_err(|e| e.to_string())?;
        until(&window, "input && (input.value='https://soundcloud.com/transgendersoulja/hns-rap-1111',input.dispatchEvent(new Event('input',{bubbles:true})),true)").await?;
        until(&window, "click(one('.find [type=submit]'))").await?;
        until(&window, "one('footer .song')?.title.startsWith('hns rap 1111') && one('.volume').value==='0' && Number(clock.value)>100 && (window.bar=one('footer'),click(one('footer .song')))").await?;
        until(&window, "click(one('.description .sectionTitle button'))").await?;
        let extracted = r#"one('.sourceName')?.textContent==='SoundCloud · Из описания' && one('.lyricsPage .plain')?.textContent.split('\n\n').length===2 && one('.plain').textContent.split('\n').filter(Boolean).length===20 && one('.plain').textContent.includes('@') && !one('.plain').textContent.includes('t.me/') && window.bar===one('footer')"#;
        until(&window, extracted).await?;
        until(&window, "click(one('.goBack'))").await?;
        until(
            &window,
            "one('.trackPage') && click(one('footer .artwork'))",
        )
        .await?;
        until(&window, extracted).await?;
        println!(
            "SoundCloud: description to lyrics, 20 lines in two verses, inline mention, no Telegram links, reopen OK"
        );
        if std::env::var_os("SEALIFY_TEST_ALIGN").is_some() {
            until(&window, "click(one('.lyricsPage .autoSync'))").await?;
            until_within(
                &window,
                "one('.lyricsPage .saveMarks,.lyricsPage .warning')",
                Duration::from_secs(160),
            )
            .await?;
            until(&window, "one('.lyricsPage .saveMarks') || one('.lyricsPage .warning')?.textContent.includes('уверенно')").await?;
            if until_within(
                &window,
                "one('.lyricsPage .warning')",
                Duration::from_millis(250),
            )
            .await
            .is_ok()
            {
                until(&window, extracted).await?;
                println!("Alignment: low confidence on the mix; unchanged reading retained");
            } else {
                until(&window, "document.querySelectorAll('.lyricsPage .verse button:not(.rest)').length>=20 && (window.performed=document.querySelectorAll('.lyricsPage .verse button').length,click(one('.lyricsPage .saveMarks')))").await?;
                until(
                    &window,
                    "one('.lyricsPage .offset') && click(one('.goBack'))",
                )
                .await?;
                until(
                    &window,
                    "one('.trackPage') && click(one('footer .artwork'))",
                )
                .await?;
                until(&window, "one('.lyricsPage .offset') && document.querySelectorAll('.lyricsPage .verse button').length===window.performed").await?;
                println!("Alignment: timeline saved and reopened, timing accuracy not measured");
            }
        }
        Ok(())
    });
}

#[test]
#[ignore = "live public lyrics during muted playback; temporary profile, captured Discord"]
fn desktop_lyrics_online() {
    run_desktop(|window, _, _| async move {
        until(&window, "click(one('header .search'))").await?;
        window
            .eval("window.dispatchEvent(new KeyboardEvent('keydown',{code:'KeyM'}))")
            .map_err(|e| e.to_string())?;
        until(&window,"input && (input.value='https://soundcloud.com/bleoodbath/lead-never-follow',input.dispatchEvent(new Event('input',{bubbles:true})),true)").await?;
        until(&window, "click(one('.find [type=submit]'))").await?;
        until(&window,"one('.library') && one('footer .song')?.title==='LEAD NEVER FOLLOW' && one('.volume').value==='0' && Number(clock.value)>200 && (window.bar=one('footer'),window.at=Number(clock.value),click(one('footer .artwork')))").await?;
        until(&window,"one('.lyricsPage .sourceName') && document.querySelectorAll('.verse button').length>20 && one('.verse [aria-current]') && window.bar===one('footer') && Number(clock.value)>window.at && click(one('.toggle'))").await?;
        until(
            &window,
            "one('.toggle').title==='Воспроизвести' && click(one('footer .artwork'))",
        )
        .await?;
        until(
            &window,
            "one('.library') && !one('.lyricsPage') && window.bar===one('footer')",
        )
        .await?;
        println!(
            "bleood / LEAD NEVER FOLLOW: synced lyrics loaded during playback, active line, pause and Back OK"
        );
        Ok(())
    });
}

#[test]
#[ignore = "live SoundCloud and Genius artist alias, muted, isolated profile"]
fn desktop_lyrics_cascade() {
    run_desktop(|window, _, _| async move {
        until(&window, "click(one('header .search'))").await?;
        window
            .eval("window.dispatchEvent(new KeyboardEvent('keydown',{code:'KeyM'}))")
            .map_err(|e| e.to_string())?;
        until(&window, "input && (input.value='https://soundcloud.com/lafkrat/cascade',input.dispatchEvent(new Event('input',{bubbles:true})),true)").await?;
        until(&window, "click(one('.find [type=submit]'))").await?;
        until(&window, "one('footer .song')?.title==='cascade' && one('.volume').value==='0' && Number(clock.value)>100 && (window.at=Number(clock.value),click(one('footer .artwork')))").await?;
        let text = r#"one('.lyricsPage .performer')?.textContent.includes('лаф') && one('.lyricsPage .sourceName')?.textContent.includes('Genius') && one('.lyricsPage .plain')?.textContent.split('\n').filter(Boolean).length>5"#;
        until_within(&window, text, Duration::from_secs(35)).await?;
        until(
            &window,
            "Number(clock.value)>window.at && click(one('.toggle'))",
        )
        .await?;
        until(
            &window,
            "one('.toggle').title==='Воспроизвести' && click(one('.goBack'))",
        )
        .await?;
        until(
            &window,
            "!one('.lyricsPage') && click(one('footer .artwork'))",
        )
        .await?;
        until(&window, text).await?;
        println!("лаф / cascade: Genius lyrics displayed during playback and reopened from cache");
        Ok(())
    });
}

#[test]
#[ignore = "real public SoundCloud upload and Genius lookup, muted, captured Discord"]
fn desktop_lyrics_rapid() {
    run_desktop(|window, _, _| async move {
        until(&window, "click(one('header .search'))").await?;
        window
            .eval("window.dispatchEvent(new KeyboardEvent('keydown',{code:'KeyM'}))")
            .map_err(|e| e.to_string())?;
        until(&window, "input && (input.value='https://soundcloud.com/destroythesystemxd/rapid',input.dispatchEvent(new Event('input',{bubbles:true})),true)").await?;
        until(&window, "click(one('.find [type=submit]'))").await?;
        until(&window,"one('footer .song')?.title==='рапид prod sverdyyy' && one('.volume').value==='0' && Number(clock.value)>200 && (window.bar=one('footer'),window.at=Number(clock.value),click(one('footer .artwork')))").await?;
        until(&window,"(one('.lyricsPage .sourceName') || one('.lyricsPage .missing .choicesRow')?.textContent.includes('Открыть Genius')) && window.bar===one('footer') && Number(clock.value)>window.at && click(one('.toggle'))").await?;
        until(&window,"one('.toggle').title==='Воспроизвести' && one('.lyricsPage .performer').textContent.toLowerCase().includes('destroythesystem')").await?;
        println!(
            "destroythesystem / рапид prod sverdyyy: public track, lyrics match, uninterrupted muted playback and pause OK"
        );
        Ok(())
    });
}

#[test]
#[ignore = "isolated WebView2, empty library, animations and rapid navigation"]
fn desktop_navigation() {
    run_desktop(|window, _, _| async move {
        until(&window, "one('main[aria-busy=false]') && !one('.startup')").await?;
        until(&window, "click(one('.hero .solid'))").await?;
        until(&window, "input && document.activeElement===input && !input.value && click(one('nav button:nth-child(3)'))").await?;
        until(&window, "one('.settingsPage > .tabBar:first-child') && !one('#settings-heading') && click(one('nav button:first-child'))").await?;
        until(&window, "one('.hero')").await?;
        let stress = std::env::var_os("SEALIFY_TEST_GLASS").is_some();
        if stress {
            until(&window, "document.documentElement.dataset.outline==='36:28' && click(one('.caption .maximize'))").await?;
            until(&window, "one('.caption.maximized') && innerWidth>1160").await?;
            check_work_area(&window)?;
        }
        window.eval(r#"(async()=>{
            const frame=()=>new Promise(r=>requestAnimationFrame(()=>r(performance.now())));
            const samples=[],updates=[],slow=[];
            const observer=PerformanceObserver.supportedEntryTypes.includes('long-animation-frame')
                ? new PerformanceObserver(list=>{
                    for(const e of list.getEntries()) slow.push({ms:Math.round(e.duration),
                        script:Math.round(e.scripts.reduce((sum,s)=>sum+s.duration,0)),
                        layout:e.styleAndLayoutStart ? Math.round(e.startTime+e.duration-e.styleAndLayoutStart) : 0});
                }) : undefined;
            observer?.observe({type:'long-animation-frame'});
            const tabs=['nav button:nth-child(2)','#library-playlists','#library-favorites','#library-import',
                'nav button:nth-child(3)','#settings-custom','#settings-services','#settings-flow','#settings-sound',
                'header .search','nav button:nth-child(1)'];
            for(const duration of [450,110,110]){
                for(const selector of tabs){
                    const start=await frame();
                    let last=start;
                    document.querySelector(selector).click();
                    await Promise.resolve();
                    await Promise.resolve();
                    updates.push(performance.now()-start);
                    const gaps=[];
                    do {
                        const now=await frame();
                        gaps.push(now-last);
                        last=now;
                    }while(last-start<duration);
                    samples.push(gaps);
                }
            }
            const gaps=samples.flat().sort((a,b)=>a-b);
            observer?.disconnect();
            updates.sort((a,b)=>a-b);
            const first=samples.map(s=>s[0]).sort((a,b)=>a-b);
            window.navReport={width:innerWidth,blur:document.documentElement.dataset.outline,transitions:samples.length,frames:gaps.length,p95:Math.round(gaps[Math.floor(gaps.length*.95)]),
                firstFrameP95:Math.round(first[Math.floor(first.length*.95)]),
                updateP95:Math.round(updates[Math.floor(updates.length*.95)]),updateMax:Math.round(updates.at(-1)),
                longFrames:slow.sort((a,b)=>b.ms-a.ms).slice(0,5),
                max:Math.round(gaps.at(-1)),over33:gaps.filter(t=>t>33.4).length,over50:gaps.filter(t=>t>50).length,
                firstLibrary:samples[0].slice(0,10).map(Math.round),
                worst:samples.map(s=>Math.round(Math.max(...s)))};
        })()"#).map_err(|e| e.to_string())?;
        until(
            &window,
            "window.navReport?.transitions===33 && one('.hero') && !one('footer')",
        )
        .await?;
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        window
            .eval_with_callback("window.navReport", move |value| {
                let _ = tx.send(value);
            })
            .map_err(|e| e.to_string())?;
        println!("WebView2 navigation (ms): {}", rx.recv().await.unwrap());
        if stress {
            until(&window, "click(one('.caption .maximize'))").await?;
            until(&window, "!one('.caption.maximized') && innerWidth===1160 && click(one('nav button:nth-child(2)'))").await?;
            open_playlists(&window).await?;
            resize_trace(&window, Some(28)).await?;
        }
        Ok(())
    });
}

async fn resize_trace(window: &WebviewWindow, radius: Option<u8>) -> Result<(), String> {
    window.eval(r#"{
        let prev=performance.now(),gaps=[],sizes=0;
        window.addEventListener('resize',()=>sizes++);
        requestAnimationFrame(function sample(){
            const now=performance.now();gaps.push(now-prev);prev=now;
            if(!window.stopResize) return requestAnimationFrame(sample);
            gaps.sort((a,b)=>a-b);
            window.resizeReport={sizes,frames:gaps.length,p95:Math.round(gaps[Math.floor(gaps.length*.95)]),
                max:Math.round(gaps.at(-1)),over33:gaps.filter(t=>t>33.4).length,over50:gaps.filter(t=>t>50).length};
        });
    }"#).map_err(|e|e.to_string())?;
    let mut durations = Vec::new();
    for i in (1..=72).chain((0..72).rev()) {
        let started = Instant::now();
        let size = tauri::LogicalSize::new(1160 + i * 9, 780 + i * 5);
        window.set_size(size).map_err(|e| e.to_string())?;
        let _ = window.inner_size().map_err(|e| e.to_string())?;
        durations.push(started.elapsed().as_micros());
        tokio::time::sleep(Duration::from_millis(8)).await;
    }
    until(
        window,
        "innerWidth===1160 && innerHeight===780 && (window.stopResize=true)",
    )
    .await?;
    until(window, "window.resizeReport?.sizes>0 && !one('footer')").await?;
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    window
        .eval_with_callback("window.resizeReport", move |value| {
            let _ = tx.send(value);
        })
        .map_err(|e| e.to_string())?;
    durations.sort_unstable();
    println!(
        "Resize: native p95 {} µs, max {} µs; WebView2 (ms) {}",
        durations[durations.len() * 95 / 100],
        durations.last().unwrap(),
        rx.recv().await.unwrap()
    );
    check_native_outline(window, radius)
}

fn seed_online_playlist(profile: &std::path::Path) {
    let lists = serde_json::json!([{
        "url":"https://soundcloud.com/test/sets/songs", "title":"Из сети",
        "tracks":[{"title":"йогуртт","artist":"капустные эпизоды","widgetId":"2115343464",
                   "durationMs":104725,"url":"https://soundcloud.com/k4pust4g4ng/jogurt-angeshk-kuriniiiv"}]
    }]);
    std::fs::write(profile.join("playlists.json"), lists.to_string()).unwrap();
}

async fn open_playlists(window: &WebviewWindow) -> Result<(), String> {
    until(window, "click(one('#library-playlists'))").await?;
    until(
        window,
        "one('#library-favorites') && !one('[data-group=builtin],.libraryTabs .pins')",
    )
    .await
}

async fn check_empty_collections(window: &WebviewWindow) -> Result<(), String> {
    until(window, "click(one('#library-playlists'))").await?;
    until(window, "parseInt(one('#library-favorites small')?.textContent)===0 && click(one('#library-queue-card'))").await?;
    until(
        window,
        "parseInt(one('.queueTools .totals')?.textContent)===0 && !one('footer')",
    )
    .await
}

#[test]
#[ignore = "isolated WebView2: create and restore a mixed playlist without playback"]
fn desktop_panorama() {
    run_with_profile(false, seed_online_playlist, |window, id, _| async move {
        let root = window
            .path()
            .app_local_data_dir()
            .map_err(|e| e.to_string())?;
        assert!(root.ends_with(&id) && id.starts_with("app.sealify.test-"));
        let sample = super::imports::tests::samples();
        *window
            .state::<super::imports::Imports>()
            .selection
            .lock()
            .unwrap() = Some(vec![sample.0.join("Файл.WAV")]);
        until(&window, "click(one('nav button:nth-child(2)'))").await?;
        until(
            &window,
            "one('.fixedPair') && click(one('#library-import'))",
        )
        .await?;
        until(&window, "click(one('[data-import=files]'))").await?;
        until(&window, "one('.importPanel .trackName')?.title==='Файл' && click(one('.libraryBar .create:enabled'))").await?;
        until(
            &window,
            "one('#library-create') && !one('dialog[open]') && click(one('.composer .entry'))",
        )
        .await?;
        window.eval(r#"{
            for(const [field,text] of [['.fields input[type=text]','Панорама'],['textarea','На закате'],['.tagField input','инди,Поп,поп']]){
                const el=document.querySelector('.editor '+field);
                el.value=text;el.dispatchEvent(new Event('input',{bubbles:true}));
            }
            const canvas=document.createElement('canvas');
            canvas.width=720;canvas.height=540;
            const ctx=canvas.getContext('2d');ctx.fillStyle='#a45439';ctx.fillRect(0,0,720,540);
            canvas.toBlob(blob=>{
                const picker=document.querySelector('.editor input[type=file]');
                const transfer=new DataTransfer();transfer.items.add(new File([blob],'picture.png',{type:'image/png'}));
                picker.files=transfer.files;picker.dispatchEvent(new Event('change',{bubbles:true}));
            });
        }"#).map_err(|e| e.to_string())?;
        until(
            &window,
            "one('.composer .clearCover') && click(one('#library-playlists'))",
        )
        .await?;
        until(&window, "one('#library-queue-card') && one('#library-tracks strong')?.textContent==='скачэные' && !one('#library-create,.composer') && one('.libraryHead .create')?.textContent.includes('Продолжить создание') && click(one('.libraryHead .create:enabled'))").await?;
        until(&window, "one('.composer .clearCover') && one('.composer .entry[aria-pressed=true]') && click(one('.composer .bottom .solid:enabled'))").await?;
        until(
            &window,
            "one('.personal .trackName')?.title==='Файл' && !one('footer')",
        )
        .await?;
        open_playlists(&window).await?;
        until(
            &window,
            "click(one('[data-group=mine] .playlistCard:last-child .list'))",
        )
        .await?;
        until(&window, "click(one('.hit .trackMore'))").await?;
        until(&window, "click([...document.querySelectorAll('#track-menu button')].find(b=>b.textContent.includes('Добавить в плейлист')))").await?;
        until(&window, "click(one('.editor[open] .entry:enabled'))").await?;
        until(&window, "!one('.editor,.libraryBar') && one('.personal .actions') && click(one('#library-playlists'))").await?;
        until(&window, "one('[data-group=mine] strong')?.textContent==='Панорама' && click(one('[data-group=mine] .pin:enabled'))").await?;
        until(&window, "one('.pin[aria-pressed=true]:enabled') && one('header .pins img') && one('.sortField select')").await?;
        let data: serde_json::Value = serde_json::from_slice(
            &std::fs::read(root.join("shelves.json")).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        assert_eq!(data["pins"][0], data["personal"][0]["key"]);
        let details = &data["details"][data["pins"][0].as_str().unwrap()];
        assert_eq!(details["tags"], serde_json::json!(["инди", "Поп"]));
        assert_eq!(details["description"], "На закате");
        assert!(
            details["cover"]
                .as_str()
                .unwrap()
                .starts_with("data:image/webp;base64,")
        );
        let tracks = &data["personal"][0]["tracks"];
        assert_eq!(tracks[0]["local"].as_str().unwrap().len(), 64);
        assert!(tracks[1]["track"]["widgetId"].is_string());
        assert!(root.join("playlists.json").exists());
        until(
            &window,
            "click(one('#library-favorites + .specialPin:enabled'))",
        )
        .await?;
        until(&window, "one('#library-pin-1')?.ariaLabel==='Любимые' && !one('header [data-pin] span') && one('#library-tracks + .specialPin:disabled') && click(one('#library-pin-0'))").await?;
        until(&window, "one('#library-pin-0[aria-selected=true] span')?.textContent==='Панорама' && !one('#library-pin-1 span,nav [aria-current]') && one('.playlistActions [aria-pressed=true]:enabled')").await?;
        window.eval(r#"document.querySelector('#library-pin-0').dispatchEvent(new KeyboardEvent('keydown', {key:'ArrowRight',code:'ArrowRight',shiftKey:true,bubbles:true,cancelable:true}))"#).map_err(|e| e.to_string())?;
        until(&window, "one('#library-pin-0')?.ariaLabel==='Любимые' && one('header #library-pin-1[aria-selected=true]')?.ariaLabel==='Панорама' && one('#library-content').ariaLabel==='Панорама' && !one('.libraryTabs')").await?;
        let reordered: serde_json::Value = serde_json::from_slice(
            &std::fs::read(root.join("shelves.json")).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        assert_eq!(
            reordered["pins"],
            serde_json::json!(["system:favorites", data["pins"][0]])
        );
        assert_eq!(reordered["personal"], data["personal"]);
        assert_eq!(reordered["details"], data["details"]);
        window.reload().map_err(|e| e.to_string())?;
        until(
            &window,
            "one('.hero') && click(one('nav button:nth-child(2)'))",
        )
        .await?;
        until(&window, "click(one('#library-playlists'))").await?;
        until(&window, "one('.pin[aria-pressed=true]') && one('#library-pin-0')?.ariaLabel==='Любимые' && one('#library-pin-1')?.ariaLabel==='Панорама' && click(one('#library-pin-1'))").await?;
        until(&window, "one('.personal .trackName')?.title==='Файл' && document.querySelectorAll('.personal .track').length===2 && !one('footer')").await?;
        until(&window, "one('.personal .customCover')?.naturalWidth===512 && one('.playlistTags')?.textContent.includes('инди')").await?;
        check_empty_collections(&window).await
    });
}

#[test]
#[ignore = "isolated WebView2: repeated resize with default settings"]
fn desktop_resize() {
    run_desktop(|window, _, _| async move {
        until(&window, "one('main[aria-busy=false]') && !one('.startup') && click(one('nav button:nth-child(2)'))").await?;
        open_playlists(&window).await?;
        resize_trace(&window, None).await
    });
}

#[test]
#[ignore = "live YouTube video on an isolated Yandex bookmark, muted official player"]
fn desktop_youtube_source() {
    run_desktop(|window, id, _| async move {
        let app = window.app_handle();
        let root = app.path().app_local_data_dir().map_err(|e| e.to_string())?;
        assert!(root.ends_with(&id) && id.starts_with("app.sealify.test-"));
        until(&window, "one('main[aria-busy=false]')").await?;
        let original = "https://music.yandex.ru/album/43964694/track/155796931";
        let track = serde_json::from_value(serde_json::json!({
            "url":original,"artist":"Sealify Studio","title":"Bookmark",
            "catalog":{"provider":"yandex","downloadable":false}
        }))
        .unwrap();
        super::library::set_favorite(app.clone(), track, true).await?;
        let dir = super::library::folder(app, original)?;
        let before = std::fs::read(dir.join("track.json")).unwrap();
        window.reload().map_err(|e| e.to_string())?;
        until(
            &window,
            "one('main[aria-busy=false]') && click(one('nav button:nth-child(2)'))",
        )
        .await?;
        until(&window, "click(one('#library-playlists'))").await?;
        until(&window, "click(one('#library-favorites'))").await?;
        window
            .eval("window.dispatchEvent(new KeyboardEvent('keydown',{code:'KeyM'}))")
            .map_err(|e| e.to_string())?;
        until(&window, "click(one('.library .trackMore'))").await?;
        until(&window,"click([...document.querySelectorAll('#track-menu button')].find(b=>b.textContent.includes('Источник звука')))").await?;
        until(&window,"one('.audioSourceDialog input') && (window.link=one('.audioSourceDialog input'),link.value='https://youtu.be/BnPSlU0EimI?si=share',link.dispatchEvent(new Event('input',{bubbles:true})),true)").await?;
        until(
            &window,
            "click(one('.audioSourceDialog form button:enabled'))",
        )
        .await?;
        until(&window,"one('.audioSourceDialog [data-logo-source=youtube]') && click(one('.audioSourceDialog .solid:enabled'))").await?;
        until(&window,"!one('.audioSourceDialog') && one('.trackName').dataset.source==='youtube' && !one('footer') && click(one('.trackPlay'))").await?;
        until(
            &window,
            "one('footer .song')?.title==='Bookmark' && one('footer .songInfo .liked')",
        )
        .await?;
        until(
            &window,
            "one('.serviceFrame iframe')?.src.includes('youtube.com/embed/BnPSlU0EimI')",
        )
        .await?;
        until(
            &window,
            "one('footer .provider')?.textContent.trim()==='YouTube'",
        )
        .await?;
        until(&window, "+clock.value>500 && click(one('footer .toggle'))").await?;
        until(&window, "one('footer .toggle').title==='Воспроизвести'").await?;
        assert_eq!(before, std::fs::read(dir.join("track.json")).unwrap());
        assert!(super::library::audio_file(&dir).is_none());
        println!(
            "YouTube: direct link confirmed, playback clock advanced under the original Yandex bookmark, pause OK"
        );
        Ok(())
    });
}

#[test]
#[ignore = "isolated WebView2: swap two downloaded WAVs while keeping the original bookmark"]
fn desktop_audio_sources() {
    run_desktop(|window, id, _| async move {
        let root = window
            .path()
            .app_local_data_dir()
            .map_err(|e| e.to_string())?;
        assert!(root.ends_with(&id) && id.starts_with("app.sealify.test-"));
        let app = window.app_handle();
        let original = "https://music.yandex.ru/album/54/track/321";
        let other = "https://hearthis.at/sealify/north";
        let dir = super::library::folder(app, original)?;
        let file = |name: &str| std::fs::read(dir.join(name)).unwrap();
        until(&window, "one('main[aria-busy=false]')").await?;
        for (url, provider, seconds) in [(original, "yandex", 18), (other, "hearthis", 19)] {
            let folder = super::library::folder(app, url)?;
            let track = serde_json::from_value(serde_json::json!({
                "url":url,"artist":"Sealify Studio","title":"North","durationMs":seconds*1000,
                "catalog":{"provider":provider,"downloadable":false}
            }))
            .unwrap();
            super::library::set_favorite(app.clone(), track, true).await?;
            std::fs::write(
                folder.join("audio.wav"),
                super::imports::tests::silence(seconds),
            )
            .unwrap();
        }
        let original_info = file("track.json");
        let original_audio = file("audio.wav");
        let library = "one('main[aria-busy=false]') && click(one('nav button:nth-child(2)'))";
        let menu = "click([...document.querySelectorAll('#track-menu button')].find(b=>b.textContent.includes('Источник звука')))";
        window.reload().map_err(|e| e.to_string())?;
        until(&window, library).await?;
        until(&window, "click(one('#library-playlists'))").await?;
        until(&window, "click(one('#library-favorites'))").await?;
        until(&window,"click(one('.library .trackName[data-source=yandex]')?.closest('.track')?.querySelector('.trackMore'))").await?;
        until(&window, menu).await?;
        until(
            &window,
            "click(one('.audioSourceDialog [data-logo-source=hearthis]')?.closest('button'))",
        )
        .await?;
        until(&window, "click(one('.audioSourceDialog .solid:enabled'))").await?;
        until(&window,"!one('.audioSourceDialog') && !one('footer') && document.querySelectorAll('.library .trackName[data-source=hearthis]').length===2").await?;
        let saved: serde_json::Value =
            serde_json::from_slice(&std::fs::read(root.join("audio-sources.json")).unwrap())
                .unwrap();
        assert_eq!(saved[original]["track"]["url"], other);
        window.reload().map_err(|e| e.to_string())?;
        until(&window, library).await?;
        until(&window, "click(one('#library-playlists'))").await?;
        until(&window, "click(one('#library-favorites'))").await?;
        until(
            &window,
            "document.querySelectorAll('.library .trackName[data-source=hearthis]').length===2",
        )
        .await?;
        window
            .eval("window.dispatchEvent(new KeyboardEvent('keydown',{code:'KeyM'}))")
            .map_err(|e| e.to_string())?;
        until(&window,"click([...document.querySelectorAll('.library .track')].find(t=>t.querySelector('time')?.textContent==='0:18')?.querySelector('.trackPlay'))").await?;
        until(&window,"+clock.max===19000 && +clock.value>500 && one('footer .song').title==='North' && one('footer .provider')?.textContent==='HearThis' && click(one('footer .toggle'))").await?;
        until(&window,"one('footer .toggle').title==='Воспроизвести' && (window.at=+clock.value,click(one('.library .track.current .trackMore')))").await?;
        until(&window, menu).await?;
        until(&window, "click(one('.audioSourceDialog .choice'))").await?;
        until(&window, "click(one('.audioSourceDialog .solid:enabled'))").await?;
        until(&window,"!one('.audioSourceDialog') && +clock.value===window.at && one('footer .toggle').title==='Воспроизвести' && click(one('footer .toggle'))").await?;
        until(&window,"+clock.max===18000 && +clock.value>window.at && one('footer .provider')?.textContent==='Яндекс Музыка' && one('footer .songInfo .liked')").await?;
        assert_eq!(file("track.json"), original_info);
        assert_eq!(file("audio.wav"), original_audio);
        assert!(dir.join("liked").is_file());
        println!(
            "Two WAVs: 18s bookmark, 19s playback, persistence, paused reset, seek and original files OK"
        );
        Ok(())
    });
}

#[test]
#[ignore = "isolated WebView2: count real WAV playback across pause, replay and reload"]
fn desktop_play_counts() {
    run_desktop(|window, id, _| async move {
        let root = window
            .path()
            .app_local_data_dir()
            .map_err(|e| e.to_string())?;
        assert!(root.ends_with(&id) && id.starts_with("app.sealify.test-"));
        let sample = super::imports::tests::samples();
        *window
            .state::<super::imports::Imports>()
            .selection
            .lock()
            .unwrap() = Some(vec![sample.0.join("Файл.WAV")]);
        until(&window, "click(one('nav button:nth-child(2)'))").await?;
        until(&window, "click(one('#library-import'))").await?;
        window
            .eval("window.dispatchEvent(new KeyboardEvent('keydown',{code:'KeyM'}))")
            .map_err(|e| e.to_string())?;
        until(&window, "click(one('[data-import=files]'))").await?;
        until(&window, "one('.track .playCount')?.textContent.trim()==='0' && click(one('.importPanel .trackPlay'))").await?;
        until(&window, "+clock.value>900 && one('.track .playCount').textContent.trim()==='0' && click(one('footer .toggle'))").await?;
        until(
            &window,
            "one('footer .toggle').title==='Воспроизвести' && click(one('footer .toggle'))",
        )
        .await?;
        until(&window, "one('.track .playCount').textContent.trim()==='1' && +clock.value>=6000 && click(one('.track .icon[aria-label=\\\"Любимые в Sealify\\\"]'))").await?;
        until(
            &window,
            "one('.track .liked') && click(one('#library-playlists'))",
        )
        .await?;
        until(&window, "click(one('#library-favorites'))").await?;
        until(&window, "one('.track .playCount')?.textContent.trim()==='1' && click(one('.collectionHeading .solid'))").await?;
        until(
            &window,
            "one('.track .playCount').textContent.trim()==='2' && click(one('footer .toggle'))",
        )
        .await?;
        until(&window, "one('footer .toggle').title==='Воспроизвести'").await?;
        window.reload().map_err(|e| e.to_string())?;
        until(&window, "one('main[aria-busy=false]') && one('main .track .playCount')?.textContent.trim()==='2' && !one('footer')").await?;
        let data: serde_json::Value = serde_json::from_slice(
            &std::fs::read(root.join("play-counts.json")).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        let rows = data.as_object().unwrap();
        assert_eq!(rows.len(), 1);
        let (key, row) = rows.iter().next().unwrap();
        assert!(key.starts_with("local:"));
        assert_eq!(row["count"], 2);
        assert_eq!(row["recent"].as_array().unwrap().len(), 2);
        Ok(())
    });
}

#[test]
#[ignore = "isolated local imports, silent WAV, muted audio and captured Discord"]
fn desktop_imports() {
    run_desktop(|window, id, presence| async move {
        let root = window
            .path()
            .app_local_data_dir()
            .map_err(|e| e.to_string())?;
        if !root.ends_with(&id) || root.join("Imports").exists() {
            return Err("Expected isolated imports".into());
        }
        let sample = super::imports::tests::samples();
        let choose = |name: &str| {
            *window
                .state::<super::imports::Imports>()
                .selection
                .lock()
                .unwrap() = Some(vec![sample.0.join(name)]);
        };
        until(&window, "click(one('nav button:nth-child(2)'))").await?;
        until(&window, "click(one('#library-import'))").await?;
        window
            .eval("window.dispatchEvent(new KeyboardEvent('keydown',{code:'KeyM'}))")
            .map_err(|e| e.to_string())?;
        choose("Файл.WAV");
        until(&window, "click(one('[data-import=files]'))").await?;
        until(&window,"!one('footer') && one('.importPanel .trackName')?.title==='Файл' && click(one('.importPanel .trackPlay'))").await?;
        until(&window,"one('footer .song').title==='Файл' && one('.volume').value==='0' && Number(clock.value)>250 && (window.before=Number(clock.value),window.transport=one('footer'),true)").await?;
        until(&window, "one('.wave path')?.getAttribute('d')?.length>0").await?;
        choose("Album");
        until(&window, "click(one('[data-import=folder]'))").await?;
        until(&window,"one('.importPanel .trackName')?.title==='В папке' && one('.importPanel .status').innerText.includes('Пропущено: 1') && Number(clock.value)>window.before && click(one('.toggle'))").await?;
        until(
            &window,
            "one('.toggle').title==='Воспроизвести' && (window.pausedTime=clock.value,true)",
        )
        .await?;
        choose("music.ZIP");
        until(&window, "click(one('[data-import=zip]'))").await?;
        until(&window,"one('.importPanel .trackName')?.title==='Из архива' && one('.status').innerText.includes('Уже есть: 1') && window.transport===one('footer') && clock.value===window.pausedTime && click(one('.importPanel .status .minor'))").await?;
        until(&window,"document.querySelectorAll('#library-content .track').length===3 && one('.toggle').title==='Воспроизвести' && one('footer .skip[aria-label=\"Следующий трек\"]').dispatchEvent(new PointerEvent('pointerenter',{pointerType:'mouse'}))").await?;
        until(&window,"one('#skip-preview strong')?.textContent==='В папке' && clock.value===window.pausedTime && click(one('footer .skip[aria-label=\"Следующий трек\"]'))").await?;
        until(&window,"one('footer .song').title==='В папке' && Number(clock.value)>250 && one('#skip-preview strong')?.textContent==='Из архива' && click(one('footer .skip[aria-label=\"Следующий трек\"]'))").await?;
        until(&window,"one('footer .song').title==='Из архива' && Number(clock.value)>250 && one('.volume').value==='0' && click(one('.toggle'))").await?;
        until(
            &window,
            "one('.toggle').title==='Воспроизвести' && click(one('footer .songInfo .icon'))",
        )
        .await?;
        until(
            &window,
            "one('footer .songInfo .icon').ariaPressed==='true'",
        )
        .await?;
        until(&window, "click(one('#library-playlists'))").await?;
        until(&window, "click(one('#library-favorites'))").await?;
        until(&window,"one('#library-content .trackName')?.title==='Из архива' && click(one('#library-content .trackPlay'))").await?;
        until(
            &window,
            "one('.toggle').title==='Пауза' && click(one('footer .queueLink'))",
        )
        .await?;
        until(&window,"one('.queueOrigin strong')?.textContent==='Любимые' && document.querySelectorAll('#library-content .track').length===1 && one('.track.current .trackName')?.title==='Из архива'").await?;
        until(&window, "click(one('nav button:first-child'))").await?;
        until(&window, "one('.homeRecent h2')?.textContent==='Недавно слушали' && Array.from(document.querySelectorAll('.homeRecent .trackName'),e=>e.title).join('|')==='Из архива|В папке|Файл' && window.transport===one('footer')").await?;
        until(&window, r#"one('.homeLikes .liked') && click(one('.homeLikes [aria-label="Добавить в плейлист: Из архива"]:enabled'))"#).await?;
        until(&window, r#"one('.editor[open] h2')?.textContent==='Добавить в плейлист' && click(one('.editor [aria-label="Закрыть"]'))"#).await?;
        until(
            &window,
            "!one('.editor[open]') && one('.homeLikes .liked') && window.transport===one('footer')",
        )
        .await?;
        if presence
            .borrow()
            .as_ref()
            .is_some_and(|card| card.get("buttons").is_some() || card.get("details_url").is_some())
        {
            return Err("Shared a private path".into());
        }
        println!(
            "Imports: file, nested folder and ZIP played in order, 1 duplicate and 1 invalid skipped, pause stayed frozen."
        );
        Ok(())
    });
}

#[test]
#[ignore = "live public Yandex playlist, isolated library, no playback"]
fn desktop_playlist_import() {
    check_playlist_import(
        "https://music.yandex.ru/playlists/ps.4d7be3f1-4621-4a06-8d99-00336ef27d13",
    );
}

#[test]
#[ignore = "live public SoundCloud likes, isolated library, no playback"]
fn desktop_likes_import() {
    run_desktop(|window, _, _| async move {
        until(&window, "click(one('nav button:nth-child(2)'))").await?;
        until(&window, "click(one('#library-import'))").await?;
        until(&window, "one('.transfer input')").await?;
        window
            .eval(
                r#"{
            const input = document.querySelector('.transfer input');
            input.value='https://soundcloud.com/monstercat/likes';
            input.dispatchEvent(new Event('input',{bubbles:true}));
        }"#,
            )
            .map_err(|e| e.to_string())?;
        until(&window, "click(one('.transfer form .solid:enabled'))").await?;
        until_within(
            &window,
            "one('.transfer .numbers') && !one('footer')",
            Duration::from_secs(135),
        )
        .await?;
        let app = window.app_handle().clone();
        assert!(
            crate::library::playlists::saved_playlists(app.clone())
                .await?
                .is_empty()
        );
        assert!(crate::library::saved_tracks(app.clone()).await?.is_empty());
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        window
            .eval_with_callback(
                "document.querySelector('.transfer .numbers').innerText",
                move |value| {
                    let _ = tx.send(value);
                },
            )
            .map_err(|e| e.to_string())?;
        println!("Preview: {}", rx.recv().await.unwrap());
        until(&window,"(window.expected=one('.transfer .numbers strong').textContent.match(/\\d+/g).map(Number),click(one('.transfer .actions .solid')))").await?;
        until(
            &window,
            "one('.transfer .queued') && !one('footer') && click(one('.transfer .actions .solid'))",
        )
        .await?;
        assert!(crate::library::saved_tracks(app.clone()).await?.is_empty());
        let lists =
            serde_json::to_value(crate::library::playlists::saved_playlists(app).await?).unwrap();
        assert_eq!(lists.as_array().unwrap().len(), 1);
        assert_eq!(lists[0]["url"], "https://soundcloud.com/monstercat/likes");
        let rows = lists[0]["tracks"].as_array().unwrap();
        assert!(rows.iter().all(|row| row["widgetId"].is_string()));
        println!(
            "SoundCloud: {} tracks in the separate playlist; no favorites",
            rows.len()
        );
        until(
            &window,
            &format!("window.expected[0]==={} && +one('.personal .listStats')?.dataset.count===window.expected[0] && !one('footer')", rows.len()),
        )
        .await?;
        assert!(rows.len() > 20, "Only the first page of likes was loaded");
        check_empty_collections(&window).await?;
        Ok(())
    });
}

#[test]
#[ignore = "WebView2, synthetic Spotify export, isolated library, no playback"]
fn desktop_spotify_export_import() {
    run_desktop(|window, _, _| async move {
        until(&window, "click(one('nav button:nth-child(2)'))").await?;
        until(&window, "click(one('#library-import'))").await?;
        let choose = r#"click(one('.likesSources button[aria-label="Лайки · Spotify"]:enabled'))"#;
        let upload = r#"{
            const picker = document.querySelector('.transfer input[type=file]');
            const tracks = Array.from({length:10000}, (_,i)=>({
                track:`Song ${i}`,artist:'Band',uri:'spotify:track:'+String(i+1).padStart(22,'0')
            }));
            const transfer = new DataTransfer();
            transfer.items.add(new File([JSON.stringify({tracks})],'YourLibrary.json',{type:'application/json'}));
            picker.files = transfer.files;
            picker.dispatchEvent(new Event('change',{bubbles:true}));
        }"#;
        until(&window, choose).await?;
        window
            .eval(r#"{
                const read = File.prototype.text;
                File.prototype.text = function() {
                    File.prototype.text = read;
                    return new Promise(resolve => window.resumeImport = () => resolve(read.call(this)));
                };
            }"#)
            .map_err(|e| e.to_string())?;
        window.eval(upload).map_err(|e| e.to_string())?;
        until(&window, "window.resumeImport && one('.transfer .checking') && one('header .transferTab') && click(one('nav button:first-child'))").await?;
        until(&window, "one('.hero') && !one('.transfer') && one('header .transferTab') && (window.resumeImport(),true)").await?;
        until(
            &window,
            "one('.hero') && one('header .transferTab strong')?.textContent==='10000'",
        )
        .await?;
        window
            .set_size(tauri::LogicalSize::new(700, 540))
            .map_err(|e| e.to_string())?;
        until(&window, "Math.abs(innerWidth-700)<=1 && one('header').scrollWidth<=innerWidth+1 && one('header .transferTab strong').offsetWidth>0 && click(one('header .transferTab'))").await?;
        until(&window, "one('.transfer .numbers strong')?.textContent.includes('10000 из 10000') && one('.transfer input').value==='YourLibrary.json' && !one('footer')").await?;
        let app = window.app_handle().clone();
        assert!(crate::library::saved_tracks(app.clone()).await?.is_empty());
        assert!(
            crate::library::playlists::saved_playlists(app.clone())
                .await?
                .is_empty()
        );
        until(&window, "click(one('.transfer .actions .solid'))").await?;
        until(
            &window,
            "one('.transfer .queued') && !one('header .transferTab') && !one('footer')",
        )
        .await?;
        check_empty_collections(&window).await?;
        assert!(crate::library::saved_tracks(app.clone()).await?.is_empty());
        let lists =
            serde_json::to_value(crate::library::playlists::saved_playlists(app).await?).unwrap();
        assert_eq!(lists.as_array().unwrap().len(), 1);
        assert_eq!(
            lists[0]["url"],
            "https://open.spotify.com/collection/tracks"
        );
        assert_eq!(lists[0]["tracks"].as_array().unwrap().len(), 10_000);
        assert_eq!(lists[0]["tracks"][9999]["title"], "Song 9999");
        window.reload().map_err(|e| e.to_string())?;
        until(
            &window,
            "one('.hero') && click(one('nav button:nth-child(2)'))",
        )
        .await?;
        until(&window, "click(one('#library-playlists'))").await?;
        until(
            &window,
            "parseInt(one('#library-favorites small')?.textContent)===0 && click(one('.personal .list'))",
        )
        .await?;
        until(&window, "+one('.personal .listStats')?.dataset.count===10000 && !one('.headActions,#library-import') && one('.playlistSearch .quickFilter input')").await?;
        window.eval("{const search=document.querySelector('.playlistSearch .quickFilter input'); search.value='Song 9999'; search.dispatchEvent(new Event('input',{bubbles:true}));}").map_err(|e|e.to_string())?;
        until(&window, "one('.playlistSearch small')?.textContent==='1 из 10000' && one('.personal .trackName')?.title==='Song 9999' && click(one('.playlistSearch .quickFilter button'))").await?;
        until(&window, r#"one('.personal .trackName')?.title==='Song 0' && click(one('.playlistActions [aria-label="Обновить лайки"]'))"#).await?;
        until(
            &window,
            "one('.transfer input[type=file]') && one('.transfer form .solid:enabled')",
        )
        .await?;
        window.eval(upload).map_err(|e| e.to_string())?;
        until(&window, "one('.transfer .numbers')?.textContent.includes('Уже в плейлисте: 10000') && one('.transfer .actions .solid')?.textContent.includes('Подтвердить замену')").await?;
        Ok(())
    });
}

#[test]
#[ignore = "live public SoundCloud set via Widget API, isolated library, no playback"]
fn desktop_soundcloud_set_import() {
    let source = std::env::var("SEALIFY_TEST_SOUNDCLOUD_SET")
        .unwrap_or_else(|_| "https://soundcloud.com/forss/sets/soulhack".into());
    assert!(crate::soundcloud::sets::set_path(&source).is_some());
    check_playlist_import(&source);
}

fn check_playlist_import(source: &str) {
    let source = source.to_owned();
    run_desktop(move |window, _, _| async move {
        until(&window, "click(one('nav button:nth-child(2)'))").await?;
        until(&window, "click(one('#library-import'))").await?;
        until(&window, "one('.transfer input')").await?;
        let file = window
            .path()
            .app_local_data_dir()
            .map_err(|e| e.to_string())?
            .join("playlists.json");
        let input = serde_json::to_string(&format!("{source}?utm_source=share")).unwrap();
        if source.starts_with("https://soundcloud.com/")
            && std::env::var_os("SEALIFY_TEST_SILENT_WIDGET").is_some()
        {
            window.eval("window.addEventListener('message',e=>{if(e.origin==='https://w.soundcloud.com')e.stopImmediatePropagation();},true)").map_err(|e| e.to_string())?;
        }
        window
            .eval(format!(
                r#"{{
            const url = document.querySelector('.transfer input');
            url.value = {input};
            url.dispatchEvent(new Event('input',{{bubbles:true}}));
        }}"#
            ))
            .map_err(|e| e.to_string())?;
        until(&window, "click(one('.transfer form .solid:enabled'))").await?;
        until(
            &window,
            "one('.transfer .numbers') && one('.transfer .actions .solid') && !one('footer')",
        )
        .await?;
        assert!(!file.exists());
        until(&window, "click(one('.transfer form .minor'))").await?;
        until(
            &window,
            "!one('.transfer .numbers') && click(one('.transfer form .solid'))",
        )
        .await?;
        until(&window, "one('.transfer .actions .solid')").await?;
        assert!(!file.exists());
        until(&window,"(window.expected=one('.transfer .numbers strong').textContent.match(/\\d+/g).map(Number),click(one('.transfer .actions .solid')))").await?;
        until(
            &window,
            "one('.transfer .queued') && !one('footer') && click(one('.transfer .actions .solid'))",
        )
        .await?;
        let data: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&file).map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())?;
        let n = data[0]["tracks"].as_array().unwrap().len();
        assert!(n > 0 && n <= 2000);
        assert_eq!(data[0]["url"], source);
        if source.starts_with("https://soundcloud.com/") {
            let ids: Vec<_> = data[0]["tracks"]
                .as_array()
                .unwrap()
                .iter()
                .map(|row| row["widgetId"].as_str().unwrap())
                .collect();
            let client = window.state::<crate::soundcloud::SearchClient>();
            let page = crate::soundcloud::sets::public_index(&client, &source).await?;
            let expected: Vec<_> = page
                .ids
                .into_iter()
                .flatten()
                .map(|id| id.to_string())
                .collect();
            if ids != expected {
                return Err(format!("Expected {expected:?} in order, got {ids:?}"));
            }
            println!("Verified all {n} original SoundCloud IDs in order");
        }
        until(&window, &format!("window.expected[0]==={n} && window.expected[1]>={n} && one('.personal .track') && +one('.personal .listStats')?.dataset.count==={n} && !one('footer')")).await?;
        check_empty_collections(&window).await?;
        println!(
            "{source}: {n} tracks in the preview and on disk. Cancel, confirmation, unchanged queue and likes OK."
        );
        Ok(())
    });
}

#[test]
#[ignore = "library cards with real playback; isolated profile, muted audio and captured Discord"]
fn desktop_library_cards() {
    run_desktop(|window, _, mut presence| async move {
        until(&window, "click(one('nav button:nth-child(2)'))").await?;
        until(&window,"document.querySelectorAll('.fixedPair .open').length===3 && !one('.libraryTabs,.library h1,footer') && click(one('#library-favorites'))").await?;
        until(&window,"one('.collectionHeading h2')?.textContent.includes('Любимые') && one('#library-content .empty') && click(one('.libraryBar .back'))").await?;
        until(&window, "click(one('#library-queue-card'))").await?;
        until(&window,"one('.playingCard') && one('#library-content .empty') && !one('footer') && click(one('header .search'))").await?;
        window
            .eval("window.dispatchEvent(new KeyboardEvent('keydown',{code:'KeyM'}))")
            .map_err(|e| e.to_string())?;
        until(&window, "input && (input.value='@bleoodbath',input.dispatchEvent(new Event('input',{bubbles:true})),true)").await?;
        until(&window, "play('cryn innis coupe')").await?;
        until(&window,"one('footer .song').title==='cryn innis coupe' && one('.volume').value==='0' && Number(clock.value)>250 && click(one('footer .songInfo .icon'))").await?;
        until(&window,"one('footer .songInfo .icon').ariaPressed==='true' && (window.clockAt=Number(clock.value),window.bar=one('footer'),click(one('footer .queueLink')))").await?;
        until(&window,"one('.playingCard') && one('.library .track.current .trackName').title==='cryn innis coupe' && one('.queueState') && one('.library .track:not(.current)') && click(one('#library-playlists'))").await?;
        until(&window, "click(one('#library-favorites'))").await?;
        until(&window,"one('.collectionHeading h2')?.textContent.includes('Любимые') && one('.library .trackName')?.title==='cryn innis coupe' && click(one('#library-playlists'))").await?;
        until(
            &window,
            "one('.fixedPair') && click(one('#library-tracks'))",
        )
        .await?;
        until(&window, "click(one('.libraryBar .filter'))").await?;
        until(&window,"one('.collectionHeading h2')?.textContent.includes('Все треки') && one('.track.current') && window.bar===one('footer') && Number(clock.value)>window.clockAt && click(one('.toggle'))").await?;
        expect_status(&mut presence, "cryn innis coupe", true).await?;
        window
            .set_size(tauri::LogicalSize::new(700, 540))
            .map_err(|e| e.to_string())?;
        until(&window,"innerWidth<=701 && one('.queueLink').getBoundingClientRect().width>0 && click(one('.queueLink'))").await?;
        until(&window,"one('.queueState')?.innerText==='На паузе' && one('.libraryBar').scrollWidth<=one('.libraryBar').clientWidth && one('footer').scrollWidth<=innerWidth && window.bar===one('footer') && document.querySelectorAll('footer').length===1").await?;
        println!(
            "Library: three cards, favorites, queue, single advancing transport, pause and 700x540 OK"
        );
        Ok(())
    });
}

#[test]
#[ignore = "live public SoundCloud track page in isolated WebView2"]
fn desktop_track_details() {
    run_with_profile(false, seed_online_playlist, |window, _, _| async move {
        until(&window, "click(one('nav button:nth-child(2)'))").await?;
        open_playlists(&window).await?;
        until(
            &window,
            "click(one('[data-group=mine] .playlistCard .list'))",
        )
        .await?;
        until(&window, "click(row('йогуртт'))").await?;
        until(&window, "one('main .trackPage h1')?.textContent==='йогуртт' && one('.trackPage article bdi') && one('.trackPage article p')?.textContent.length>0 && !one('dialog[open],footer')").await?;
        until(&window, "click(one('.trackPage .goBack'))").await?;
        until(&window, "!one('.trackPage,footer') && row('йогуртт')").await?;
        Ok(())
    });
}

#[test]
#[ignore = "live SoundCloud recommendations in WebView2; output muted"]
fn desktop_playlist_recommendations() {
    run_with_profile(false, seed_online_playlist, |window, _, _| async move {
        until(&window, "click(one('nav button:nth-child(2)'))").await?;
        open_playlists(&window).await?;
        until(
            &window,
            "click(one('[data-group=mine] .playlistCard .list'))",
        )
        .await?;
        window
            .eval("window.dispatchEvent(new KeyboardEvent('keydown',{code:'KeyM'}))")
            .map_err(|e| e.to_string())?;
        until(
            &window,
            "one('.personal .hit') && click(one('.discovery .more button'))",
        )
        .await?;
        until(&window, "one('.pick .listen') && !one('.discovery .spin')").await?;
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        window
            .eval_with_callback(
                r#"(() => {
                    const rows = [...document.querySelectorAll('.pick .whyPanel')];
                    const count = s => rows.filter(r=>r.textContent.includes(s)).length;
                    return {total:rows.length,waves:count('Сравнили форму волны'),
                        genre:count('жанр:'),bpm:count('BPM'),guest:count('общий участник:'),
                        producer:count('продюсер:'),network:count('SoundCloud'),
                        samples:rows.slice(0,3).map(r=>r.previousElementSibling.title)};
                })()"#,
                move |value| {
                    let _ = tx.send(value);
                },
            )
            .map_err(|e| e.to_string())?;
        println!("Playlist matches: {}", rx.recv().await.unwrap());
        until(
            &window,
            "!one('footer') && document.querySelectorAll('.pick .whyPanel').length===document.querySelectorAll('.pick').length && click(one('.pick .listen'))",
        )
        .await?;
        until(
            &window,
            "Number(clock?.value)>300 && one('.toggle').title==='Пауза'",
        )
        .await?;
        until(&window, "click(one('.toggle'))").await?;
        until(&window, "click(one('nav button:nth-child(2)'))").await?;
        open_playlists(&window).await?;
        until(
            &window,
            "click(one('[data-group=mine] .playlistCard .list'))",
        )
        .await?;
        until(
            &window,
            "document.querySelectorAll('.personal .hit').length===1",
        )
        .await?;
        Ok(())
    });
}

fn run_desktop<F, Fut>(test: F)
where
    F: FnOnce(WebviewWindow, String, Presence) -> Fut + Send + 'static,
    Fut: std::future::Future<Output = Result<(), String>> + Send + 'static,
{
    run_window(false, test)
}

fn run_window<F, Fut>(pixel_test: bool, test: F)
where
    F: FnOnce(WebviewWindow, String, Presence) -> Fut + Send + 'static,
    Fut: std::future::Future<Output = Result<(), String>> + Send + 'static,
{
    run_with_profile(pixel_test, |_| {}, test)
}

fn run_with_profile<F, Fut>(pixel_test: bool, prepare: fn(&std::path::Path), test: F)
where
    F: FnOnce(WebviewWindow, String, Presence) -> Fut + Send + 'static,
    Fut: std::future::Future<Output = Result<(), String>> + Send + 'static,
{
    run_profile(pixel_test, prepare, None, test)
}

fn run_profile<F, Fut>(
    pixel_test: bool,
    prepare: fn(&std::path::Path),
    shared: Option<u64>,
    test: F,
) where
    F: FnOnce(WebviewWindow, String, Presence) -> Fut + Send + 'static,
    Fut: std::future::Future<Output = Result<(), String>> + Send + 'static,
{
    super::runtime::locate();
    let mut context = tauri::generate_context!();
    let nonce = shared.unwrap_or_else(|| getrandom::u64().unwrap());
    let id = format!("app.sealify.test-{nonce:x}");
    let profile_id = id.clone();
    context.config_mut().identifier.clone_from(&id);
    let config = &mut context.config_mut().app.windows[0];
    assert!(config.transparent && config.background_color.is_none());
    config.title = "Sealify · Проверка воспроизведения".into();
    config.focus = false;
    config.focusable = pixel_test;
    config.always_on_bottom = !pixel_test;
    config.visible = !pixel_test;
    config.skip_taskbar = true;
    config.additional_browser_args = Some("--mute-audio".into());
    let (tx, rx) = std::sync::mpsc::channel();
    let (closed, close_event) = std::sync::mpsc::channel();
    let (finished, stopped) = tokio::sync::oneshot::channel();
    let app = super::player_app()
        .any_thread()
        .setup(move |app| {
            super::setup(app)?;
            let main = app.get_webview_window("main").unwrap();
            if std::env::var_os("SEALIFY_TEST_GLASS").is_some() {
                let dir = main.path().app_local_data_dir()?;
                assert!(dir.ends_with(&id) && id.starts_with("app.sealify.test-"));
                let mut settings = serde_json::to_value(crate::preferences::Preferences::default())?;
                settings["glass"] = serde_json::json!({"enabled":true,"tone":"dark","transparency":60,"blur":36,"radius":28,"shine":100,"coverBackground":true});
                settings["animationSpeed"] = 125.into();
                crate::storage::write(&dir.join("preferences.json"), &serde_json::to_vec(&settings)?)?;
            }
            if !pixel_test {
                main.set_ignore_cursor_events(true)?;
            }
            let presence = app.state::<super::discord::Discord>().capture();
            main.on_window_event(move |event| {
                if matches!(event, tauri::WindowEvent::CloseRequested { .. }) {
                    let _ = closed.send(());
                }
            });
            let app = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                let result = tokio::time::timeout(
                    Duration::from_secs(360),
                    test(main.clone(), id, presence),
                )
                .await;
                let success = matches!(result, Ok(Ok(())));
                let _ = tx.send((result, Instant::now()));
                if !success
                    || main
                        .eval("document.querySelector('.caption .close').click()")
                        .is_err()
                    || tokio::time::timeout(Duration::from_secs(3), stopped)
                        .await
                        .is_err()
                {
                    app.exit(0);
                }
            });
            Ok(())
        })
        .build(context)
        .unwrap();
    let profile = app.path().app_local_data_dir().unwrap();
    assert_eq!(
        profile,
        app.path().local_data_dir().unwrap().join(profile_id)
    );
    if shared.is_none() {
        std::fs::create_dir(&profile).unwrap();
    } else {
        assert!(profile.join("restart-test").is_file());
    }
    prepare(&profile);
    app.run_return(|app, event| {
        if matches!(event, tauri::RunEvent::Exit) {
            super::shutdown(app);
        }
    });
    let _ = finished.send(());
    let (result, close_start) = rx.recv().unwrap();
    let elapsed = close_start.elapsed();
    if shared.is_none() {
        remove_test_profile(&profile);
    }
    result.expect("Timed out waiting for WebView2").unwrap();
    println!("Caption close to event loop exit: {elapsed:?}");
    close_event
        .try_recv()
        .expect("Caption close did not request window close");
}

fn remove_test_profile(profile: &std::path::Path) {
    for _ in 0..20 {
        if std::fs::remove_dir_all(profile).is_ok() || !profile.exists() {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    if profile.exists() {
        eprintln!("Test profile still in use: {}", profile.display());
    }
}
