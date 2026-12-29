use yandex_music_dl::YandexMusic;

#[tokio::test(flavor = "multi_thread")]
#[ignore = "hits the live API"]
async fn downloads_anonymous_preview() {
    let ym = YandexMusic::anonymous();
    let track = ym.track("100878385").await.expect("track metadata");
    assert_eq!(track.title, "Why Does the Earth Turn?");

    let entries = ym.download_info(&track.id).await.expect("download-info");
    assert!(!entries.is_empty(), "no download-info entries");

    let dir = tempfile::tempdir().unwrap();
    let saved = ym
        .download(&track, dir.path())
        .await
        .expect("download preview");
    assert!(saved.preview, "expected preview flag without token");

    let bytes = std::fs::read(&saved.path).unwrap();
    assert!(
        bytes.len() > 10_000,
        "suspiciously small: {} bytes",
        bytes.len()
    );
    assert!(
        bytes.starts_with(b"ID3") || (bytes[0] == 0xFF && bytes[1] == 0xFB),
        "not an MP3: first bytes {:02X?}",
        &bytes[..3]
    );
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "requires a real Yandex OAuth token in YM_TOKEN"]
async fn downloads_full_track_with_token() {
    let Ok(token) = std::env::var("YM_TOKEN") else {
        eprintln!("YM_TOKEN not set; skipping");
        return;
    };
    let ym = YandexMusic::with_token(token);
    let login = ym.check_token().await.expect("token check");
    println!("token login: {login}");

    let track = ym.track("100878385").await.expect("track metadata");
    let dir = tempfile::tempdir().unwrap();
    let saved = ym
        .download(&track, dir.path())
        .await
        .expect("download full");
    assert!(!saved.preview, "expected full track with token");
    assert!(
        saved.bytes > 500_000,
        "full track too small: {}",
        saved.bytes
    );
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "requires YM_USER/YM_PASS for a free account"]
async fn login_exchanges_password_for_token() {
    let (Ok(user), Ok(pass)) = (std::env::var("YM_USER"), std::env::var("YM_PASS")) else {
        eprintln!("YM_USER/YM_PASS not set; skipping");
        return;
    };
    let ym = YandexMusic::login(&user, &pass)
        .await
        .expect("password login");
    let login = ym.check_token().await.expect("token check");
    assert!(!login.is_empty());
    println!("password login OK as {login}");
}
