#![cfg(windows)]
use windows::Win32::Networking::WinHttp::*;
use windows::core::PCWSTR;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

#[test]
#[ignore = "probe: WinHTTP GET with YT_TEST_URL and YT_RANGE_END"]
fn winhttp_range_probe() {
    let url = std::env::var("YT_TEST_URL").unwrap();
    let end: u64 = std::env::var("YT_RANGE_END")
        .unwrap_or_else(|_| "65535".into())
        .parse()
        .unwrap();
    let rest = url.strip_prefix("https://").unwrap().to_owned();
    let host_end = rest.find('/').unwrap();
    let host = wide(&rest[..host_end]);
    let path = wide(&rest[host_end..]);
    unsafe {
        let agent = wide("Sealify");
        let session = WinHttpOpen(
            PCWSTR(agent.as_ptr()),
            WINHTTP_ACCESS_TYPE_NO_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        );
        let conn = WinHttpConnect(session, PCWSTR(host.as_ptr()), 443, 0);
        let verb = wide("GET");
        let req = WinHttpOpenRequest(
            conn,
            PCWSTR(verb.as_ptr()),
            PCWSTR(path.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        );
        let range = wide(&format!("Range: bytes=0-{end}"));
        let added =
            WinHttpAddRequestHeaders(req, &range[..range.len() - 1], WINHTTP_ADDREQ_FLAG_ADD);
        WinHttpSendRequest(req, None, None, 0, 0, 0).unwrap();
        WinHttpReceiveResponse(req, std::ptr::null_mut()).unwrap();
        let mut status = 0u32;
        let mut size = 4u32;
        let _ = WinHttpQueryHeaders(
            req,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some(&mut status as *mut u32 as *mut _),
            &mut size,
            std::ptr::null_mut(),
        );
        println!(
            "range 0-{end}: header added={}, status {status}",
            added.is_ok()
        );
        let _ = WinHttpCloseHandle(req);
        let _ = WinHttpCloseHandle(conn);
        let _ = WinHttpCloseHandle(session);
    }
}

#[test]
#[ignore = "probe: ANDROID-then-IOS sequence over WinHTTP"]
fn winhttp_context_sequence() {
    unsafe {
        let agent = wide("Sealify");
        let session = WinHttpOpen(
            PCWSTR(agent.as_ptr()),
            WINHTTP_ACCESS_TYPE_NO_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        );
        for (name, extra) in [
            ("ANDROID", r#""androidSdkVersion":30"#),
            ("IOS", r#""deviceModel":"iPhone16,2""#),
        ] {
            let body = format!(
                r#"{{"context":{{"client":{{"clientName":"{name}","clientVersion":"20.10.38",{extra}}}}},"videoId":"BnPSlU0EimI"}}"#
            );
            let path = wide("/youtubei/v1/player?prettyPrint=false");
            let verb = wide("POST");
            let host = wide("www.youtube.com");
            let conn = WinHttpConnect(session, PCWSTR(host.as_ptr()), 443, 0);
            let req = WinHttpOpenRequest(
                conn,
                PCWSTR(verb.as_ptr()),
                PCWSTR(path.as_ptr()),
                PCWSTR::null(),
                PCWSTR::null(),
                std::ptr::null(),
                WINHTTP_FLAG_SECURE,
            );
            let ct = wide("Content-Type: application/json");
            let _ = WinHttpAddRequestHeaders(req, &ct[..ct.len() - 1], WINHTTP_ADDREQ_FLAG_ADD);
            WinHttpSendRequest(
                req,
                None,
                Some(body.as_ptr() as *const _),
                body.len() as u32,
                body.len() as u32,
                0,
            )
            .unwrap();
            WinHttpReceiveResponse(req, std::ptr::null_mut()).unwrap();
            let mut bytes = Vec::new();
            let mut chunk = [0u8; 65536];
            loop {
                let mut read = 0u32;
                if WinHttpReadData(req, chunk.as_mut_ptr() as *mut _, 65536, &mut read).is_err()
                    || read == 0
                {
                    break;
                }
                bytes.extend_from_slice(&chunk[..read as usize]);
            }
            let _ = WinHttpCloseHandle(req);
            let _ = WinHttpCloseHandle(conn);
            let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
            println!(
                "{name}: playability={}",
                json["playabilityStatus"]["status"].as_str().unwrap_or("?")
            );
            let Some(url) = json["streamingData"]["adaptiveFormats"]
                .as_array()
                .into_iter()
                .flatten()
                .find(|f| {
                    f["mimeType"]
                        .as_str()
                        .unwrap_or_default()
                        .starts_with("audio/mp4")
                        && f["url"].is_string()
                })
                .and_then(|f| f["url"].as_str())
                .map(str::to_owned)
            else {
                println!("{name}: no direct mp4a");
                continue;
            };
            let rest = url.strip_prefix("https://").unwrap().to_owned();
            let host_end = rest.find('/').unwrap();
            let mhost = wide(&rest[..host_end]);
            let mpath = wide(&rest[host_end..]);
            let conn = WinHttpConnect(session, PCWSTR(mhost.as_ptr()), 443, 0);
            let req = WinHttpOpenRequest(
                conn,
                PCWSTR(wide("GET").as_ptr()),
                PCWSTR(mpath.as_ptr()),
                PCWSTR::null(),
                PCWSTR::null(),
                std::ptr::null(),
                WINHTTP_FLAG_SECURE,
            );
            let range = wide("Range: bytes=0-262143");
            let _ =
                WinHttpAddRequestHeaders(req, &range[..range.len() - 1], WINHTTP_ADDREQ_FLAG_ADD);
            WinHttpSendRequest(req, None, None, 0, 0, 0).unwrap();
            WinHttpReceiveResponse(req, std::ptr::null_mut()).unwrap();
            let mut status = 0u32;
            let mut size = 4u32;
            let _ = WinHttpQueryHeaders(
                req,
                WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                PCWSTR::null(),
                Some(&mut status as *mut u32 as *mut _),
                &mut size,
                std::ptr::null_mut(),
            );
            println!("{name}: download status {status}");
            let _ = WinHttpCloseHandle(req);
            let _ = WinHttpCloseHandle(conn);
        }
        let _ = WinHttpCloseHandle(session);
    }
}
