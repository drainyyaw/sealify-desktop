mod release;

use crate::storage;
use release::{Asset, RELEASES};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{self, Read, Write},
    os::windows::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    process::Command,
    sync::Mutex,
    time::Duration,
};
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};
use tempfile::TempPath;
use winreg::{
    RegKey,
    enums::{HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_WOW64_64KEY},
};

const VERSION: &str = env!("CARGO_PKG_VERSION");
const ERROR_CHECK: &str = "Не удалось проверить обновления на GitHub. Попробуйте позже.";
const ERROR_VERIFY: &str =
    "Не удалось подтвердить подпись или целостность обновления. Установка отменена.";
const ERROR_DOWNLOAD: &str =
    "Не удалось скачать обновление. Проверьте подключение и свободное место.";
const ERROR_WRITE: &str = "Не удалось сохранить настройку автообновления.";
const ERROR_INSTALL: &str =
    "Не удалось установить обновление. Закройте другие копии Sealify и попробуйте снова.";
type Result<T> = std::result::Result<T, &'static str>;

#[derive(Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    revision: u64,
    current: &'static str,
    automatic: bool,
    checked: bool,
    checking: bool,
    available: Option<String>,
    progress: Option<u8>,
    ready: bool,
    error: Option<&'static str>,
}

struct Package {
    _lock: File,
    path: TempPath,
}

struct Updates {
    folder: PathBuf,
    attempt: Option<PathBuf>,
    status: Status,
    download: Option<tauri::async_runtime::JoinHandle<()>>,
    generation: u64,
    package: Option<Package>,
    restart: bool,
}

fn hex(bytes: impl IntoIterator<Item = u8>) -> String {
    use std::fmt::Write;
    let mut digest = String::with_capacity(64);
    for byte in bytes {
        write!(&mut digest, "{byte:02X}").unwrap();
    }
    digest
}

fn attempt_path(folder: &Path, exe: &Path) -> PathBuf {
    let name = dunce::simplified(exe).to_string_lossy().to_lowercase();
    folder.join(format!("attempt-{}.txt", hex(Sha256::digest(name))))
}

fn automatic(folder: &Path) -> bool {
    match fs::read(folder.join("automatic.json")) {
        Ok(bytes) => bytes == b"true",
        Err(e) => e.kind() == io::ErrorKind::NotFound,
    }
}

fn needs_models(lyrics: &str) -> bool {
    let Ok(key) = RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags(
        r"Software\Microsoft\Windows\CurrentVersion\Uninstall\app.sealify.desktop",
        KEY_QUERY_VALUE | KEY_WOW64_64KEY,
    ) else {
        return false;
    };
    let Ok(folder) = key.get_value::<std::ffi::OsString, _>("InstallLocation") else {
        return false;
    };
    let installed = PathBuf::from(folder).join("Sealify.exe");
    std::env::current_exe().is_ok_and(|exe| {
        dunce::simplified(&exe).to_string_lossy().to_lowercase()
            == dunce::simplified(&installed)
                .to_string_lossy()
                .to_lowercase()
    }) && key.get_value::<u32, _>("LyricsSync").ok() == Some(1)
        && key.get_value::<String, _>("LyricsHash").as_deref().ok() != Some(lyrics)
}

fn open_verified(path: &Path, asset: &Asset) -> Result<File> {
    use windows_sys::Win32::Storage::FileSystem::FILE_SHARE_READ;
    let mut file = File::options()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .open(path)
        .map_err(|_| ERROR_DOWNLOAD)?;
    if file.metadata().map_err(|_| ERROR_DOWNLOAD)?.len() != asset.size {
        return Err(ERROR_VERIFY);
    }
    let mut hash = Sha256::new();
    let mut buf = [0; 64 * 1024];
    loop {
        let len = file.read(&mut buf).map_err(|_| ERROR_DOWNLOAD)?;
        if len == 0 {
            break;
        }
        hash.update(&buf[..len]);
    }
    if !hex(hash.finalize()).eq_ignore_ascii_case(&asset.sha256) {
        return Err(ERROR_VERIFY);
    }
    Ok(file)
}

async fn fetch(folder: PathBuf, version: String, progress: impl Fn(u8)) -> Result<Package> {
    let client = release::client()?;
    download(
        &client,
        release::TAGS,
        RELEASES,
        &folder,
        &version,
        progress,
    )
    .await
}

