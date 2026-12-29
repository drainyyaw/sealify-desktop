use super::*;
use tokio::net::windows::named_pipe::{NamedPipeServer, ServerOptions};

fn track() -> Track {
    Track {
        title: "Блики на воде".into(),
        artist: "Океан".into(),
        album_title: Some("Глубина".into()),
        artwork: Some("https://i1.sndcdn.com/artworks-demo-large.jpg".into()),
        permalink: Some("https://soundcloud.com/ocean/song".into()),
        paused: false,
        position_ms: 23_200,
        duration_ms: 137_299,
    }
}

#[test]
fn listening_activity_uses_playback_time_and_public_cover() {
    let activity = track().activity(1_700_000_000, false);
    assert_eq!(activity["type"], 2);
    assert_eq!(activity["status_display_type"], 2);
    assert_eq!(activity["details"], "Блики на воде");
    assert_eq!(activity["name"], "Океан");
    assert_eq!(activity["state"], "Глубина");
    assert_eq!(
        activity["buttons"],
        json!([{"label":"ВКИНУТЬСЯ", "url":"https://soundcloud.com/ocean/song"}])
    );
    assert_eq!(activity["details_url"], activity["buttons"][0]["url"]);
    assert_eq!(activity["assets"]["large_url"], activity["details_url"]);
    assert_eq!(
        activity["timestamps"],
        json!({"start":1699999977,"end":1700000115})
    );
    assert_eq!(
        activity["assets"]["large_image"],
        "https://i1.sndcdn.com/artworks-demo-large.jpg"
    );
    if APP_ID == SEALIFY_ID {
        assert_eq!(activity["assets"]["small_image"], Logo::Classic.asset());
        assert_eq!(activity["assets"]["small_text"], "Sealify");
        let mut local = track();
        local.artwork = None;
        assert_eq!(
            local.activity(1000, true)["assets"]["large_image"],
            Logo::Classic.asset()
        );
    }
    for url in [
        "file:///C:/test.png",
        "https://example.org/f.png",
        "https://i1.sndcdn.com/a.jpg?data=private",
    ] {
        let mut item = track();
        item.artwork = Some(url.into());
        item.duration_ms = 0;
        let value = item.activity(1_700_000_000, true);
        assert!(!value.to_string().contains(url));
        assert_eq!(
            value["assets"]["large_image"].as_str(),
            (APP_ID == SEALIFY_ID).then_some(Logo::Classic.asset())
        );
        assert!(value["timestamps"].get("end").is_none());
    }
    assert!(label(&"🎧я".repeat(90)).len() <= 128);
    assert_eq!(label(" A\nB "), "A B");
}

#[test]
fn pause_freezes_position_without_changing_the_card_or_advancing_time() {
    let playing = track().activity(1000, true);
    let paused = || Track {
        paused: true,
        ..track()
    };
    let card = paused().activity(1001, true);
    assert_eq!(card, paused().activity(1900, true));
    for field in ["name", "details", "buttons", "details_url", "assets"] {
        assert_eq!(playing[field], card[field]);
    }
    assert_eq!(card["state"], "⏸ На паузе · 0:23 / 2:17 · Глубина");
    assert_eq!(card["status_display_type"], 1);
    assert!(card.get("timestamps").is_none());
    let long = Track {
        album_title: None,
        position_ms: 3_661_900,
        duration_ms: 0,
        ..paused()
    };
    assert_eq!(long.activity(5000, true)["state"], "⏸ На паузе · 1:01:01");
    let resumed = track().activity(1901, true);
    assert_eq!(resumed["timestamps"]["start"], 1878);
    assert_eq!(resumed["state"], "Глубина");
}

#[test]
fn album_is_optional_and_does_not_replace_the_artist_or_title() {
    for album in [
        None,
        Some("  "),
        Some("file:///private"),
        Some(r"D:\Music\Demo"),
    ] {
        let card = Track {
            album_title: album.map(str::to_owned),
            ..track()
        }
        .activity(1000, true);
        assert!(card.get("state").is_none());
        assert_eq!(card["name"], "Океан");
        assert_eq!(card["details"], "Блики на воде");
    }
    let mut song = track();
    song.album_title = Some("  Длинный\nальбом 🎧 ".repeat(20));
    let card = song.activity(1000, true);
    let state = card["state"].as_str().unwrap();
    assert!(state.starts_with("Длинный альбом 🎧") && state.len() <= 128);
}

