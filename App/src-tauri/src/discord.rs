mod account;
use crate::{catalog, logos::Logo, storage};
use account::Account;
use futures_util::future::{Either, select};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    io,
    path::Path,
    sync::Mutex,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tauri::{Manager, State, WebviewWindow};
use tokio::{
    io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader},
    net::windows::named_pipe::{ClientOptions, NamedPipeClient},
    sync::watch,
    time::timeout,
};

const SEALIFY_ID: &str = "1585823788543643690";
const APP_ID: &str = match option_env!("SEALIFY_DISCORD_APP_ID") {
    Some(id) => id,
    None => SEALIFY_ID,
};
pub(super) const VOICE_APPS: &[(Logo, &str)] = &[
    (Logo::Classic, SEALIFY_ID),
    (Logo::Sakura, "1586203691793387682"),
    (Logo::Pirate, "1586205652995416074"),
    (Logo::Rasta, "1586205979190628404"),
    (Logo::Sleepy, "1586206313015419083"),
    (Logo::Crown, "1586206562253541399"),
    (Logo::Devil, "1586206790679535710"),
];
const SETTINGS_ERROR: &str = "Не удалось сохранить настройку Discord.";
const RPC_TIMEOUT: Duration = Duration::from_secs(4);
const MAX_PACKET: usize = 64 * 1024;

fn activity_type(voice_icon: bool) -> u8 {
    if voice_icon { 0 } else { 2 }
}

fn application_for(card: &Value) -> &'static str {
    if APP_ID != SEALIFY_ID || card["type"] != activity_type(true) {
        return APP_ID;
    }
    let assets = &card["assets"];
    let badge = assets.get("small_image").unwrap_or(&assets["large_image"]);
    VOICE_APPS
        .iter()
        .find_map(|(logo, id)| (badge == logo.asset()).then_some(*id))
        .unwrap_or(APP_ID)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Track {
    title: String,
    artist: String,
    album_title: Option<String>,
    artwork: Option<String>,
    permalink: Option<String>,
    paused: bool,
    position_ms: u64,
    duration_ms: u64,
}

fn label(text: &str) -> String {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut text = text[..text.floor_char_boundary(128)].to_owned();
    if text.is_empty() {
        return "Без названия".into();
    }
    if text.chars().count() == 1 {
        text.push_str(" ·");
    }
    text
}

fn clock(ms: u64) -> String {
    let seconds = ms / 1000;
    if seconds < 3600 {
        format!("{}:{:02}", seconds / 60, seconds % 60)
    } else {
        format!(
            "{}:{:02}:{:02}",
            seconds / 3600,
            seconds / 60 % 60,
            seconds % 60
        )
    }
}

fn public_track(url: &str) -> Option<&str> {
    let path = url.split(['?', '#']).next()?.trim_end_matches('/');
    if path.len() > 512 || !catalog::valid_page(path) {
        return None;
    }
    Some(path)
}