async fn download(
    client: &reqwest::Client,
    tags: &str,
    releases: &str,
    folder: &Path,
    version: &str,
    progress: impl Fn(u8),
) -> Result<Package> {
    let manifest = release::manifest(client, tags, version).await?;
    let (name, asset) = if needs_models(&manifest.lyrics) {
        ("SealifySetup.exe", manifest.setup)
    } else {
        ("SealifyUpdate.exe", manifest.player)
    };
    let mut response = client
        .get(format!("{releases}/download/v{version}/{name}"))
        .timeout(Duration::from_secs(1800))
        .send()
        .await
        .map_err(|_| ERROR_DOWNLOAD)?;
    if response.status() != reqwest::StatusCode::OK
        || response.content_length().is_some_and(|n| n != asset.size)
    {
        return Err(ERROR_DOWNLOAD);
    }
    fs::create_dir_all(folder).map_err(|_| ERROR_DOWNLOAD)?;
    let mut file = tempfile::Builder::new()
        .prefix("Sealify-")
        .suffix(".exe")
        .tempfile_in(folder)
        .map_err(|_| ERROR_DOWNLOAD)?;
    let mut received = 0u64;
    let mut percent = 0;
    while let Some(chunk) = response.chunk().await.map_err(|_| ERROR_DOWNLOAD)? {
        received += chunk.len() as u64;
        if received > asset.size {
            return Err(ERROR_VERIFY);
        }
        file.write_all(&chunk).map_err(|_| ERROR_DOWNLOAD)?;
        let value = (received * 100 / asset.size) as u8;
        if value != percent {
            percent = value;
            progress(value);
        }
    }
    let path = file.into_temp_path();
    tauri::async_runtime::spawn_blocking(move || {
        let lock = open_verified(&path, &asset)?;
        Ok(Package { _lock: lock, path })
    })
    .await
    .map_err(|_| ERROR_VERIFY)?
}

impl Updates {
    fn new(folder: PathBuf) -> Self {
        let attempt = std::env::current_exe()
            .ok()
            .map(|exe| attempt_path(&folder, &exe));
        if let Some(path) = &attempt
            && let Ok(value) = fs::read_to_string(path)
            && release::version(&value) <= release::version(VERSION)
        {
            let _ = storage::forget(path);
        }
        let status = Status {
            current: VERSION,
            automatic: automatic(&folder),
            ..Default::default()
        };
        Self {
            folder,
            attempt,
            status,
            download: None,
            generation: 0,
            package: None,
            restart: false,
        }
    }

    fn notify(&mut self, app: &AppHandle) {
        self.status.revision += 1;
        let _ = app.emit_to("main", "sealify-update", &self.status);
    }

    fn set_automatic(&mut self, enabled: bool) -> Result<()> {
        let value: &[u8] = if enabled { b"true" } else { b"false" };
        storage::write(&self.folder.join("automatic.json"), value).map_err(|_| ERROR_WRITE)?;
        self.status.automatic = enabled;
        if !enabled {
            self.cancel_download();
            self.restart = false;
        }
        Ok(())
    }

    fn cancel_download(&mut self) {
        self.generation += 1;
        if let Some(task) = self.download.take() {
            task.abort();
        }
        self.status.progress = None;
    }

    fn allow_download(&mut self, version: &str, manual: bool) -> bool {
        if self.status.checking || self.download.is_some() || self.package.is_some() {
            return false;
        }
        if manual {
            return true;
        }
        if !self.status.automatic || !automatic(&self.folder) {
            return false;
        }
        if self
            .attempt
            .as_ref()
            .is_some_and(|path| fs::read_to_string(path).is_ok_and(|s| s == version))
        {
            self.status.error = Some(ERROR_INSTALL);
            return false;
        }
        true
    }

    fn start_download(&mut self, app: AppHandle, manual: bool) {
        let Some(version) = self.status.available.clone() else {
            return;
        };
        if !self.allow_download(&version, manual) {
            return;
        }
        if cfg!(debug_assertions) {
            self.status.error = Some("Для установки обновлений нужна релизная сборка Sealify.");
            return;
        }
        self.status.error = None;
        self.status.progress = Some(0);
        let folder = self.folder.clone();
        let id = self.generation;
        self.download = Some(tauri::async_runtime::spawn(async move {
            let state = app.state::<Mutex<Updates>>();
            let result = fetch(folder, version, |percent| {
                if let Ok(mut updates) = state.lock()
                    && updates.generation == id
                {
                    updates.status.progress = Some(percent);
                    updates.notify(&app);
                }
            })
            .await;
            if let Ok(mut updates) = state.lock()
                && updates.generation == id
            {
                updates.download = None;
                updates.status.progress = None;
                match result {
                    Ok(package) => {
                        updates.status.ready = true;
                        updates.package = Some(package);
                    }
                    Err(error) => updates.status.error = Some(error),
                }
                updates.notify(&app);
            }
        }));
    }

