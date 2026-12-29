use std::env;
use std::path::PathBuf;

use yandex_music_dl::YandexMusic;

fn usage() -> ! {
    eprintln!(
        "yandex-music-dl <url-or-id|search QUERY> [--out DIR] [--token TOKEN | --login USER --password PASS]\n\
         \n\
         examples:\n\
         \x20 yandex-music-dl 100878385\n\
         \x20 yandex-music-dl search \"che sayso says\"\n\
         \x20 yandex-music-dl https://music.yandex.ru/track/100878385 --token $env:YM_TOKEN\n\
         \x20 yandex-music-dl https://music.yandex.ru/album/12345 --login you@yandex.ru --password pass\n\
         \x20 yandex-music-dl https://music.yandex.ru/album/12345 --out D:\\music\n\
         \n\
         Without a token you get 30-second previews only.  A token comes from\n\
         any free Yandex account via --login/--password (or manually at:\n\
         \x20 https://oauth.yandex.ru/authorize?response_type=token&client_id=23cabbbdc6cd418abb4b39c32c41195d)"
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
    let mut token = env::var("YM_TOKEN").ok();
    let mut login = None;
    let mut password = None;

    let search_query = if args.first().map(String::as_str) == Some("search") {
        let mut words: Vec<String> = Vec::new();
        let mut j = 1;
        while j < args.len() {
            match args[j].as_str() {
                "--out" => {
                    j += 1;
                    out = args.get(j).map(PathBuf::from).unwrap_or_else(|| usage());
                }
                "--token" => {
                    j += 1;
                    token = Some(args.get(j).cloned().unwrap_or_else(|| usage()));
                }
                "--login" => {
                    j += 1;
                    login = Some(args.get(j).cloned().unwrap_or_else(|| usage()));
                }
                "--password" => {
                    j += 1;
                    password = Some(args.get(j).cloned().unwrap_or_else(|| usage()));
                }
                w => words.push(w.to_string()),
            }
            j += 1;
        }
        if words.is_empty() {
            usage();
        }
        Some(words.join(" "))
    } else {
        None
    };

    if search_query.is_none() {
        let mut i = 0;
        while i < args.len() {
            match args[i].as_str() {
                "--out" => {
                    i += 1;
                    out = args.get(i).map(PathBuf::from).unwrap_or_else(|| usage());
                }
                "--token" => {
                    i += 1;
                    token = Some(args.get(i).cloned().unwrap_or_else(|| usage()));
                }
                "--login" => {
                    i += 1;
                    login = Some(args.get(i).cloned().unwrap_or_else(|| usage()));
                }
                "--password" => {
                    i += 1;
                    password = Some(args.get(i).cloned().unwrap_or_else(|| usage()));
                }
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
    }

    let ym = match (token, login, password) {
        (Some(t), _, _) => YandexMusic::with_token(t),
        (None, Some(user), Some(pass)) => match YandexMusic::login(&user, &pass).await {
            Ok(ym) => {
                let name = ym.check_token().await.unwrap_or_else(|_| "unknown".into());
                eprintln!("logged in as {name}");
                ym
            }
            Err(e) => {
                eprintln!("login failed: {e}");
                std::process::exit(1);
            }
        },
        (None, None, None) => YandexMusic::anonymous(),
        _ => {
            eprintln!("--login and --password must be given together (or use --token)");
            std::process::exit(2);
        }
    };

    if let Some(query) = search_query {
        match ym.search_albums(&query).await {
            Ok(albums) => {
                if albums.is_empty() {
                    println!("no albums for {query:?}");
                    std::process::exit(1);
                }
                for a in albums {
                    println!("{}  https://music.yandex.ru/album/{}", a.title, a.id);
                }
            }
            Err(e) => {
                eprintln!("search failed: {e}");
                std::process::exit(1);
            }
        }
        return;
    }

    let input = input.unwrap_or_else(|| usage());

    match ym.resolve(&input).await {
        Ok(resource) => {
            let tracks = match &resource {
                yandex_music_dl::Resource::Track(t) => vec![t.clone()],
                yandex_music_dl::Resource::Album { tracks, .. } => tracks.clone(),
            };
            if tracks.is_empty() {
                eprintln!("no tracks found");
                std::process::exit(1);
            }
            println!("found {} track(s)", tracks.len());
            let mut ok = 0;
            for track in &tracks {
                match ym.download(track, &out).await {
                    Ok(d) => {
                        ok += 1;
                        let tag = if d.preview { " [preview 30s]" } else { "" };
                        println!(
                            "  {} -> {} ({} bytes){tag}",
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