impl Track {
    fn activity(self, now: u64, voice_icon: bool) -> Value {
        let artist = if self.artist.trim().is_empty() {
            "Неизвестный исполнитель".into()
        } else {
            label(&self.artist)
        };
        let position = self.position_ms.min(86_400_000);
        let album = self.album_title.as_deref().map(str::trim).filter(|s| {
            !s.is_empty() && !s.contains("://") && !s.contains('\\') && !s.starts_with('/')
        });
        let duration = (1..=86_400_000)
            .contains(&self.duration_ms)
            .then_some(self.duration_ms);
        let mut activity = json!({
            "type": activity_type(voice_icon), "name": artist, "details": label(&self.title),
            "status_display_type": if self.paused { 1 } else { 2 }
        });
        if self.paused {
            let time = match duration {
                Some(total) => format!("{} / {}", clock(position.min(total)), clock(total)),
                None => clock(position),
            };
            let mut state = format!("⏸ На паузе · {time}");
            if let Some(album) = album {
                state.push_str(" · ");
                state.push_str(album);
            }
            activity["state"] = json!(label(&state));
        } else {
            if let Some(album) = album {
                activity["state"] = json!(label(album));
            }
            let start = now.saturating_sub(position / 1000);
            activity["timestamps"] = json!({"start":start});
            if let Some(total) = duration.filter(|&d| d > position) {
                activity["timestamps"]["end"] = json!(start + total.div_ceil(1000));
            }
        }
        if let Some(cover) = self.artwork.filter(|s| {
            s.len() <= 256
                && catalog::artwork(s)
                && !s.contains(['?', '#'])
                && s.strip_prefix("https://i1.sndcdn.com/").is_none_or(|key| {
                    !key.is_empty()
                        && key
                            .bytes()
                            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
                })
        }) {
            activity["assets"] = json!({"large_image":cover, "large_text":activity["details"]});
            if APP_ID == SEALIFY_ID {
                activity["assets"]["small_image"] = json!(Logo::Classic.asset());
                activity["assets"]["small_text"] = json!("Sealify");
            }
        } else if APP_ID == SEALIFY_ID {
            activity["assets"] = json!({
                "large_image": Logo::Classic.asset(), "large_text": activity["details"]
            });
        }
        if let Some(link) = self.permalink.as_deref().and_then(public_track) {
            activity["buttons"] = json!([{"label":"ВКИНУТЬСЯ", "url":link}]);
            activity["details_url"] = json!(link);
            if let Some(assets) = activity.get_mut("assets") {
                assets["large_url"] = json!(link);
            }
        }
        activity
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
enum Status {
    Disabled,
    Unconfigured,
    Idle,
    Waiting,
    Mismatch,
    Connected,
    Rejected,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    enabled: bool,
    voice_icon: bool,
    status: Status,
    username: Option<String>,
}

#[derive(Default)]
struct StateData {
    worker: Option<Worker>,
    logo: Logo,
}

#[derive(Default)]
pub struct Discord(Mutex<StateData>, tokio::sync::Mutex<()>);

fn apply_logo(card: &mut Value, logo: Logo) -> bool {
    if APP_ID != SEALIFY_ID {
        return false;
    }
    let Some(assets) = card.get_mut("assets") else {
        return false;
    };
    let key = if assets.get("small_image").is_some() {
        "small_image"
    } else {
        "large_image"
    };
    let image = if logo == Logo::Jester {
        Logo::Classic.asset()
    } else {
        logo.asset()
    };
    if assets[key] == image {
        return false;
    }
    assets[key] = json!(image);
    true
}

impl Discord {
    pub fn set_logo(&self, logo: Logo) -> Result<(), &'static str> {
        let mut state = self.0.lock().map_err(|_| SETTINGS_ERROR)?;
        state.logo = logo;
        if let Some(worker) = &state.worker {
            worker.current.send_if_modified(|current| {
                current.as_mut().is_some_and(|card| apply_logo(card, logo))
            });
        }
        Ok(())
    }

    #[cfg(test)]
    pub fn capture(&self) -> watch::Receiver<Option<Value>> {
        let (current, receiver) = watch::channel(None);
        let (_, status) = watch::channel(Status::Connected);
        self.0.lock().unwrap().worker.replace(Worker {
            account: Some(Account::test_user()),
            enabled: true,
            voice_icon: true,
            current,
            status,
        });
        receiver
    }

    pub fn shutdown(&self) {
        let Some(worker) = self.0.lock().ok().and_then(|mut slot| slot.worker.take()) else {
            return;
        };
        worker.update(None);
        drop(worker.current);
        let mut status = worker.status;
        tauri::async_runtime::block_on(async {
            let _ = timeout(Duration::from_millis(250), async {
                while status.changed().await.is_ok() {}
            })
            .await;
        });
    }
}

struct Worker {
    account: Option<Account>,
    enabled: bool,
    voice_icon: bool,
    current: watch::Sender<Option<Value>>,
    status: watch::Receiver<Status>,
}

impl Worker {
    fn new(account: Option<Account>, enabled: bool, voice_icon: bool) -> Self {
        let (current, changes) = watch::channel(None);
        let (state, status) = watch::channel(Status::Idle);
        if !valid_id(APP_ID) {
            state.send_replace(Status::Unconfigured);
        } else if let Some(user) = &account {
            tauri::async_runtime::spawn(run(user.id.clone(), changes, state));
        }
        Self {
            enabled: enabled && account.is_some() && valid_id(APP_ID),
            account,
            voice_icon,
            current,
            status,
        }
    }

    fn load(root: &Path) -> Self {
        Self::new(
            Account::load(root),
            !root.join("discord-disabled").try_exists().unwrap_or(true),
            !root.join("discord-listening").try_exists().unwrap_or(true),
        )
    }