    fn check(&mut self, app: AppHandle) {
        if self.status.checking || self.download.is_some() || self.restart {
            return;
        }
        self.status.checking = true;
        self.status.error = None;
        tauri::async_runtime::spawn(async move {
            let response = release::latest().await;
            let state = app.state::<Mutex<Updates>>();
            if let Ok(mut updates) = state.lock() {
                updates.status.checking = false;
                match response {
                    Ok(version) => {
                        updates.status.checked = true;
                        if updates.status.available != version {
                            updates.package = None;
                            updates.status.ready = false;
                            updates.status.available = version;
                        }
                        updates.start_download(app.clone(), false);
                    }
                    Err(error) => updates.status.error = Some(error),
                }
                updates.notify(&app);
            }
        });
    }

    fn should_install(&self) -> bool {
        self.status.ready && (self.restart || (self.status.automatic && automatic(&self.folder)))
    }
}

pub fn setup(app: &tauri::App) {
    let Ok(profile) = app.path().app_local_data_dir() else {
        return;
    };
    let folder = profile.join("Updates");
    if let Ok(entries) = fs::read_dir(&folder) {
        for entry in entries.flatten() {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if name.starts_with("Sealify-")
                && name.ends_with(".exe")
                && entry.file_type().is_ok_and(|t| t.is_file())
            {
                let _ = fs::remove_file(entry.path());
            }
        }
    }
    app.manage(Mutex::new(Updates::new(folder)));
    if cfg!(test) {
        return;
    }
    let handle = app.handle().clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_secs(15)).await;
        loop {
            if let Ok(mut updates) = handle.state::<Mutex<Updates>>().lock() {
                updates.check(handle.clone());
                updates.notify(&handle);
            }
            tokio::time::sleep(Duration::from_secs(6 * 3600)).await;
        }
    });
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Action {
    Status,
    Check,
    Enable,
    Disable,
    Download,
    Restart,
    Release,
}

#[tauri::command]
pub fn updates(window: WebviewWindow, action: Action) -> Result<Status> {
    let app = window.app_handle();
    let state = app.try_state::<Mutex<Updates>>().ok_or(ERROR_WRITE)?;
    let mut updates = state.lock().map_err(|_| ERROR_WRITE)?;
    match action {
        Action::Status => return Ok(updates.status.clone()),
        Action::Check => updates.check(app.clone()),
        Action::Enable => {
            updates.set_automatic(true)?;
            if updates.status.available.is_some() {
                updates.start_download(app.clone(), false);
            } else {
                updates.check(app.clone());
            }
        }
        Action::Disable => updates.set_automatic(false)?,
        Action::Download => updates.start_download(app.clone(), true),
        Action::Restart => {
            if !updates.status.ready || updates.status.checking {
                return Err(ERROR_INSTALL);
            }
            updates.restart = true;
            drop(updates);
            if window.close().is_err() {
                state.lock().map_err(|_| ERROR_INSTALL)?.restart = false;
                return Err(ERROR_INSTALL);
            }
            return Ok(state.lock().map_err(|_| ERROR_INSTALL)?.status.clone());
        }
        Action::Release => {
            let version = updates.status.available.as_ref().ok_or(ERROR_CHECK)?;
            crate::account::open(&window, &format!("{RELEASES}/tag/v{version}"))?;
        }
    }
    updates.notify(app);
    Ok(updates.status.clone())
}