#[test]
fn only_public_track_pages_can_be_shared() {
    assert_eq!(
        public_track("https://soundcloud.com/demo/music/?si=abc#t=3"),
        Some("https://soundcloud.com/demo/music")
    );
    for page in [
        "https://hearthis.at/artist/title",
        "https://archive.org/details/item/title.mp3",
    ] {
        assert_eq!(public_track(page), Some(page));
    }
    for url in [
        None,
        Some("file:///C:/song.mp3"),
        Some("https://soundcloud.com.example.org/a/b"),
        Some("https://soundcloud.com/demo/private/s-secret"),
        Some("https://soundcloud.com/you/library"),
        Some("https://soundcloud.com/artist/sets"),
        Some("https://soundcloud.com/artist/a%2Fb"),
        Some("https://api.soundcloud.com/tracks/123"),
        Some("https://archive.org/download/id/title.mp3"),
        Some("https://stream78.hearthis.at/id/title.mp3"),
        Some("https://soundcloud.com/demo/../you/library"),
        Some("https://soundcloud.com/user/track/extra"),
    ] {
        let song = Track {
            permalink: url.map(str::to_owned),
            ..track()
        };
        let card = song.activity(1000, true);
        assert!(card.get("buttons").is_none());
        assert!(card.get("details_url").is_none());
        assert!(card["assets"].get("large_url").is_none());
    }
    assert!(public_track(&format!("https://soundcloud.com/user/{}", "a".repeat(505))).is_none());
}

#[test]
fn disabled_presence_never_publishes() {
    let (current, rx) = watch::channel(None);
    let (_, status) = watch::channel(Status::Idle);
    let mut worker = Worker {
        account: Some(Account::test_user()),
        enabled: false,
        voice_icon: true,
        current,
        status,
    };
    worker.update(Some(track().activity(12345, true)));
    worker.set_voice_icon(false);
    assert!(rx.borrow().is_none());
    assert_eq!(worker.settings().status, Status::Disabled);
}

