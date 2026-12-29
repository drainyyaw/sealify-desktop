use super::{check_native_outline, run_window, until};
use std::{ptr::null_mut, time::Duration};
use windows_sys::{
    Win32::{
        Foundation::{HWND, RECT},
        Graphics::{Dwm::DwmFlush, Gdi::*},
        UI::WindowsAndMessaging::*,
    },
    core::w,
};

const DARK: u32 = 0x1f150d;
const LIGHT: u32 = 0xffffff;

#[derive(Clone, Copy, PartialEq)]
enum Case {
    MilkOnDark,
    DarkOnWhite,
}

fn swatch(hwnd: HWND, r: i32) -> Result<usize, String> {
    let mut rect = RECT::default();
    // SAFETY: these windows belong to the test UI thread. The background is
    // destroyed when the test thread exits. It never accepts keyboard focus.
    unsafe {
        if GetWindowRect(hwnd, &mut rect) == 0 {
            return Err("No window bounds".into());
        }
        let w = rect.right - rect.left;
        let h = rect.bottom - rect.top;
        let bg = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            w!("STATIC"),
            null_mut(),
            WS_POPUP,
            rect.left - 8,
            rect.top - 8,
            w + 16,
            h + 16,
            null_mut(),
            null_mut(),
            null_mut(),
            null_mut(),
        );
        if bg.is_null() {
            return Err("No test background".into());
        }
        SetWindowLongPtrW(hwnd, GWLP_HWNDPARENT, bg as isize);
        let flags = SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW;
        SetWindowPos(bg, HWND_TOPMOST, 0, 0, 0, 0, flags);
        UpdateWindow(bg);
        let dc = GetDC(bg);
        let brush = GetStockObject(DC_BRUSH);
        SetDCBrushColor(dc, DARK);
        FillRect(
            dc,
            &RECT {
                left: 0,
                top: 0,
                right: w + 16,
                bottom: h + 16,
            },
            brush,
        );
        SetDCBrushColor(dc, 0xd0d0d0);
        for x in [r + 10, w - r + 2] {
            FillRect(
                dc,
                &RECT {
                    left: x,
                    top: 0,
                    right: x + 4,
                    bottom: h + 16,
                },
                brush,
            );
        }
        ReleaseDC(bg, dc);
        SetWindowPos(hwnd, HWND_TOPMOST, 0, 0, 0, 0, flags);
        Ok(bg as usize)
    }
}

