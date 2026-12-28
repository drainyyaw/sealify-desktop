use std::{ffi::OsString, io, os::windows::ffi::OsStrExt, path::Path};
use tauri::{State, WebviewWindow};
use winreg::{
    RegKey,
    enums::{HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE},
};

const NAME: &str = "Sealify";
const READ_ERROR: &str = "Не удалось проверить автозапуск Sealify.";
const WRITE_ERROR: &str = "Не удалось изменить автозапуск Sealify.";

pub struct Registration(String);

impl Default for Registration {
    fn default() -> Self {
        #[cfg(not(test))]
        let key = r"Software\Microsoft\Windows\CurrentVersion\Run".to_owned();
        #[cfg(test)]
        let key = format!(r"Software\SealifyLoginTest-{:x}", getrandom::u64().unwrap());
        Self(key)
    }
}

#[cfg(test)]
impl Drop for Registration {
    fn drop(&mut self) {
        let _ = RegKey::predef(HKEY_CURRENT_USER).delete_subkey(&self.0);
    }
}

#[derive(Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Disabled,
    Enabled,
    Other,
}

impl Registration {
    fn status(&self, command: &OsString) -> Result<Status, &'static str> {
        let value = RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey_with_flags(&self.0, KEY_QUERY_VALUE)
            .and_then(|key| key.get_value::<OsString, _>(NAME));
        match value {
            Ok(saved) if &saved == command => Ok(Status::Enabled),
            Ok(_) => Ok(Status::Other),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Status::Disabled),
            Err(_) => Err(READ_ERROR),
        }
    }

    fn apply(&self, exe: &Path, enabled: Option<bool>) -> Result<Status, &'static str> {
        let mut command = OsString::from("\"");
        command.push(exe);
        command.push("\"");
        let current = self.status(&command)?;
        let user = RegKey::predef(HKEY_CURRENT_USER);
        match enabled {
            Some(true) if current != Status::Enabled => {
                if command.encode_wide().count() > 260 {
                    return Err("Слишком длинный путь к Sealify для автозапуска Windows.");
                }
                user.create_subkey_with_flags(&self.0, KEY_SET_VALUE)
                    .and_then(|(key, _)| key.set_value(NAME, &command))
                    .map_err(|_| WRITE_ERROR)?;
            }
            Some(false) if current == Status::Enabled => {
                user.open_subkey_with_flags(&self.0, KEY_SET_VALUE)
                    .and_then(|key| key.delete_value(NAME))
                    .map_err(|_| WRITE_ERROR)?;
            }
            _ => return Ok(current),
        }
        self.status(&command)
    }
}

#[tauri::command]
pub fn windows_autostart(
    window: WebviewWindow,
    registration: State<'_, Registration>,
    enabled: Option<bool>,
) -> Result<Status, &'static str> {
    if window.label() != "main" {
        return Err(READ_ERROR);
    }
    let exe = std::env::current_exe().map_err(|_| READ_ERROR)?;
    registration.apply(&exe, enabled)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disabled_until_enabled_and_only_removes_this_copy() {
        let registration = Registration::default();
        let user = RegKey::predef(HKEY_CURRENT_USER);
        let exe = Path::new(r"C:\Музыка и плееры\Sealify.exe");
        let portable = Path::new(r"D:\Portable\Sealify-0.12.9.exe");
        assert_eq!(registration.apply(exe, None), Ok(Status::Disabled));
        assert_eq!(registration.apply(exe, Some(false)), Ok(Status::Disabled));
        assert!(user.open_subkey(&registration.0).is_err());
        assert_eq!(registration.apply(exe, Some(true)), Ok(Status::Enabled));
        let key = user.open_subkey(&registration.0).unwrap();
        let value: String = key.get_value(NAME).unwrap();
        assert_eq!(value, r#""C:\Музыка и плееры\Sealify.exe""#);
        assert_eq!(registration.apply(portable, None), Ok(Status::Other));
        assert_eq!(registration.apply(portable, Some(false)), Ok(Status::Other));
        assert_eq!(registration.apply(exe, None), Ok(Status::Enabled));
        assert_eq!(
            registration.apply(portable, Some(true)),
            Ok(Status::Enabled)
        );
        assert_eq!(
            registration.apply(portable, Some(false)),
            Ok(Status::Disabled)
        );
        assert_eq!(registration.apply(portable, None), Ok(Status::Disabled));
    }

    #[test]
    fn overlong_command_is_not_registered() {
        let registration = Registration::default();
        let path = format!(r"C:\{}\Sealify.exe", "я".repeat(250));
        assert!(registration.apply(Path::new(&path), Some(true)).is_err());
        assert_eq!(
            registration.apply(Path::new(&path), None),
            Ok(Status::Disabled)
        );
    }
}
