use serde::{Deserialize, Serialize};
use std::ptr::null;
use tauri::WebviewWindow;
use windows_sys::Win32::{
    System::LibraryLoader::GetModuleHandleW,
    UI::WindowsAndMessaging::{
        ICON_BIG, ICON_SMALL, LoadIconW, SendMessageW, WM_GETICON, WM_SETICON,
    },
};

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
#[repr(u16)]
pub enum Logo {
    #[serde(alias = "pirate_inverse")]
    Pirate = 32521,
    #[serde(alias = "sakura_inverse")]
    Sakura = 32525,
    #[serde(alias = "rasta_inverse")]
    Rasta = 32529,
    #[serde(alias = "sleepy_inverse")]
    Sleepy = 32532,
    Crown = 32537,
    Devil = 32538,
    Jester = 32539,
    #[default]
    #[serde(other)]
    Classic = 32530,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default)]
pub struct Logos {
    pub taskbar: Logo,
}

impl Logo {
    pub fn asset(self) -> &'static str {
        match self {
            Self::Classic => "sealify",
            Self::Sakura => "sealify_sakura",
            Self::Pirate => "sealify_pirate",
            Self::Rasta => "sealify_rasta",
            Self::Sleepy => "sealify_sleepy",
            Self::Crown => "sealify_crown",
            Self::Devil => "sealify_devil",
            Self::Jester => "sealify_jester",
        }
    }

    pub fn apply(self, window: &WebviewWindow) -> Result<(), &'static str> {
        const ERROR: &str = "Не удалось обновить значок на панели задач.";
        let hwnd = window.hwnd().map_err(|_| ERROR)?.0;
        // SAFETY: the ID selects an embedded group in our own executable.
        // LoadIconW returns a shared OS-owned handle. The previous icons may
        // belong to Tao; neither they nor the shared handles are ours to free.
        unsafe {
            let module = GetModuleHandleW(null());
            if module.is_null() {
                return Err(ERROR);
            }
            let icon = LoadIconW(module, self as u16 as usize as *const u16);
            if icon.is_null() {
                return Err(ERROR);
            }
            for size in [ICON_BIG, ICON_SMALL] {
                if SendMessageW(hwnd, WM_GETICON, size as usize, 0) != icon as isize {
                    SendMessageW(hwnd, WM_SETICON, size as usize, icon as isize);
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_preview_has_a_distinct_native_resource_and_discord_image() {
        let catalog: serde_json::Value =
            serde_json::from_str(include_str!("../../src/Logos.json")).unwrap();
        let mut assets = std::collections::HashSet::new();
        let mut resources = std::collections::HashSet::new();
        for (name, entry) in catalog.as_object().unwrap() {
            let logo: Logo = serde_json::from_value(name.clone().into()).unwrap();
            assert_eq!(entry["resource"], logo as u16);
            assert!(resources.insert(logo as u16));
            assert_eq!(serde_json::to_value(logo).unwrap(), *name);
            assert!(assets.insert(logo.asset()));
            if logo == Logo::Classic {
                assert_eq!(logo.asset(), "sealify");
            } else {
                assert_eq!(logo.asset(), format!("sealify_{name}"));
            }
            // SAFETY: load only our own shared icon resources.
            let icon = unsafe { LoadIconW(GetModuleHandleW(null()), logo as u16 as usize as _) };
            assert!(!icon.is_null(), "{name}");
        }
        assert_eq!(assets.len(), 8);
        assert_ne!(Logo::Classic as u16, 32512);
    }

    #[test]
    fn old_preferences_keep_the_taskbar_character_and_discard_discord_overrides() {
        for (old, name) in [
            ("inverse", "classic"),
            ("sakura_inverse", "sakura"),
            ("pirate_inverse", "pirate"),
            ("rasta_inverse", "rasta"),
            ("sleepy_inverse", "sleepy"),
        ] {
            let saved: Logos =
                serde_json::from_value(serde_json::json!({"taskbar":old,"discord":null})).unwrap();
            assert_eq!(
                serde_json::to_value(saved).unwrap(),
                serde_json::json!({"taskbar":name})
            );
            let separate: Logos = serde_json::from_value(
                serde_json::json!({"taskbar":"pirate_inverse","discord":old}),
            )
            .unwrap();
            assert_eq!(separate.taskbar, Logo::Pirate);
            assert_eq!(
                serde_json::to_value(separate).unwrap(),
                serde_json::json!({"taskbar":"pirate"})
            );
        }
    }

    #[test]
    fn removed_designs_restore_the_classic_seal() {
        let old: Logos = serde_json::from_str(r#"{"taskbar":"sword","discord":"vinyl"}"#).unwrap();
        assert_eq!(old.taskbar, Logo::Classic);
        for retired in ["apricot", "mint", "violet", "rose", "ocean"] {
            let saved: Logos = serde_json::from_value(
                serde_json::json!({"taskbar":retired,"discord":"sleepy_inverse"}),
            )
            .unwrap();
            assert_eq!(saved.taskbar, Logo::Classic);
        }
        let separate: Logos =
            serde_json::from_str(r#"{"taskbar":"crown","discord":"vinyl"}"#).unwrap();
        assert_eq!(separate.taskbar, Logo::Crown);
    }
}
