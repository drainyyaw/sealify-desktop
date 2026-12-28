use sealify_core::Prepared;
use std::time::Duration;

const FIXTURES: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "\\..\\SoundCloudDl\\tests\\fixtures"
);

#[test]
fn segmented_aac_decodes_across_fragments_and_seeks_within_one() {
    let init = std::fs::read(format!("{FIXTURES}\\init.mp4")).unwrap();
    let first = std::fs::read(format!("{FIXTURES}\\data000.m4s")).unwrap();
    let second = std::fs::read(format!("{FIXTURES}\\data001.m4s")).unwrap();
    let length = Duration::from_secs(20);
    for (parts, start, skip) in [
        (vec![init.clone(), first, second.clone()], 0, 0),
        (vec![init, second], 13, 3),
    ] {
        let source = std::io::Cursor::new(parts.concat());
        let prepared = Prepared::segmented(
            source,
            length,
            Duration::from_secs(start),
            Duration::from_secs(skip),
        )
        .unwrap();
        assert_eq!(prepared.duration, Some(length));
        let clip = prepared.flow_clip();
        let levels = clip.levels();
        let expected = if start == 0 { 1800 } else { 700 };
        assert!(
            levels.len().abs_diff(expected) < 5,
            "seek={start}s: {} levels",
            levels.len()
        );
        assert!(levels.iter().any(|level| *level > 0.001));
    }
}

#[test]
fn remuxed_m4a_opens_in_the_player() {
    let init = match std::fs::read(format!("{FIXTURES}\\init.mp4")) {
        Ok(b) => b,
        Err(_) => {
            eprintln!("fixtures absent; skipping");
            return;
        }
    };
    let mut fragments = Vec::new();
    let mut i = 0usize;
    while let Ok(b) = std::fs::read(format!("{FIXTURES}\\data{i:03}.m4s")) {
        fragments.push(b);
        i += 1;
    }
    assert!(!fragments.is_empty());

    let mux = soundcloud_dl::mp4::remux(&init, &fragments).unwrap();
    let path = std::env::temp_dir().join(format!("sealify-m4a-{}.m4a", std::process::id()));
    std::fs::write(&path, &mux.bytes).unwrap();

    let prepared = Prepared::open(&path, Duration::ZERO).expect("m4a must decode");
    assert!(prepared.duration.is_some_and(|d| d.as_millis() > 1000));

    std::fs::remove_file(path).ok();
}