#[test]
fn link_enables_sharing_and_unlink_clears_the_account_and_activity() {
    let root =
        std::env::temp_dir().join(format!("sealify-discord-{:x}", getrandom::u64().unwrap()));
    let mut worker = Worker::load(&root);
    assert!(!worker.settings().enabled);
    assert!(worker.set_enabled(&root, true).is_err());
    worker.update(Some(track().activity(1000, true)));
    assert!(worker.current.borrow().is_none());
    save_opt_out(&root.join("discord-disabled"), false).unwrap();
    worker
        .set_account(&root, Some(Account::test_user()))
        .unwrap();
    assert!(worker.settings().enabled);
    assert_eq!(worker.settings().username.as_deref(), Some("listener"));
    assert!(Worker::load(&root).settings().enabled);
    assert!(
        !serde_json::to_string(&worker.settings())
            .unwrap()
            .contains(&Account::test_user().id)
    );
    worker.set_enabled(&root, false).unwrap();
    let mut worker = Worker::load(&root);
    assert!(!worker.settings().enabled);
    assert_eq!(worker.settings().username.as_deref(), Some("listener"));
    worker.set_enabled(&root, true).unwrap();
    worker.update(Some(track().activity(1000, true)));
    let published = worker.current.subscribe();
    assert!(published.borrow().is_some());
    worker.set_account(&root, None).unwrap();
    assert!(published.borrow().is_none());
    assert!(published.has_changed().is_err());
    assert!(!worker.settings().enabled);
    assert!(Worker::load(&root).settings().username.is_none());
    assert!(std::fs::read_dir(&root).unwrap().next().is_none());
    storage::write(
        &root.join("discord-account.json"),
        br#"{"id":"invalid","username":"listener"}"#,
    )
    .unwrap();
    assert!(!Worker::load(&root).settings().enabled);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn ready_binds_only_a_valid_local_user_and_rechecks_the_id() {
    tauri::async_runtime::block_on(async {
        let user = Account::test_user();
        let ready = json!({"cmd":"DISPATCH","evt":"READY","data":{"user":{
            "id":user.id,"username":"renamed","avatar":"unused","email":"private"
        }}});
        let (mut client, mut peer) = tokio::io::duplex(1024);
        for expected in [None, Some(user.id.as_str()), Some("123456789012345679")] {
            write(&mut peer, 1, &serde_json::to_vec(&ready).unwrap())
                .await
                .unwrap();
            let result = handshake(&mut client, APP_ID, expected).await;
            assert_eq!(read(&mut peer).await.unwrap().0, 0);
            if expected.is_some_and(|id| id != user.id) {
                assert_eq!(result.unwrap_err().kind(), io::ErrorKind::PermissionDenied);
            } else {
                assert_eq!(
                    serde_json::to_value(result.unwrap()).unwrap(),
                    json!({"id":user.id,"username":"renamed"})
                );
            }
        }
        for invalid in [
            Value::Null,
            json!({"id":"0","username":"listener"}),
            json!({"id":user.id,"username":" "}),
        ] {
            let ready = json!({"cmd":"DISPATCH","evt":"READY","data":{"user":invalid}});
            write(&mut peer, 1, &serde_json::to_vec(&ready).unwrap())
                .await
                .unwrap();
            assert_eq!(
                handshake(&mut client, APP_ID, None)
                    .await
                    .unwrap_err()
                    .kind(),
                io::ErrorKind::InvalidData
            );
        }
        write(
            &mut peer,
            1,
            br#"{"cmd":"DISPATCH","evt":"CURRENT_USER_UPDATE"}"#,
        )
        .await
        .unwrap();
        assert!(
            matches!(receive_connected(&mut client).await, Err(e) if e.kind()==io::ErrorKind::ConnectionAborted)
        );
    });
}

#[test]
fn voice_icon_changes_only_the_rpc_type_for_live_and_paused_tracks() {
    let discord = Discord::default();
    let mut capture = discord.capture();
    let mut slot = discord.0.lock().unwrap();
    let worker = slot.worker.as_mut().unwrap();
    assert!(worker.settings().voice_icon);
    for paused in [false, true] {
        let card = || Track { paused, ..track() };
        let with_icon = card().activity(12345, true);
        assert_eq!(with_icon["type"], 0);
        worker.update(Some(with_icon.clone()));
        worker.set_voice_icon(false);
        assert_eq!(
            *capture.borrow_and_update(),
            Some(card().activity(12345, false))
        );
        assert_eq!(capture.borrow().as_ref().unwrap()["type"], 2);
        worker.set_voice_icon(true);
        assert_eq!(*capture.borrow_and_update(), Some(with_icon));
        worker.set_voice_icon(true);
        assert!(!capture.has_changed().unwrap());
    }
}

#[test]
fn every_badge_updates_immediately_without_resetting_the_clock_or_cover() {
    if APP_ID != SEALIFY_ID {
        return;
    }
    for paused in [false, true] {
        for has_cover in [true, false] {
            let discord = Discord::default();
            let mut capture = discord.capture();
            let mut song = Track { paused, ..track() };
            if !has_cover {
                song.artwork = None;
            }
            let original = song.activity(12345, false);
            let field = if has_cover {
                "small_image"
            } else {
                "large_image"
            };
            let mut expected = original.clone();
            let state = discord.0.lock().unwrap();
            state
                .worker
                .as_ref()
                .unwrap()
                .update(Some(original.clone()));
            drop(state);
            assert_eq!(capture.borrow_and_update().as_ref(), Some(&original));
            for logo in [
                Logo::Pirate,
                Logo::Rasta,
                Logo::Sleepy,
                Logo::Sakura,
                Logo::Crown,
                Logo::Devil,
                Logo::Classic,
            ] {
                discord.set_logo(logo).unwrap();
                assert!(capture.has_changed().unwrap());
                expected["assets"][field] = json!(logo.asset());
                assert_eq!(capture.borrow_and_update().as_ref(), Some(&expected));
                discord.set_logo(logo).unwrap();
                assert!(!capture.has_changed().unwrap());
            }
        }
    }
}

#[test]
fn voice_app_follows_the_badge_only_when_playing() {
    let mut ids = std::collections::HashSet::new();
    let catalog: Value = serde_json::from_str(include_str!("../../../src/Logos.json")).unwrap();
    let mut local = track().activity(1000, true);
    apply_logo(&mut local, Logo::Jester);
    assert_eq!(application_for(&local), APP_ID);
    if APP_ID == SEALIFY_ID {
        assert_eq!(local["assets"]["small_image"], Logo::Classic.asset());
    }
    for name in catalog.as_object().unwrap().keys() {
        let logo: Logo = serde_json::from_value(name.clone().into()).unwrap();
        assert_eq!(
            VOICE_APPS.iter().any(|(item, _)| *item == logo),
            logo != Logo::Jester
        );
    }
    for &(logo, app_id) in VOICE_APPS {
        assert!(valid_id(app_id) && ids.insert(app_id));
        for paused in [true, false] {
            for artwork in [None, track().artwork] {
                let mut card = Track {
                    paused,
                    artwork,
                    ..track()
                }
                .activity(1000, true);
                apply_logo(&mut card, logo);
                assert_eq!(
                    application_for(&card),
                    if APP_ID == SEALIFY_ID { app_id } else { APP_ID }
                );
                card["type"] = json!(activity_type(false));
                assert_eq!(application_for(&card), APP_ID);
            }
        }
    }
    assert_eq!(
        application_for(&json!({"type":0,"assets":{"small_image":"123456789012345678"}})),
        APP_ID
    );
}

#[test]
fn only_a_public_number_is_accepted_as_application_id() {
    assert!(valid_id(SEALIFY_ID));
    assert!(valid_id("1234567890123456789"));
    for id in [
        "",
        "example",
        "0",
        " 123456789012345678",
        "+123456789012345678",
        "99999999999999999999",
    ] {
        assert!(!valid_id(id));
    }
}

#[test]
fn updates_are_coalesced_and_shutdown_clears_the_latest_song() {
    let discord = Discord::default();
    let mut capture = discord.capture();
    {
        let slot = discord.0.lock().unwrap();
        let worker = slot.worker.as_ref().unwrap();
        worker.update(Some(track().activity(12345, true)));
        worker.update(Some(track().activity(12346, true)));
        assert_eq!(
            *capture.borrow_and_update(),
            Some(track().activity(12346, true))
        );
        worker.update(Some(track().activity(12346, true)));
        assert!(!capture.has_changed().unwrap());
    }
    discord.shutdown();
    assert!(capture.borrow().is_none());
    assert!(capture.has_changed().is_err());
}

#[test]
fn local_rpc_handshake_updates_ping_and_clear() {
    tauri::async_runtime::block_on(async {
        let endpoint = format!(r"\\.\pipe\sealify-test-{}", getrandom::u64().unwrap());
        let mut server = ServerOptions::new()
            .first_pipe_instance(true)
            .create(&endpoint)
            .unwrap();
        let mut client = ClientOptions::new().open(endpoint).unwrap();
        server.connect().await.unwrap();
        let (current, mut changes) = watch::channel(Some(track().activity(1000, true)));
        let (status, mut state) = watch::channel(Status::Waiting);
        let peer = async move {
            let (op, hello) = read(&mut server).await.unwrap();
            assert_eq!(op, 0);
            assert_eq!(
                serde_json::from_slice::<Value>(&hello).unwrap(),
                json!({"v":1,"client_id":"demo"})
            );
            let ready =
                json!({"cmd":"DISPATCH","evt":"READY","data":{"user":Account::test_user()}});
            write(&mut server, 1, &serde_json::to_vec(&ready).unwrap())
                .await
                .unwrap();
            for (step, expected) in [
                Some("Блики на воде"),
                Some("Second song"),
                Some("Second song"),
                None,
            ]
            .into_iter()
            .enumerate()
            {
                let (op, payload) = read(&mut server).await.unwrap();
                assert_eq!(op, 1);
                let request: Value = serde_json::from_slice(&payload).unwrap();
                assert_eq!(request["cmd"], "SET_ACTIVITY");
                assert_eq!(request["args"]["pid"], std::process::id());
                assert_eq!(request["args"]["activity"]["details"].as_str(), expected);
                if expected.is_some() {
                    assert_eq!(request["args"]["activity"]["state"], "Глубина");
                    assert_eq!(
                        request["args"]["activity"]["buttons"],
                        json!([{"label":"ВКИНУТЬСЯ", "url":"https://soundcloud.com/ocean/song"}])
                    );
                }
                if step == 1 {
                    assert!(request["args"]["activity"]["assets"].is_object());
                    let error = json!({"cmd":"SET_ACTIVITY", "evt":"ERROR", "nonce":request["nonce"], "data":{"code":4000}});
                    write(&mut server, 1, &serde_json::to_vec(&error).unwrap())
                        .await
                        .unwrap();
                    continue;
                }
                if step == 2 {
                    let basic = &request["args"]["activity"];
                    assert!(basic.get("assets").is_none());
                    assert!(basic.get("status_display_type").is_none());
                    assert!(basic.get("details_url").is_none());
                    assert_eq!(basic["name"], "Океан");
                    assert_eq!(
                        basic["buttons"][0]["url"],
                        "https://soundcloud.com/ocean/song"
                    );
                    assert_eq!(basic["type"], 0);
                    assert_eq!(basic["timestamps"]["start"], 987);
                }
                if expected.is_none() {
                    assert_eq!(request["args"]["activity"], Value::Null);
                }
                let reply = json!({"cmd":"SET_ACTIVITY","nonce":request["nonce"]});
                write(&mut server, 1, &serde_json::to_vec(&reply).unwrap())
                    .await
                    .unwrap();
                if let Some(title) = expected {
                    state.changed().await.unwrap();
                    assert_eq!(*state.borrow_and_update(), Status::Connected);
                    write(&mut server, 3, b"ping").await.unwrap();
                    assert_eq!(read(&mut server).await.unwrap(), (4, b"ping".to_vec()));
                    current.send_replace((title != "Second song").then(|| {
                        let mut t = track();
                        t.title = "Second song".into();
                        t.activity(1010, true)
                    }));
                }
            }
        };
        let rpc = async {
            handshake(&mut client, "demo", Some(&Account::test_user().id))
                .await
                .unwrap();
            session(&mut client, APP_ID, &mut changes, &status)
                .await
                .unwrap();
        };
        timeout(
            Duration::from_secs(6),
            futures_util::future::join(peer, rpc),
        )
        .await
        .unwrap();
    });
}

async fn accept_app(server: &mut NamedPipeServer, expected: &str) -> io::Result<()> {
    timeout(RPC_TIMEOUT, server.connect()).await??;
    let (op, hello) = timeout(RPC_TIMEOUT, read(server)).await??;
    assert_eq!(op, 0);
    assert_eq!(
        serde_json::from_slice::<Value>(&hello)?["client_id"],
        expected
    );
    let ready = json!({"cmd":"DISPATCH", "evt":"READY", "data":{"user":Account::test_user()}});
    write(server, 1, &serde_json::to_vec(&ready)?).await
}

pub(crate) async fn linked_rpc() -> io::Result<NamedPipeServer> {
    let mut server = ServerOptions::new()
        .first_pipe_instance(true)
        .create(endpoint(0))?;
    accept_app(&mut server, APP_ID).await?;
    assert!(server.read_u8().await.is_err());
    server.disconnect()?;
    accept_app(&mut server, APP_ID).await?;
    Ok(server)
}

pub(crate) async fn switch_app(server: &mut NamedPipeServer, expected: &str) -> io::Result<()> {
    let mut next = ServerOptions::new().create(endpoint(0))?;
    assert!(next_activity(server).await?.is_null());
    accept_app(&mut next, expected).await?;
    *server = next;
    Ok(())
}

pub(crate) async fn next_activity(server: &mut NamedPipeServer) -> io::Result<Value> {
    let (op, packet) = timeout(RPC_TIMEOUT, read(server)).await??;
    let request: Value = serde_json::from_slice(&packet)?;
    assert_eq!(op, 1);
    assert_eq!(request["cmd"], "SET_ACTIVITY");
    let reply = json!({"cmd":"SET_ACTIVITY", "nonce":request["nonce"]});
    write(server, 1, &serde_json::to_vec(&reply)?).await?;
    Ok(request["args"]["activity"].clone())
}

#[test]
fn rejects_oversized_frames_and_discord_errors() {
    tauri::async_runtime::block_on(async {
        let (mut client, mut peer) = tokio::io::duplex(256);
        write(
            &mut peer,
            2,
            br#"{"code":4000,"message":"Invalid Client ID"}"#,
        )
        .await
        .unwrap();
        assert!(
            matches!(receive(&mut client).await, Err(e) if e.kind()==io::ErrorKind::InvalidInput)
        );
        write(&mut peer, 1, br#"{"evt":"ERROR"}"#).await.unwrap();
        assert!(
            matches!(receive(&mut client).await, Err(e) if e.kind()==io::ErrorKind::InvalidInput)
        );
        peer.write_u32_le(1).await.unwrap();
        peer.write_u32_le(u32::MAX).await.unwrap();
        assert_eq!(
            read(&mut client).await.unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
    });
}