pub fn on_exit(app: &AppHandle) {
    let Some(state) = app.try_state::<Mutex<Updates>>() else {
        return;
    };
    let Ok(mut updates) = state.lock() else {
        return;
    };
    updates.cancel_download();
    let Some(package) = updates.package.take() else {
        return;
    };
    if !updates.should_install() {
        return;
    }
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    if let (Some(attempt), Some(version)) = (&updates.attempt, &updates.status.available) {
        let _ = storage::write(attempt, version.as_bytes());
    }
    let mode = if updates.restart { "restart" } else { "close" };
    if Command::new(package.path.as_os_str())
        .current_dir(&updates.folder)
        .arg("--update")
        .arg(std::process::id().to_string())
        .arg(dunce::simplified(&exe))
        .arg(VERSION)
        .arg(mode)
        .spawn()
        .is_ok()
    {
        let _ = package.path.keep();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opting_out_preserves_badge_and_requires_explicit_restart() {
        let folder = tempfile::tempdir().unwrap();
        let mut updates = Updates::new(folder.path().into());
        assert!(updates.status.automatic);
        updates.status.available = Some("1.0.0".into());
        updates.status.progress = Some(28);
        updates.set_automatic(false).unwrap();
        assert!(!updates.allow_download("1.0.0", false));
        assert!(updates.allow_download("1.0.0", true));
        assert_eq!(updates.status.available.as_deref(), Some("1.0.0"));
        assert_eq!(updates.status.progress, None);
        assert!(!Updates::new(folder.path().into()).status.automatic);
        updates.status.ready = true;
        assert!(!updates.should_install());
        updates.restart = true;
        assert!(updates.should_install());
        updates.set_automatic(false).unwrap();
        assert!(!updates.should_install());
        updates.set_automatic(true).unwrap();
        assert!(updates.should_install());
        storage::write(&folder.path().join("automatic.json"), b"corrupt").unwrap();
        assert!(!updates.should_install());
    }

    #[test]
    fn failed_install_requires_manual_retry_only_for_that_version_and_copy() {
        let folder = tempfile::tempdir().unwrap();
        let mut updates = Updates::new(folder.path().into());
        let attempt = updates.attempt.clone().unwrap();
        assert_ne!(
            attempt,
            attempt_path(folder.path(), Path::new(r"D:\Portable\Sealify.exe"))
        );
        assert!(updates.allow_download("999.1.0", false));
        storage::write(&attempt, b"999.1.0").unwrap();
        let mut updates = Updates::new(folder.path().into());
        assert!(!updates.allow_download("999.1.0", false));
        assert_eq!(updates.status.error, Some(ERROR_INSTALL));
        assert!(updates.allow_download("999.1.0", true));
        assert!(updates.allow_download("999.1.1", false));
        storage::write(&attempt, VERSION.as_bytes()).unwrap();
        let _ = Updates::new(folder.path().into());
        assert!(!attempt.exists());
    }

    #[test]
    #[ignore = "requires a locally signed release"]
    fn download_built_release_from_local_fixture() {
        use std::{
            cell::Cell,
            io::{BufRead, BufReader},
            net::TcpListener,
        };
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/release");
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let server = std::thread::spawn(move || {
            for (url, name) in [
                (
                    format!("/refs/tags/v{VERSION}/Installer/Update.json"),
                    "Update.json",
                ),
                (
                    format!("/releases/download/v{VERSION}/SealifyUpdate.exe"),
                    "SealifyUpdate.exe",
                ),
            ] {
                let (mut socket, _) = listener.accept().unwrap();
                socket
                    .set_read_timeout(Some(Duration::from_secs(5)))
                    .unwrap();
                let mut request = BufReader::new(&socket).lines();
                assert_eq!(
                    request.next().unwrap().unwrap(),
                    format!("GET {url} HTTP/1.1")
                );
                for line in request {
                    if line.unwrap().is_empty() {
                        break;
                    }
                }
                let data = fs::read(root.join(name)).unwrap();
                write!(
                    socket,
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    data.len()
                )
                .unwrap();
                socket.write_all(&data).unwrap();
            }
        });
        let folder = tempfile::tempdir().unwrap();
        let percent = Cell::new(0);
        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        let package = tauri::async_runtime::block_on(download(
            &client,
            &format!("{base}/refs/tags"),
            &format!("{base}/releases"),
            folder.path(),
            VERSION,
            |n| assert!(percent.replace(n) < n),
        ))
        .unwrap();
        server.join().unwrap();
        assert_eq!(percent.get(), 100);
        assert!(package.path.is_file());
        drop(package);
        assert_eq!(folder.path().read_dir().unwrap().count(), 0);
    }

    #[test]
    fn reject_truncated_or_changed_package_and_hold_verified_file() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("sample.exe");
        let asset = Asset {
            size: 3,
            sha256: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad".into(),
        };
        for bad in [b"ab".as_slice(), b"abcx", b"abd"] {
            fs::write(&file, bad).unwrap();
            assert!(open_verified(&file, &asset).is_err());
        }
        fs::write(&file, b"abc").unwrap();
        let lock = open_verified(&file, &asset).unwrap();
        assert!(fs::write(&file, b"def").is_err());
        assert!(fs::remove_file(&file).is_err());
        drop(lock);
        fs::remove_file(file).unwrap();
    }
}
