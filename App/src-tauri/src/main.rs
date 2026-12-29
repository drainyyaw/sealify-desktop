#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::sync::Mutex;

use sealify_core::{Action, Playback, Player};
use tauri::{Manager, State};

mod account;
mod autostart;
mod catalog;
#[cfg(test)]
mod desktop_tests;
mod discord;
mod feeds;
mod frame;
mod imports;
mod library;
mod logos;
mod lyrics;
mod network;
mod notice;
mod preferences;
mod recommendation_audio;
mod recommendation_state;
mod runtime;
mod soundcloud;
mod stems;
mod storage;
mod ui_scale;
mod updater;
mod wallpaper;
mod webview_fetch;

#[tauri::command]
async fn control(
    app: tauri::AppHandle,
    action: Action,
    player: State<'_, Mutex<Player>>,
    audio: State<'_, network::Network>,
) -> Result<Playback, String> {
    let mut action = action;
    if let Action::Mix { plan, .. } = &mut action {
        audio.bind_stems(&app, plan);
    }
    let mut player = player.lock().map_err(|_| "Ошибка плеера")?;
    if matches!(
        action,
        Action::Play(_) | Action::Mix { .. } | Action::Stop | Action::Next | Action::Previous
    ) {
        audio.stop();
    }
    let status = player.control(action)?;
    if status.ended && audio.failed() {
        return Err("Аудиопоток прервался. Нажмите Play, чтобы повторить.".into());
    }
    Ok(status)
}

