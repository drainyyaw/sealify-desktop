use soundcloud_dl::{
    hls,
    model::{Transcoding, TranscodingFormat},
    mp4,
};
use std::{
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering::SeqCst},
    },
    time::{Duration, Instant},
};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    net::TcpListener,
};

const COUNT: usize = 22;
const INIT: &[u8] = include_bytes!("fixtures/init.mp4");

struct Cdn {
    url: String,
    hits: [AtomicUsize; COUNT],
    active: AtomicUsize,
    peak: AtomicUsize,
    segments: Vec<Vec<u8>>,
    fail: Option<(usize, u16)>,
}

impl Cdn {
    async fn start(fail: Option<(usize, u16)>) -> Arc<Self> {
        let server = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let cdn = Arc::new(Self {
            url: format!("http://{}/playlist", server.local_addr().unwrap()),
            hits: std::array::from_fn(|_| AtomicUsize::new(0)),
            active: AtomicUsize::new(0),
            peak: AtomicUsize::new(0),
            segments: (0..COUNT)
                .map(|i| {
                    std::fs::read(format!(
                        "{}/tests/fixtures/data{i:03}.m4s",
                        env!("CARGO_MANIFEST_DIR")
                    ))
                    .unwrap()
                })
                .collect(),
            fail,
        });
        let state = cdn.clone();
        tokio::spawn(async move {
            while let Ok((socket, _)) = server.accept().await {
                let state = state.clone();
                tokio::spawn(async move {
                    let mut reader = BufReader::new(socket);
                    let mut request = String::new();
                    if reader.read_line(&mut request).await.is_err() {
                        return;
                    }
                    let Some(path) = request.split_whitespace().nth(1) else {
                        return;
                    };
                    let mut line = String::new();
                    while let Ok(n) = reader.read_line(&mut line).await {
                        if n <= 2 {
                            break;
                        }
                        line.clear();
                    }
                    let mut status = 200;
                    let mut playlist = String::new();
                    let body = match path {
                        "/playlist" => {
                            playlist.push_str("#EXTM3U\n#EXT-X-MAP:URI=\"init.mp4\"\n");
                            for i in 0..COUNT {
                                playlist.push_str(&format!("#EXTINF:10,\n/{i}\n"));
                            }
                            playlist.push_str("#EXT-X-ENDLIST\n");
                            playlist.as_bytes()
                        }
                        "/init.mp4" => INIT,
                        _ => {
                            let i: usize = path[1..].parse().unwrap();
                            let hit = state.hits[i].fetch_add(1, SeqCst);
                            state
                                .peak
                                .fetch_max(1 + state.active.fetch_add(1, SeqCst), SeqCst);
                            tokio::time::sleep(Duration::from_millis(if i.is_multiple_of(4) {
                                55
                            } else {
                                30
                            }))
                            .await;
                            state.active.fetch_sub(1, SeqCst);
                            if let Some((target, code)) = state.fail
                                && i == target
                                && hit == 0
                            {
                                status = code;
                            }
                            &state.segments[i]
                        }
                    };
                    let mut socket = reader.into_inner();
                    let wait = if status == 429 {
                        "Retry-After: 1\r\n"
                    } else {
                        ""
                    };
                    let head = format!(
                        "HTTP/1.1 {status} test\r\n{wait}Connection: close\r\nContent-Length: {}\r\n\r\n",
                        body.len()
                    );
                    if socket.write_all(head.as_bytes()).await.is_ok() {
                        let _ = socket.write_all(body).await;
                    }
                });
            }
        });
        cdn
    }
    fn format(&self) -> Transcoding {
        Transcoding {
            url: self.url.clone(),
            preset: "aac_160k".into(),
            duration: 0,
            snipped: false,
            quality: "sq".into(),
            format: Some(TranscodingFormat {
                protocol: "hls".into(),
                mime_type: "audio/mp4".into(),
            }),
        }
    }
    fn requests(&self) -> usize {
        self.hits.iter().map(|v| v.load(SeqCst)).sum()
    }
}

fn client() -> reqwest::Client {
    reqwest::Client::builder().no_proxy().build().unwrap()
}

#[tokio::test]
async fn ordered_audio() {
    let cdn = Cdn::start(None).await;
    let http = client();
    let start = Instant::now();
    let audio = hls::download_stream(&http, &cdn.url, &cdn.format(), &Default::default(), None)
        .await
        .unwrap();
    println!(
        "time_ms={} requests={} peak={} output_bytes={} duration_ms={}",
        start.elapsed().as_millis(),
        cdn.requests(),
        cdn.peak.load(SeqCst),
        audio.bytes.len(),
        audio.duration_ms
    );
    assert_eq!(cdn.requests(), COUNT);
    assert!((2..=4).contains(&cdn.peak.load(SeqCst)));
    assert_eq!(audio.bytes, mp4::remux(INIT, &cdn.segments).unwrap().bytes);
}