    fn set_account(&mut self, root: &Path, user: Option<Account>) -> Result<(), &'static str> {
        if user.is_some() {
            if self.account.is_some() {
                return Err("Сначала отвяжите текущий аккаунт Discord.");
            }
            save_opt_out(&root.join("discord-disabled"), true)?;
        }
        account::save(root, user.as_ref()).map_err(|_| SETTINGS_ERROR)?;
        self.update(None);
        *self = Self::new(user, true, self.voice_icon);
        Ok(())
    }

    fn set_enabled(&mut self, root: &Path, enabled: bool) -> Result<(), &'static str> {
        if enabled && self.account.is_none() {
            return Err("Сначала привяжите Discord.");
        }
        save_opt_out(&root.join("discord-disabled"), enabled)?;
        self.enabled = enabled;
        if !enabled {
            self.update(None);
        }
        Ok(())
    }

    fn update(&self, activity: Option<Value>) {
        let next = if self.enabled { activity } else { None };
        self.current.send_if_modified(|old| {
            if *old == next {
                return false;
            }
            *old = next;
            true
        });
    }

    fn set_voice_icon(&mut self, enabled: bool) {
        if self.voice_icon == enabled {
            return;
        }
        self.voice_icon = enabled;
        self.current.send_if_modified(|current| {
            let Some(card) = current else {
                return false;
            };
            card["type"] = json!(activity_type(enabled));
            true
        });
    }

    fn settings(&self) -> Settings {
        let status = match *self.status.borrow() {
            Status::Unconfigured => Status::Unconfigured,
            _ if !self.enabled => Status::Disabled,
            _ if self.current.borrow().is_none() => Status::Idle,
            Status::Idle => Status::Waiting,
            raw => raw,
        };
        Settings {
            enabled: self.enabled,
            voice_icon: self.voice_icon,
            status,
            username: self.account.as_ref().map(|user| user.username.clone()),
        }
    }
}

fn save_opt_out(flag: &Path, enabled: bool) -> Result<(), &'static str> {
    if enabled {
        storage::forget(flag)
    } else {
        storage::write(flag, b"")
    }
    .map_err(|_| SETTINGS_ERROR)
}

#[tauri::command]
pub async fn discord_settings(
    window: WebviewWindow,
    discord: State<'_, Discord>,
    link: Option<bool>,
    enabled: Option<bool>,
    voice_icon: Option<bool>,
) -> Result<Settings, &'static str> {
    if window.label() != "main" {
        return Err(SETTINGS_ERROR);
    }
    let root = window
        .path()
        .app_local_data_dir()
        .map_err(|_| SETTINGS_ERROR)?;
    let _settings = discord.1.lock().await;
    let account = if link == Some(true) && valid_id(APP_ID) {
        let (_, user) = connect(APP_ID, None)
            .await
            .map_err(|error| match error.kind() {
                io::ErrorKind::InvalidInput => "Discord отклонил подключение Sealify.",
                io::ErrorKind::InvalidData => {
                    "Войдите в аккаунт в настольном Discord и повторите привязку."
                }
                _ => "Откройте Discord на компьютере и снова нажмите «Привязать Discord».",
            })?;
        Some(user)
    } else {
        None
    };
    let mut guard = discord.0.lock().map_err(|_| SETTINGS_ERROR)?;
    let worker = guard.worker.get_or_insert_with(|| Worker::load(&root));
    if *worker.status.borrow() == Status::Unconfigured {
        return Ok(worker.settings());
    }
    if link.is_some() {
        worker.set_account(&root, account)?;
    } else if let Some(enabled) = enabled {
        worker.set_enabled(&root, enabled)?;
    } else if let Some(voice_icon) = voice_icon {
        save_opt_out(&root.join("discord-listening"), voice_icon)?;
        worker.set_voice_icon(voice_icon);
    }
    Ok(worker.settings())
}

fn valid_id(id: &str) -> bool {
    (17..=20).contains(&id.len()) && id.parse::<u64>().is_ok_and(|n| n.to_string() == id)
}