#[tauri::command]
async fn prepare_local(
    upcoming: [Option<usize>; 2],
    replay: Vec<usize>,
    player: State<'_, Mutex<Player>>,
) -> Result<Vec<usize>, String> {
    let job = player
        .lock()
        .map_err(|_| "Ошибка плеера")?
        .preload_with_replay(upcoming, &replay);
    tauri::async_runtime::spawn_blocking(move || job.run())
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn local_waveform(
    app: tauri::AppHandle,
    index: Option<usize>,
    url: Option<String>,
    player: State<'_, Mutex<Player>>,
) -> Result<Option<Vec<u8>>, String> {
    let file = match url {
        Some(url) => library::audio_file(&library::folder(&app, &url)?),
        None => None,
    };
    let job = {
        let player = player.lock().map_err(|_| "Ошибка плеера")?;
        match index {
            Some(index) => player.waveform_job(index),
            None => file.and_then(|path| player.saved_waveform_job(path)),
        }
    };
    let Some(job) = job else { return Ok(None) };
    tauri::async_runtime::spawn_blocking(move || job.analyze())
        .await
        .map_err(|e| e.to_string())
}

fn player_app() -> tauri::Builder<tauri::Wry> {
    tauri::Builder::default()
        .plugin(
            tauri::plugin::Builder::<tauri::Wry>::new("service-controls")
                .js_init_script_on_all_frames(include_str!("widget_controls.js"))
                .build(),
        )
        .manage(Mutex::new(Player::default()))
        .manage(autostart::Registration::default())
        .on_window_event(frame::window_event)
        .manage(ui_scale::Scale::default())
        .on_window_event(ui_scale::window_event)
        .manage(imports::Imports::default())
        .on_window_event(imports::window_event)
        .manage(lyrics::Lyrics::default())
        .manage(soundcloud::SearchClient::default())
        .manage(catalog::Catalog::default())
        .manage(feeds::Feeds::default())
        .manage(network::Network::default())
        .manage(discord::Discord::default())
        .manage(account::yandex::YandexAccount::default())
        .invoke_handler(main_commands())
}

fn main_commands() -> impl Fn(tauri::ipc::Invoke<tauri::Wry>) -> bool + Send + Sync + 'static {
    let commands: fn(tauri::ipc::Invoke<tauri::Wry>) -> bool = tauri::generate_handler![
        imports::pick_tracks,
        imports::cancel_import,
        imports::imported_tracks,
        imports::import_favorite,
        imports::remove_import,
        imports::import_cover,
        imports::metadata::file_tags,
        imports::metadata::save_file_links,
        imports::metadata::embedded_cover,
        imports::edits::save_import_tags,
        imports::edits::export_import,
        catalog::cover::cover_thumbnail,
        lyrics::lyrics_lookup,
        lyrics::lyrics_cache,
        lyrics::lyrics_pick,
        lyrics::alignment::lyrics_align,
        control,
        frame::window_glass,
        wallpaper::wallpaper_preview,
        ui_scale::window_scale,
        notice::track_notice,
        notice::focus_notice_editor,
        preferences::window_logos,
        preferences::player_settings,
        autostart::windows_autostart,
        updater::updates,
        preferences::flow_settings,
        prepare_local,
        local_waveform,
        recommendation_audio::recommendation_audio,
        recommendation_state::recommendation_state,
        lyrics::recommendation_lyrics,
        soundcloud::search,
        soundcloud::details::soundcloud_details,
        soundcloud::sets::soundcloud_set_index,
        soundcloud::sets::likes::soundcloud_public_likes,
        soundcloud::sets::albums::soundcloud_releases,
        soundcloud::sets::albums::soundcloud_top,
        soundcloud::sets::soundcloud_set_track,
        soundcloud::related_tracks,
        soundcloud::cancel_search,
        catalog::catalog_search,
        catalog::catalog_link,
        catalog::music::music_link,
        catalog::music::albums::album_search,
        catalog::music::albums::yandex_releases,
        catalog::music::albums::deezer_releases,
        catalog::music::popularity::artist_top,
        catalog::music::playlist_page,
        catalog::music::yandex::yandex_likes,
        catalog::music::yandex::yandex_liked_tracks,
        catalog::cancel_catalog,
        catalog::artist::artist_search,
        catalog::artist::artist_samples,
        catalog::artist::artist_releases,
        catalog::artist::release_tracks,
        catalog::artist::artist_recordings,
        catalog::editions::release_edition,
        catalog::alternatives::release_candidates,
        catalog::alternatives::verify_recording,
        feeds::artist_feed,
        account::open_account,
        account::soundcloud_site::soundcloud_site,
        account::spotify_set_token,
        account::yandex::yandex_account,
        account::yandex::yandex_search,
        account::yandex::cancel_yandex_login,
        account::open_track_page,
        account::open_catalog_search,
        discord::discord_settings,
        discord::discord_presence,
        library::archive_downloads,
        library::locations::storage_paths,
        library::listening::listening_state,
        library::counts::play_counts,
        library::sources::audio_sources,
        library::saved_tracks,
        library::saved_format,
        library::playlists::saved_playlists,
        library::playlists::save_playlist,
        library::playlists::remove_playlist,
        library::shelves::playlist_shelves,
        library::set_favorite,
        library::download_track,
        library::transfers::cancel_download,
        library::attach_track,
        library::remove_download,
        feeds::profile_tracks,
        network::warm_audio,
        network::flow_clip,
        network::flow_beat,
        network::flow_stems,
        network::cancel_flow_stems,
        network::flow_preview,
        network::load_audio,
        network::start_audio
    ];
    move |invoke| invoke.message.webview_ref().label() == "main" && commands(invoke)
}

fn setup(app: &mut tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    library::listening::setup(app)?;
    library::counts::setup(app)?;
    recommendation_state::setup(app)?;
    updater::setup(app);
    frame::setup(app)
}

fn shutdown(app: &tauri::AppHandle) {
    app.state::<network::Network>().cancel_stems();
    app.state::<lyrics::Lyrics>().cancel_alignment();
    app.state::<library::listening::Listening>().flush();
    let _ = app.state::<library::counts::Store>().flush();
    let _ = app.state::<recommendation_state::Store>().flush();
    app.state::<discord::Discord>().shutdown();
    updater::on_exit(app);
}

fn main() {
    runtime::locate();
    let app = player_app()
        .setup(setup)
        .build(tauri::generate_context!())
        .expect("Не удалось открыть окно Sealify");
    if let (Ok(profile), Ok(exe)) = (app.path().app_local_data_dir(), std::env::current_exe())
        && let Some(directory) = exe.parent()
    {
        library::locations::prepare(&profile, directory);
    }
    app.run(|app, event| {
        if matches!(event, tauri::RunEvent::Exit) {
            shutdown(app);
        }
    });
}
