use std::env;
use std::path::PathBuf;

use vk_music::VkMusic;

fn usage() -> ! {
    eprintln!(
        "vk-music <url-or-query> [--out DIR] [--token TOKEN | --login USER --password PASS [--code 2FA]]\n\
         \n\
         examples:\n\
         \x20 vk-music \"daft punk\" --token <TOKEN>\n\
         \x20 vk-music https://vk.com/audios37663148 --login user@example.com --password secret\n\
         \x20 vk-music https://vk.com/music/playlist/37663148_42 --token <TOKEN> --out D:\\music\n\
         \n\
         Auth: either --token (existing access token) or --login/--password\n\
         (OAuth password grant; VK_TOKEN env var also works)."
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
    let mut token = env::var("VK_TOKEN").ok();
    let mut login = None;
    let mut password = None;
    let mut code = None;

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
            "--code" => {
                i += 1;
                code = Some(args.get(i).cloned().unwrap_or_else(|| usage()));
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
    let input = input.unwrap_or_else(|| usage());

    let vk = match (token, login, password) {
        (Some(token), _, _) => match VkMusic::with_token(token) {
            Ok(vk) => vk,
            Err(e) => {
                eprintln!("client setup failed: {e}");
                std::process::exit(1);
            }
        },
        (None, Some(user), Some(pass)) => {
            let result = match &code {
                Some(code) => VkMusic::login_2fa(&user, &pass, code).await,
                None => VkMusic::login(&user, &pass).await,
            };
            match result {
                Ok(vk) => vk,
                Err(e) => {
                    eprintln!("login failed: {e}");
                    std::process::exit(1);
                }
            }
        }
        _ => {
            eprintln!("auth required: pass --token or --login/--password");
            std::process::exit(2);
        }
    };

    let is_url = input.starts_with("https://vk.com/") || input.starts_with("https://m.vk.com/");
    if !is_url {
        match vk.search(&input).await {
            Ok(tracks) => {
                println!("{} results", tracks.len());
                for t in &tracks {
                    let mark = if t.url.is_some() { "+" } else { "-" };
                    println!(
                        "  {mark} {} — {} ({}:{:02})",
                        t.artist,
                        t.title,
                        t.duration_s / 60,
                        t.duration_s % 60
                    );
                }
            }
            Err(e) => {
                eprintln!("search failed: {e}");
                std::process::exit(1);
            }
        }
        return;
    }

    match vk.resolve(&input).await {
        Ok(vk_music::Resource::Audio(audio)) => {
            println!("{} — {}", audio.artist, audio.title);
            download_one(&vk, &audio, &out).await;
        }
        Ok(vk_music::Resource::Audios(audios)) => {
            println!("{} audios", audios.len());
            for audio in &audios {
                download_one(&vk, audio, &out).await;
            }
        }
        Ok(vk_music::Resource::Playlist(playlist)) => {
            println!("{} ({} audios)", playlist.title, playlist.audios.len());
            for audio in &playlist.audios {
                download_one(&vk, audio, &out).await;
            }
        }
        Err(e) => {
            eprintln!("resolve failed: {e}");
            std::process::exit(1);
        }
    }
}

async fn download_one(vk: &VkMusic, audio: &vk_music::Audio, out: &std::path::Path) {
    match vk.download(audio, out).await {
        Ok(d) => println!(
            "  {} — {} -> {} ({} bytes, {})",
            d.audio.artist,
            d.audio.title,
            d.path.display(),
            d.bytes,
            d.container
        ),
        Err(e) => eprintln!("  {} — {}: {e}", audio.artist, audio.title),
    }
}
