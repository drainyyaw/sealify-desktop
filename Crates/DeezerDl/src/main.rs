use std::env;
use std::path::PathBuf;

use deezer_dl::Deezer;

fn usage() -> ! {
    eprintln!(
        "deezer-dl <url-or-id> [--out DIR] [--arl ARL] [--preview]\n\
         \n\
         examples:\n\
         \x20 deezer-dl 3135556\n\
         \x20 deezer-dl https://www.deezer.com/track/3135556 --out D:\\music\n\
         \x20 deezer-dl https://www.deezer.com/playlist/3155776842 --arl <ARL>\n\
         \n\
         Without --arl the full track is resolved on YouTube by artist/title/\n\
         duration (Deezer itself serves only 30s previews anonymously).\n\
         --arl gives the original Deezer file (MP3 128k free, higher with a\n\
         paid plan). --preview downloads only the 30s preview."
    );
    std::process::exit(2);
}

#[tokio::main(flavor = "multi_thread")]
async fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() || args[0] == "--help" || args[0] == "-h" {
        usage();
    }

    let mut input = None;
    let mut out = PathBuf::from(".");
    let mut arl = env::var("DEEZER_ARL").ok();
    let mut preview = false;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--out" => {
                i += 1;
                out = args.get(i).map(PathBuf::from).unwrap_or_else(|| usage());
            }
            "--arl" => {
                i += 1;
                arl = Some(args.get(i).cloned().unwrap_or_else(|| usage()));
            }
            "--preview" => preview = true,
            other => {
                if input.is_none() {
                    input = Some(other.to_string());
                } else {
                    usage();
                }
            }
        }
        i += 1;
    }
    let input = input.unwrap_or_else(|| usage());

    let dz = match arl {
        Some(arl) => match Deezer::with_arl(arl) {
            Ok(dz) => dz,
            Err(e) => {
                eprintln!("arl setup failed: {e}");
                std::process::exit(1);
            }
        },
        None => match Deezer::anonymous() {
            Ok(dz) => dz,
            Err(e) => {
                eprintln!("client setup failed: {e}");
                std::process::exit(1);
            }
        },
    };

    match dz.resolve(&input).await {
        Ok(deezer_dl::Resource::Track(track)) => {
            println!("{} — {}", track.artist, track.title);
            let result = if preview {
                dz.download_preview(&track, &out).await
            } else {
                dz.download(&track, &out).await
            };
            match result {
                Ok(d) => println!(
                    "  -> {} ({} bytes, {})",
                    d.path.display(),
                    d.bytes,
                    d.container
                ),
                Err(e) => {
                    eprintln!("  download failed: {e}");
                    std::process::exit(1);
                }
            }
        }
        Ok(deezer_dl::Resource::Playlist(playlist)) => {
            println!("{} ({} tracks)", playlist.title, playlist.tracks.len());
            let mut ok = 0;
            for track in &playlist.tracks {
                match dz.download(track, &out).await {
                    Ok(d) => {
                        ok += 1;
                        println!(
                            "  {} -> {} ({} bytes)",
                            track.title,
                            d.path.display(),
                            d.bytes
                        );
                    }
                    Err(e) => eprintln!("  {}: {e}", track.title),
                }
            }
            if ok == 0 {
                std::process::exit(1);
            }
        }
        Err(e) => {
            eprintln!("resolve failed: {e}");
            std::process::exit(1);
        }
    }
}