#[tokio::test]
async fn transient_failure_retries_one_segment_and_progress_never_rewinds() {
    let cdn = Cdn::start(Some((6, 503))).await;
    let reports = Arc::new(std::sync::Mutex::new(Vec::new()));
    let sink = reports.clone();
    let progress = move |pct| sink.lock().unwrap().push(pct);
    let audio = hls::download_stream(
        &client(),
        &cdn.url,
        &cdn.format(),
        &Default::default(),
        Some(&progress),
    )
    .await
    .unwrap();
    assert_eq!(cdn.requests(), COUNT + 1);
    assert_eq!(cdn.hits[6].load(SeqCst), 2);
    assert_eq!(audio.bytes, mp4::remux(INIT, &cdn.segments).unwrap().bytes);
    let p = reports.lock().unwrap();
    assert!(p.windows(2).all(|pair| pair[0] < pair[1]));
    assert_eq!(p.last(), Some(&95));
}

#[tokio::test]
async fn concurrent_and_warm_downloads_share_only_matching_segments() {
    let cdn = Cdn::start(None).await;
    let http = client();
    let cache = hls::StreamCache::default();
    let opts = Default::default();
    let format = cdn.format();
    let load = || cache.download(&http, &cdn.url, &format, &opts, None);
    let (a, b) = tokio::join!(load(), load());
    let bytes = a.unwrap().bytes;
    assert_eq!(bytes, b.unwrap().bytes);
    assert_eq!(cdn.requests(), COUNT);
    let start = Instant::now();
    assert_eq!(load().await.unwrap().bytes, bytes);
    println!(
        "warm_ms={} new_segment_requests={}",
        start.elapsed().as_millis(),
        cdn.requests() - COUNT
    );
    assert_eq!(cdn.requests(), COUNT);
    let mut other = cdn.format();
    other.url.push_str("/different-source");
    cache
        .download(&http, &cdn.url, &other, &opts, None)
        .await
        .unwrap();
    assert_eq!(cdn.requests(), 2 * COUNT);
}

#[tokio::test]
async fn rate_limit_delays_retry_without_refetching_other_segments() {
    let cdn = Cdn::start(Some((0, 429))).await;
    let start = Instant::now();
    hls::download_stream(
        &client(),
        &cdn.url,
        &cdn.format(),
        &Default::default(),
        None,
    )
    .await
    .unwrap();
    assert!(start.elapsed() >= Duration::from_secs(1));
    assert_eq!(cdn.requests(), COUNT + 1);
    assert_eq!(cdn.hits[0].load(SeqCst), 2);
}

#[tokio::test]
async fn permanent_failure_is_not_retried_and_partial_result_is_not_success() {
    let cdn = Cdn::start(Some((2, 403))).await;
    let err = hls::download_stream(
        &client(),
        &cdn.url,
        &cdn.format(),
        &Default::default(),
        None,
    )
    .await;
    assert!(err.is_err());
    assert_eq!(cdn.hits[2].load(SeqCst), 1);
    assert!(cdn.requests() < COUNT);
}

#[tokio::test]
async fn abort_stops_requests_and_retry_reuses_completed_segments() {
    let cdn = Cdn::start(None).await;
    let http = client();
    let cache = hls::StreamCache::default();
    let opts = Default::default();
    let format = cdn.format();
    let ready = Arc::new(tokio::sync::Notify::new());
    let signal = ready.clone();
    let progress = move |pct| {
        if pct >= 25 {
            signal.notify_one()
        }
    };
    tokio::select! {
        _ = ready.notified()=>{},
        _ = cache.download(&http,&cdn.url,&format,&opts,Some(&progress))=>panic!("early completion"),
    }
    let issued = cdn.requests();
    assert!(issued < COUNT);
    assert_eq!(cdn.hits[0].load(SeqCst), 1);
    let resumed = cache
        .download(&http, &cdn.url, &format, &opts, None)
        .await
        .unwrap();
    assert_eq!(cdn.hits[0].load(SeqCst), 1);
    assert_eq!(
        resumed.bytes,
        mp4::remux(INIT, &cdn.segments).unwrap().bytes
    );
}