#[tauri::command]
pub fn discord_presence(window: WebviewWindow, discord: State<'_, Discord>, track: Option<Track>) {
    if window.label() != "main" {
        return;
    }
    if let Ok(guard) = discord.0.lock()
        && let Some(worker) = guard.worker.as_ref()
        && worker.enabled
    {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        worker.update(track.map(|track| {
            let mut card = track.activity(now, worker.voice_icon);
            apply_logo(&mut card, guard.logo);
            card
        }));
    }
}

async fn write(pipe: &mut (impl AsyncWrite + Unpin), opcode: u32, bytes: &[u8]) -> io::Result<()> {
    let mut packet = Vec::with_capacity(8 + bytes.len());
    packet.extend(opcode.to_le_bytes());
    packet.extend((bytes.len() as u32).to_le_bytes());
    packet.extend_from_slice(bytes);
    pipe.write_all(&packet).await
}

async fn read(pipe: &mut (impl AsyncRead + Unpin)) -> io::Result<(u32, Vec<u8>)> {
    let opcode = pipe.read_u32_le().await?;
    let length = pipe.read_u32_le().await? as usize;
    if length > MAX_PACKET {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut bytes = vec![0; length];
    pipe.read_exact(&mut bytes).await?;
    Ok((opcode, bytes))
}

#[derive(Deserialize)]
struct Reply {
    evt: Option<String>,
    cmd: Option<String>,
    nonce: Option<String>,
    data: Option<ReplyData>,
}

#[derive(Deserialize)]
struct ReplyData {
    user: Option<Account>,
}

async fn receive(pipe: &mut (impl AsyncRead + AsyncWrite + Unpin)) -> io::Result<Option<Reply>> {
    let (opcode, data) = read(pipe).await?;
    match opcode {
        1 => {
            let reply: Reply = serde_json::from_slice(&data)?;
            if reply.evt.as_deref() == Some("ERROR") {
                return Err(io::ErrorKind::InvalidInput.into());
            }
            Ok(Some(reply))
        }
        2 => {
            #[derive(Deserialize)]
            struct Close {
                code: u32,
            }
            if let Ok(Close { code: 4000 }) = serde_json::from_slice(&data) {
                return Err(io::ErrorKind::InvalidInput.into());
            }
            Err(io::ErrorKind::ConnectionAborted.into())
        }
        3 => {
            write(pipe, 4, &data).await?;
            Ok(None)
        }
        4 => Ok(None),
        _ => Err(io::ErrorKind::ConnectionAborted.into()),
    }
}

async fn handshake(
    pipe: &mut (impl AsyncRead + AsyncWrite + Unpin),
    id: &str,
    expected: Option<&str>,
) -> io::Result<Account> {
    let hello = json!({"v":1,"client_id":id});
    write(pipe, 0, &serde_json::to_vec(&hello)?).await?;
    loop {
        if let Some(reply) = receive(pipe).await?
            && reply.evt.as_deref() == Some("READY")
            && reply.cmd.as_deref() == Some("DISPATCH")
        {
            let user = reply
                .data
                .and_then(|d| d.user)
                .filter(Account::valid)
                .ok_or(io::ErrorKind::InvalidData)?;
            if expected.is_some_and(|id| id != user.id) {
                return Err(io::ErrorKind::PermissionDenied.into());
            }
            return Ok(user);
        }
    }
}

async fn receive_connected(
    pipe: &mut (impl AsyncRead + AsyncWrite + Unpin),
) -> io::Result<Option<Reply>> {
    let reply = receive(pipe).await?;
    if matches!(
        reply.as_ref().and_then(|r| r.evt.as_deref()),
        Some("READY" | "CURRENT_USER_UPDATE")
    ) {
        return Err(io::ErrorKind::ConnectionAborted.into());
    }
    Ok(reply)
}

async fn publish(
    pipe: &mut (impl AsyncRead + AsyncWrite + Unpin),
    activity: Option<&Value>,
) -> io::Result<()> {
    let nonce = getrandom::u64()
        .map_err(|_| io::ErrorKind::Other)?
        .to_string();
    let command = json!({"cmd":"SET_ACTIVITY", "args":{"pid":std::process::id(),"activity":activity}, "nonce":nonce});
    write(pipe, 1, &serde_json::to_vec(&command)?).await?;
    loop {
        if let Some(reply) = receive_connected(pipe).await?
            && reply.nonce.as_deref() == Some(&nonce)
            && reply.cmd.as_deref() == Some("SET_ACTIVITY")
        {
            return Ok(());
        }
    }
}

#[cfg(not(test))]
fn endpoint(index: u8) -> String {
    format!(r"\\?\pipe\discord-ipc-{index}")
}

#[cfg(test)]
fn endpoint(index: u8) -> String {
    static TEST_ID: std::sync::LazyLock<u64> =
        std::sync::LazyLock::new(|| getrandom::u64().unwrap());
    format!(r"\\.\pipe\sealify-discord-{}-{index}", *TEST_ID)
}

async fn connect(app_id: &str, expected: Option<&str>) -> io::Result<(NamedPipeClient, Account)> {
    let deadline = tokio::time::Instant::now() + RPC_TIMEOUT;
    let mut failure = io::ErrorKind::NotConnected;
    for index in 0..10 {
        let Ok(mut pipe) = ClientOptions::new().open(endpoint(index)) else {
            continue;
        };
        match tokio::time::timeout_at(deadline, handshake(&mut pipe, app_id, expected)).await? {
            Ok(user) => return Ok((pipe, user)),
            Err(error) if failure != io::ErrorKind::PermissionDenied => failure = error.kind(),
            Err(_) => {}
        }
    }
    Err(failure.into())
}

async fn session(
    pipe: &mut NamedPipeClient,
    app_id: &str,
    changes: &mut watch::Receiver<Option<Value>>,
    status: &watch::Sender<Status>,
) -> io::Result<()> {
    let mut pipe = BufReader::new(pipe);
    let mut published = false;
    loop {
        let mut activity = changes.borrow_and_update().clone();
        if activity
            .as_ref()
            .is_some_and(|card| application_for(card) != app_id)
        {
            if published {
                let _ = timeout(RPC_TIMEOUT, publish(&mut pipe, None)).await;
            }
            return Ok(());
        }
        let result = timeout(RPC_TIMEOUT, publish(&mut pipe, activity.as_ref())).await?;
        if let Err(error) = result {
            let Some(fields) = activity.as_mut().and_then(Value::as_object_mut) else {
                return Err(error);
            };
            if error.kind() != io::ErrorKind::InvalidInput {
                return Err(error);
            }
            match changes.has_changed() {
                Ok(true) => continue,
                Err(_) => return Ok(()),
                Ok(false) => {}
            }
            fields.remove("assets");
            fields.remove("details_url");
            fields.remove("status_display_type");
            timeout(RPC_TIMEOUT, publish(&mut pipe, activity.as_ref())).await??;
        }
        if activity.is_none() {
            return Ok(());
        }
        published = true;
        status.send_replace(Status::Connected);
        loop {
            match select(Box::pin(pipe.fill_buf()), Box::pin(changes.changed())).await {
                Either::Right((result, _)) => {
                    if result.is_err() {
                        return Ok(());
                    }
                    break;
                }
                Either::Left((result, _)) => {
                    if result?.is_empty() {
                        return Err(io::ErrorKind::UnexpectedEof.into());
                    }
                }
            };
            timeout(RPC_TIMEOUT, receive_connected(&mut pipe)).await??;
        }
    }
}

async fn run(
    user_id: String,
    mut changes: watch::Receiver<Option<Value>>,
    status: watch::Sender<Status>,
) {
    loop {
        let app_id = changes.borrow_and_update().as_ref().map(application_for);
        let Some(app_id) = app_id else {
            status.send_replace(Status::Idle);
            if changes.changed().await.is_err() {
                return;
            }
            continue;
        };
        status.send_replace(Status::Waiting);
        let result = match connect(app_id, Some(&user_id)).await {
            Ok((mut pipe, _)) => session(&mut pipe, app_id, &mut changes, &status).await,
            Err(error) => Err(error),
        };
        if changes.has_changed().is_err() {
            return;
        }
        if let Err(error) = result {
            status.send_replace(match error.kind() {
                io::ErrorKind::InvalidInput => Status::Rejected,
                io::ErrorKind::PermissionDenied => Status::Mismatch,
                _ => Status::Waiting,
            });
            let delay = Duration::from_secs(if error.kind() == io::ErrorKind::InvalidInput {
                30
            } else {
                4
            });
            if matches!(timeout(delay, changes.changed()).await, Ok(Err(_))) {
                return;
            }
        }
    }
}

#[cfg(test)]
pub(super) mod tests;
