use soundcloud_dl::{DownloadOptions, SoundCloud};
use std::path::PathBuf;

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() {
        eprintln!("usage: soundcloud-dl <URL> [--out DIR] [--json] [--client-id ID]");
        std::process::exit(2);
    }

    let mut url = None;
    let mut out_dir = PathBuf::from(".");
    let mut save_json = false;
    let mut client_id = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--out" | "-o" => {
                out_dir = args
                    .get(i + 1)
                    .map(PathBuf::from)
                    .unwrap_or_else(|| PathBuf::from("."));
                i += 1;
            }
            "--json" => save_json = true,
            "--client-id" => {
                client_id = args.get(i + 1).cloned();
                i += 1;
            }
            other if !other.starts_with('-') && url.is_none() => url = Some(other.to_string()),
            other => eprintln!("unknown flag: {other}"),
        }
        i += 1;
    }

    let Some(url) = url else {
        eprintln!("missing URL");
        std::process::exit(2);
    };

    let sc = match SoundCloud::with_client_id(client_id.as_deref()).await {
        Ok(c) => c,
        Err(e) => {
            eprintln!("client setup failed: {e}");
            std::process::exit(1);
        }
    };

    let opts = DownloadOptions { save_json };
    let tracks = match sc.resolve_tracks(&url).await {
        Ok(t) => t,
        Err(e) => {
            eprintln!("resolve failed: {e}");
            std::process::exit(1);
        }
    };

    println!("tracks: {}", tracks.len());
    let mut failed = 0;
    for track in &tracks {
        match sc.download(track, &out_dir, &opts).await {
            Ok(audio) => println!("saved {} ({} bytes)", audio.path.display(), audio.bytes),
            Err(e) => {
                eprintln!("skip {}: {e}", track.permalink_url);
                failed += 1;
            }
        }
    }
    if failed > 0 {
        eprintln!("{failed} track(s) skipped");
    }
}
