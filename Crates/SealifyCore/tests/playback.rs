use std::{fs, time::Duration};

use sealify_core::{Action, Equalizer, Player, Prepared};

fn silent_wav() -> Vec<u8> {
    let mut bytes = b"RIFF".to_vec();
    bytes.extend(96_036_u32.to_le_bytes());
    bytes.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    bytes.extend(48_000_u32.to_le_bytes());
    bytes.extend(96_000_u32.to_le_bytes());
    bytes.extend(b"\x02\0\x10\0data");
    bytes.extend(96_000_u32.to_le_bytes());
    bytes.resize(96_044, 0);
    bytes
}

#[test]
#[ignore = "requires a Windows audio output device"]
fn twenty_skips_on_silent_wav() {
    let path = std::env::temp_dir().join(format!("Sealify-{}.wav", std::process::id()));
    let mut file = fs::File::create_new(&path).unwrap();
    std::io::Write::write_all(&mut file, &silent_wav()).unwrap();
    drop(file);

    let mut player = Player::default();
    player.add(vec![path.clone(); 21]);
    let first = player.control(Action::Play(0)).unwrap();
    assert_eq!(first.duration_ms, Some(1000));
    assert!(first.playing);
    player.set_equalizer(Equalizer {
        enabled: true,
        bands: [5.1, 4.0, 2.0, 0.0, -1.0, 0.0, 1.0, 2.0, 4.0, 5.0],
        preamp: -3,
    });
    assert_eq!(player.preload_job([Some(1), Some(2)]).run(), [1, 2]);
    let previous = player.waveform_job(0).unwrap();
    assert!(player.waveform_job(1).is_none());
    assert!(player.saved_waveform_job(path.clone()).is_none());
    for i in 1..=20 {
        let state = player.control(Action::Next).unwrap();
        assert_eq!(state.index, Some(i));
        assert!(state.playing);
        let next = (i < 20).then_some(i + 1);
        let second = (i < 19).then_some(i + 2);
        let prepared = player.preload_job([next, second]).run();
        assert_eq!(prepared, next.into_iter().chain(second).collect::<Vec<_>>());
    }
    assert!(previous.analyze().is_none());
    let wave = player.waveform_job(20).unwrap().analyze().unwrap();
    assert!(!wave.is_empty() && wave.iter().all(|&v| v == 0));
    assert!(!player.control(Action::Toggle).unwrap().playing);
    let paused = player.control(Action::Seek(300)).unwrap();
    assert!(!paused.playing);
    assert_eq!(paused.position_ms, 300);
    assert!(player.control(Action::Toggle).unwrap().playing);
    player.control(Action::Seek(400)).unwrap();
    let start = std::time::Instant::now();
    loop {
        let state = player.control(Action::Status).unwrap();
        if state.position_ms > 400 {
            break;
        }
        assert!(
            start.elapsed() < Duration::from_secs(2),
            "output clock stalled"
        );
        std::thread::yield_now();
    }
    assert_eq!(
        player.preload_with_replay([Some(19), None], &[20]).run(),
        [19, 20]
    );
    for index in [19, 20] {
        let start = std::time::Instant::now();
        let state = player.control(Action::Play(index)).unwrap();
        assert!(state.playing && state.position_ms < 100);
        loop {
            let state = player.control(Action::Status).unwrap();
            assert_eq!(state.index, Some(index));
            if state.position_ms > 0 {
                eprintln!(
                    "WAV {index}: play to first advancing clock {:?}",
                    start.elapsed()
                );
                break;
            }
            assert!(start.elapsed() < Duration::from_secs(2), "replay stalled");
            std::thread::yield_now();
        }
    }
    let offset = Duration::from_millis(300);
    let saved = Prepared::open(&path, offset).unwrap();
    player.play_network(saved, offset, true).unwrap();
    let scan = || player.saved_waveform_job(path.clone()).unwrap();
    assert_eq!(scan().analyze().unwrap(), wave);
    let stale = scan();
    player.control(Action::Stop).unwrap();
    assert!(stale.analyze().is_none());
    drop(player);
    fs::remove_file(path).unwrap();
}