fn corners(hwnd: HWND, r: i32, transparency: u8, blur: u8, case: Case) -> Result<f32, String> {
    let (background, fringe) = if case == Case::DarkOnWhite {
        (LIGHT, 90..248)
    } else {
        (DARK, 20..98)
    };
    let mut rect = RECT::default();
    let mut result;
    // SAFETY: copy only the test swatches to a temporary compatible bitmap.
    // Restore all selected objects and release the screen DC before returning.
    unsafe {
        DwmFlush();
        GetWindowRect(hwnd, &mut rect);
        let screen = GetDC(null_mut());
        let dc = CreateCompatibleDC(screen);
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: r * 6,
                biHeight: -r,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = null_mut();
        let tile = CreateDIBSection(screen, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        if tile.is_null() {
            DeleteDC(dc);
            ReleaseDC(null_mut(), screen);
            return Err("Cannot allocate test tile".into());
        }
        let old = SelectObject(dc, tile);
        let color = |x: i32, y: i32| {
            let c = *bits.cast::<u32>().add((x + y * r * 6) as usize);
            (c >> 16) & 255 | c & 0xff00 | (c & 255) << 16
        };
        if BitBlt(
            dc,
            0,
            0,
            r * 6,
            r,
            screen,
            rect.right - 6 * r,
            rect.top,
            SRCCOPY | CAPTUREBLT,
        ) != 0
        {
            GdiFlush();
            let sample = |x| {
                let rows = 3..r / 2;
                let count = rows.len() as f32;
                [0, 8, 16].map(|shift| {
                    rows.clone()
                        .map(|y| (color(x, y) >> shift) & 255u32)
                        .sum::<u32>() as f32
                        / count
                })
            };
            let base = sample(r);
            let stripe = sample(5 * r - 4);
            let contrast = (stripe.iter().sum::<f32>() - base.iter().sum::<f32>()).abs() / 3.0;
            println!("Header RGB: {base:?}, stripe contrast: {contrast:.2}");
            result = Ok(contrast);
            let [red, green, blue] = base;
            if case == Case::DarkOnWhite && red.max(green).max(blue) > 55.0 {
                result = Err("Dark window washed out over white desktop".into());
            } else if case == Case::MilkOnDark
                && (red < 226.0 || green < 216.0 || blue < 205.0 || red - blue < 11.0)
            {
                result = Err("Expected a warm light window over the dark swatch".into());
            } else if transparency == 60
                && ((blur == 0 && contrast < 8.0) || (blur == 36 && contrast > 6.0))
            {
                result = Err("Unexpected contrast for light glass".into());
            }
            let mut spread = 0;
            for y in r / 3..r * 3 / 4 {
                for x in r * 2..r * 5 - r / 2 {
                    spread = spread.max((color(x, y) & 255).abs_diff(color(x - 1, y) & 255));
                }
            }
            println!("Maximum adjacent header change: {spread}");
            if spread > 12 {
                result = Err("Unexpected marks behind title bar".into());
            }
        } else {
            result = Err("Cannot read test header".into());
        }
        for (right, bottom) in [(false, false), (true, false), (false, true), (true, true)] {
            let x = if right { rect.right - r } else { rect.left };
            let y = if bottom { rect.bottom - r } else { rect.top };
            if BitBlt(dc, 0, 0, r, r, screen, x, y, SRCCOPY | CAPTUREBLT) == 0 {
                result = Err("Cannot copy test swatch".into());
                break;
            }
            GdiFlush();
            let mut outside = 0;
            let mut blended = 0;
            for j in 0..r {
                for i in 0..r {
                    let c = color(
                        if right { r - 1 - i } else { i },
                        if bottom { r - 1 - j } else { j },
                    );
                    let d = (r as f32 - i as f32 - 0.5).hypot(r as f32 - j as f32 - 0.5) - r as f32;
                    if d > 1.5 && c != background {
                        outside += 1;
                    }
                    if d.abs() < 0.8 && fringe.contains(&(c & 255)) {
                        blended += 1;
                    }
                }
            }
            println!(
                "right={right} bottom={bottom}: outside changed {outside}, antialiased {blended}"
            );
            if outside > 0 || blended < r / 6 {
                result = Err("Unexpected composited corner pixels".into());
            }
        }
        SelectObject(dc, old);
        DeleteObject(tile);
        DeleteDC(dc);
        ReleaseDC(null_mut(), screen);
    }
    result
}

#[test]
#[ignore = "briefly shows the test player over a dark background; requires a visible desktop"]
fn desktop_frame_pixels() {
    run_window(true, |window, _, _| async move {
        until(
            &window,
            "document.documentElement.dataset.outline && click(one('nav button:nth-child(3)'))",
        )
        .await?;
        until(&window, "click(one('#settings-custom'))").await?;
        until(&window, "one('.glassSettings input:enabled')").await?;
        let r = (28.0 * window.scale_factor().map_err(|e| e.to_string())?).round() as i32;
        let test = window.clone();
        let (send, recv) = tokio::sync::oneshot::channel();
        window
            .run_on_main_thread(move || {
                let _ = send.send(swatch(test.hwnd().unwrap().0, r));
            })
            .map_err(|e| e.to_string())?;
        let bg = recv.await.map_err(|e| e.to_string())??;
        until(
            &window,
            "!document.hidden && document.fonts.status==='loaded'",
        )
        .await?;
        window.eval("requestAnimationFrame(()=>requestAnimationFrame(()=>document.body.dataset.painted='yes'))").map_err(|e|e.to_string())?;
        until(&window, "document.body.dataset.painted==='yes'").await?;
        let mut last = None;
        for (transparency, blur) in [
            (16, 36),
            (60, 0),
            (60, 1),
            (60, 9),
            (60, 18),
            (60, 27),
            (60, 36),
            (16, 36),
        ] {
            if blur == 0 {
                until(&window, "click(one('.appearance .preview'))").await?;
                until(&window,"one('#glass-preview:popover-open') && getComputedStyle(one('.appearance')).visibility==='hidden'").await?;
            }
            window.eval(format!(r#"for(const [key,value] of Object.entries({{transparency:{transparency},blur:{blur},shine:100,radius:28}})){{
                const panel=document.querySelector('#glass-preview:popover-open') ?? document.querySelector('.appearance');
                const range=panel.querySelector(`[data-glass-setting=${{key}}]`);
                range.value=value;
                range.dispatchEvent(new Event('input',{{bubbles:true}}));
                range.dispatchEvent(new Event('change',{{bubbles:true}}));
            }} document.querySelector('main').scrollTop=9999;"#)).map_err(|e|e.to_string())?;
            until(&window,&format!("one('.saveState svg') && document.documentElement.dataset.outline==='{blur}:28' && one('[data-glass-setting=transparency]').value==='{transparency}'")).await?;
            until(&window,&format!("+document.documentElement.style.getPropertyValue('--glass-clear')==={transparency}/100")).await?;
            tokio::time::sleep(Duration::from_millis(if last.is_none() {
                700
            } else {
                350
            }))
            .await;
            check_native_outline(&window, (blur > 0).then_some(28))?;
            println!("transparency {transparency}%, blur {blur}px, highlights 100%");
            let contrast = corners(
                window.hwnd().map_err(|e| e.to_string())?.0,
                r,
                transparency,
                blur,
                Case::MilkOnDark,
            )?;
            if transparency == 60 {
                if let Some(previous) = last
                    && contrast >= previous
                {
                    return Err(format!(
                        "Blur {blur} did not reduce stripe contrast: {previous} -> {contrast}"
                    ));
                }
                last = Some(contrast);
                if blur == 36 {
                    until(
                        &window,
                        "click(one('#glass-preview:popover-open .preview'))",
                    )
                    .await?;
                    until(&window,"!one(':popover-open') && getComputedStyle(one('.appearance')).visibility==='visible'").await?;
                    // Exercise non-client repaint requests without stealing focus.
                    // SAFETY: synchronous messages to this test's live HWND only.
                    unsafe {
                        let hwnd = window.hwnd().map_err(|e| e.to_string())?.0;
                        SendMessageW(hwnd, WM_NCACTIVATE, 1, 0);
                        SendMessageW(hwnd, WM_NCPAINT, 1, 0);
                        SendMessageW(hwnd, WM_NCACTIVATE, 0, 0);
                    }
                    tokio::time::sleep(Duration::from_millis(350)).await;
                    let normal = corners(
                        window.hwnd().map_err(|e| e.to_string())?.0,
                        r,
                        transparency,
                        blur,
                        Case::MilkOnDark,
                    )?;
                    if (normal - contrast).abs() > 2.0 {
                        return Err(format!("Preview and window differ: {contrast} vs {normal}"));
                    }
                }
            }
        }
        window.eval("const input=document.querySelector('.appearance [data-glass-setting=transparency]');input.value=60;input.dispatchEvent(new Event('input',{bubbles:true}));input.dispatchEvent(new Event('change',{bubbles:true}));").map_err(|e|e.to_string())?;
        until(
            &window,
            "document.documentElement.style.getPropertyValue('--glass-clear')==='0.6'",
        )
        .await?;
        until(&window, "click(one('.appearance button[data-tone=dark]'))").await?;
        until(
            &window,
            "document.documentElement.dataset.tone==='dark' && one('.saveState svg')",
        )
        .await?;
        // SAFETY: bg is the test swatch created above. It stays alive on
        // the UI thread for this run, and its DC is released synchronously.
        unsafe {
            let bg = bg as HWND;
            let mut bounds = RECT::default();
            GetClientRect(bg, &mut bounds);
            let dc = GetDC(bg);
            SetDCBrushColor(dc, LIGHT);
            FillRect(dc, &bounds, GetStockObject(DC_BRUSH));
            ReleaseDC(bg, dc);
        }
        tokio::time::sleep(Duration::from_millis(350)).await;
        corners(
            window.hwnd().map_err(|e| e.to_string())?.0,
            r,
            60,
            36,
            Case::DarkOnWhite,
        )?;
        Ok(())
    });
}
