use crate::{discord::Discord, logos::Logos, storage};
use sealify_core::{Equalizer, Player};
use serde::{Deserialize, Serialize};
use std::{fs, io, path::Path, sync::Mutex};
use tauri::{Manager, State, WebviewWindow};

const READ_ERROR: &str = "Не удалось прочитать настройки плеера.";
const WRITE_ERROR: &str = "Не удалось сохранить настройки плеера.";

#[derive(Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "lowercase")]
enum Tone {
    Dark,
    #[default]
    #[serde(other)]
    Milk,
}

#[derive(Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "lowercase")]
enum CoverAccent {
    Palette,
    Artwork,
    Material,
    #[default]
    #[serde(other)]
    Off,
}

impl CoverAccent {
    fn is_off(&self) -> bool {
        *self == Self::Off
    }
}

#[derive(Debug, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
struct MaterialSettings {
    saturation: i32,
    background_strength: i32,
    transition_ms: i32,
    tint_glass: bool,
    tint_notifications: bool,
    tint_waveform: bool,
}

impl Default for MaterialSettings {
    fn default() -> Self {
        Self {
            saturation: 100,
            background_strength: 60,
            transition_ms: 600,
            tint_glass: true,
            tint_notifications: true,
            tint_waveform: true,
        }
    }
}

impl MaterialSettings {
    fn valid(&self) -> bool {
        (0..=150).contains(&self.saturation)
            && (0..=100).contains(&self.background_strength)
            && (0..=2000).contains(&self.transition_ms)
    }
}

#[derive(Debug, Deserialize, Serialize, PartialEq)]
#[serde(default)]
struct Glass {
    enabled: bool,
    tone: Tone,
    #[serde(rename = "coverBackground")]
    cover_background: bool,
    #[serde(rename = "coverAccent", skip_serializing_if = "CoverAccent::is_off")]
    cover_accent: CoverAccent,
    #[serde(skip_serializing_if = "Option::is_none")]
    material: Option<MaterialSettings>,
    transparency: u8,
    blur: u8,
    shine: u8,
    radius: u8,
}

impl Default for Glass {
    fn default() -> Self {
        Self {
            enabled: true,
            tone: Tone::Milk,
            cover_background: false,
            cover_accent: CoverAccent::Off,
            material: None,
            transparency: 3,
            blur: 0,
            shine: 34,
            radius: 28,
        }
    }
}

impl Glass {
    fn valid(&self) -> bool {
        self.transparency <= 60
            && self.blur <= 36
            && self.shine <= 100
            && self.radius <= 28
            && self.material.as_ref().is_none_or(MaterialSettings::valid)
    }
}

#[derive(Debug, Deserialize, Serialize, PartialEq)]
struct AnimationSpeed(i32);

impl Default for AnimationSpeed {
    fn default() -> Self {
        Self(100)
    }
}

impl AnimationSpeed {
    fn valid(&self) -> bool {
        (0..=200).contains(&self.0) && self.0 % 25 == 0
    }
}

#[derive(Debug, Deserialize, Serialize, PartialEq)]
struct SleeveIntensity(i32);

impl Default for SleeveIntensity {
    fn default() -> Self {
        Self(100)
    }
}

impl SleeveIntensity {
    fn valid(&self) -> bool {
        (0..=100).contains(&self.0) && self.0 % 5 == 0
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "lowercase")]
enum Source {
    Soundcloud,
    Spotify,
    Vk,
    Yandex,
    Ytmusic,
    Deezer,
    Apple,
    Hearthis,
    Archive,
    Ccmixter,
    Openverse,
    Audius,
    Jamendo,
    #[default]
    #[serde(other)]
    All,
}

impl Source {
    fn is_default(&self) -> bool {
        *self == Self::All
    }
}

#[derive(Debug, Deserialize, Serialize, PartialEq)]
struct NoticeLayout {
    wave: String,
    buttons: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    order: Option<[String; 4]>,
}

impl NoticeLayout {
    fn valid(&self) -> bool {
        matches!(
            self.wave.as_str(),
            "controls" | "top" | "bottom" | "cover" | "inline"
        ) && matches!(self.buttons.as_str(), "right" | "middle" | "under")
            && self.order.as_ref().is_none_or(|order| {
                ["art", "text", "keys", "wave"]
                    .iter()
                    .all(|part| order.iter().any(|item| item == part))
            })
    }
}

#[derive(Debug, Deserialize, Serialize, PartialEq)]
#[serde(default)]
struct TrackNotice {
    mode: String,
    scale: i32,
    position: crate::notice::Position,
    #[serde(rename = "coverAccent", skip_serializing_if = "CoverAccent::is_off")]
    cover_accent: CoverAccent,
    #[serde(rename = "hideArtist", skip_serializing_if = "std::ops::Not::not")]
    hide_artist: bool,
    #[serde(rename = "hideTime", skip_serializing_if = "std::ops::Not::not")]
    hide_time: bool,
    #[serde(rename = "staticTitle", skip_serializing_if = "std::ops::Not::not")]
    static_title: bool,
    #[serde(rename = "largeKeys", skip_serializing_if = "std::ops::Not::not")]
    large_keys: bool,
    #[serde(rename = "showWave")]
    show_wave: bool,
    look: String,
    vinyl: NoticeLayout,
    poster: NoticeLayout,
    enter: String,
    exit: String,
    wave: String,
    shake: String,
    height: u8,
    strength: u8,
}

impl Default for TrackNotice {
    fn default() -> Self {
        Self {
            mode: "desktop".into(),
            scale: crate::notice::DEFAULT_SCALE,
            position: crate::notice::Position::default(),
            cover_accent: CoverAccent::Off,
            hide_artist: false,
            hide_time: false,
            static_title: false,
            large_keys: false,
            show_wave: true,
            look: "vinyl".into(),
            vinyl: NoticeLayout {
                wave: "controls".into(),
                buttons: "right".into(),
                order: None,
            },
            poster: NoticeLayout {
                wave: "bottom".into(),
                buttons: "under".into(),
                order: None,
            },
            enter: "mist".into(),
            exit: "mist".into(),
            wave: "bars".into(),
            shake: "soft".into(),
            height: 85,
            strength: 75,
        }
    }
}

impl TrackNotice {
    fn migrate(mut self) -> Self {
        if self.cover_accent == CoverAccent::Material {
            self.cover_accent = CoverAccent::Off;
        }
        if matches!(self.mode.as_str(), "auto" | "window") {
            self.mode = "desktop".into();
        }
        if matches!(self.look.as_str(), "pill" | "line" | "remote") {
            self.look = "vinyl".into();
        }
        if !crate::notice::valid_scale(self.scale) {
            self.scale = crate::notice::DEFAULT_SCALE;
        }
        self
    }

    fn valid(&self) -> bool {
        let effects = ["mist", "cascade", "sleeve", "top", "side", "off"];
        matches!(self.mode.as_str(), "always" | "desktop" | "off")
            && self.cover_accent != CoverAccent::Material
            && crate::notice::valid_scale(self.scale)
            && matches!(self.look.as_str(), "vinyl" | "poster")
            && self.vinyl.valid()
            && self.poster.valid()
            && effects.contains(&self.enter.as_str())
            && effects.contains(&self.exit.as_str())
            && matches!(
                self.wave.as_str(),
                "bars" | "thread" | "dots" | "spectrum" | "ribbon" | "pulse"
            )
            && matches!(
                self.shake.as_str(),
                "soft" | "jump" | "swing" | "bass" | "tremor" | "off"
            )
            && (10..=100).contains(&self.height)
            && self.strength <= 150
    }
}

#[derive(Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "lowercase")]
enum Rotation {
    Off,
    Gentle,
    Normal,
    Strong,
}

#[derive(Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
struct ShuffleSettings {
    enabled: bool,
    random_start: bool,
    separate_artists: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    rotation: Option<Rotation>,
}

#[derive(Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "lowercase")]
enum Discovery {
    Balanced,
    Sound,
    Explore,
}

#[derive(Debug, Default, Deserialize, Serialize, PartialEq)]
pub struct Preferences {
    equalizer: Equalizer,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    accent: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    shuffle: Option<ShuffleSettings>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    discovery: Option<Discovery>,
    #[serde(default, rename = "uiScale", skip_serializing_if = "Option::is_none")]
    ui_scale: Option<i32>,
    #[serde(default)]
    glass: Glass,
    #[serde(default, rename = "animationSpeed")]
    animation_speed: AnimationSpeed,
    #[serde(default, rename = "sleeveIntensity")]
    sleeve_intensity: SleeveIntensity,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    notice: Option<TrackNotice>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    screamer: Option<bool>,
    #[serde(default)]
    logos: Logos,
    #[serde(
        default,
        rename = "disableFailover",
        skip_serializing_if = "std::ops::Not::not"
    )]
    disable_failover: bool,
    #[serde(
        default,
        rename = "disableFileMatching",
        skip_serializing_if = "std::ops::Not::not"
    )]
    disable_file_matching: bool,
    #[serde(
        default,
        rename = "disableLyricsSync",
        skip_serializing_if = "std::ops::Not::not"
    )]
    disable_lyrics_sync: bool,
    #[serde(
        default,
        rename = "disableLyricRepeats",
        skip_serializing_if = "std::ops::Not::not"
    )]
    disable_lyric_repeats: bool,
    #[serde(
        default,
        rename = "searchSource",
        skip_serializing_if = "Source::is_default"
    )]
    search_source: Source,
    #[serde(
        default,
        rename = "playbackSource",
        skip_serializing_if = "Source::is_default"
    )]
    playback_source: Source,
    #[serde(default, rename = "vkPlaylists", skip_serializing_if = "Vec::is_empty")]
    vk_playlists: Vec<String>,
}

fn valid_accent(color: &str) -> bool {
    color.len() == 7 && color.starts_with('#') && color[1..].bytes().all(|b| b.is_ascii_hexdigit())
}

fn valid_vk_list(page: &str) -> bool {
    page.starts_with("https://vk.ru/music/playlist/")
        && !page.ends_with('/')
        && crate::catalog::provider(page) == Some(crate::catalog::Provider::Vk)
}

fn load(path: &Path) -> Result<Preferences, &'static str> {
    match path.symlink_metadata() {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Preferences::default()),
        Ok(meta) if meta.is_file() && meta.len() <= 4096 => (),
        _ => return Err(READ_ERROR),
    }
    let mut saved: Preferences =
        serde_json::from_slice(&fs::read(path).map_err(|_| READ_ERROR)?).map_err(|_| READ_ERROR)?;
    if !saved.equalizer.valid() {
        return Err(READ_ERROR);
    }
    saved.glass.material = saved.glass.material.filter(MaterialSettings::valid);
    if !saved.glass.valid() {
        saved.glass = Glass::default();
    }
    saved.ui_scale = saved.ui_scale.filter(|&n| crate::ui_scale::valid(n));
    saved.accent = saved.accent.filter(|color| valid_accent(color));
    if !saved.animation_speed.valid() {
        saved.animation_speed = AnimationSpeed::default();
    }
    if !saved.sleeve_intensity.valid() {
        saved.sleeve_intensity = SleeveIntensity::default();
    }
    saved.notice = saved
        .notice
        .map(TrackNotice::migrate)
        .filter(TrackNotice::valid);
    saved.vk_playlists.retain(|page| valid_vk_list(page));
    saved.vk_playlists.truncate(12);
    Ok(saved)
}

#[tauri::command]
pub fn window_logos(
    window: WebviewWindow,
    discord: State<'_, Discord>,
    logos: Logos,
) -> Result<(), &'static str> {
    if window.label() != "main" {
        return Err(READ_ERROR);
    }
    discord.set_logo(logos.taskbar)?;
    logos.taskbar.apply(&window)
}

#[tauri::command]
pub async fn player_settings(
    window: WebviewWindow,
    player: State<'_, Mutex<Player>>,
    settings: Option<Preferences>,
    preview: Option<bool>,
) -> Result<Preferences, &'static str> {
    if window.label() != "main" {
        return Err(READ_ERROR);
    }
    let path = window
        .path()
        .app_local_data_dir()
        .map_err(|_| READ_ERROR)?
        .join("preferences.json");
    let save = settings.is_some() && preview != Some(true);
    let value = match settings {
        Some(value) => {
            if !value.equalizer.valid()
                || value.accent.as_deref().is_some_and(|s| !valid_accent(s))
                || value.ui_scale.is_some_and(|n| !crate::ui_scale::valid(n))
                || !value.glass.valid()
                || !value.animation_speed.valid()
                || !value.sleeve_intensity.valid()
                || value.notice.as_ref().is_some_and(|notice| !notice.valid())
                || value.vk_playlists.len() > 12
                || value.vk_playlists.iter().any(|page| !valid_vk_list(page))
            {
                return Err("Недопустимые настройки плеера.");
            }
            value
        }
        None => load(&path)?,
    };
    player
        .lock()
        .map_err(|_| "Ошибка плеера")?
        .set_equalizer(value.equalizer);
    if save {
        let bytes = serde_json::to_vec(&value).map_err(|_| WRITE_ERROR)?;
        tauri::async_runtime::spawn_blocking(move || storage::write(&path, &bytes))
            .await
            .map_err(|_| WRITE_ERROR)?
            .map_err(|_| WRITE_ERROR)?;
    }
    Ok(value)
}

#[tauri::command]
pub async fn flow_settings(
    window: WebviewWindow,
    settings: Option<String>,
) -> Result<Option<String>, &'static str> {
    const LIMIT: u64 = 1024 * 1024;
    if window.label() != "main" {
        return Err(READ_ERROR);
    }
    let path = window
        .path()
        .app_local_data_dir()
        .map_err(|_| READ_ERROR)?
        .join("flow.json");
    tauri::async_runtime::spawn_blocking(move || {
        if let Some(json) = settings {
            if json.len() as u64 > LIMIT {
                return Err(WRITE_ERROR);
            }
            let value: serde_json::Value = serde_json::from_str(&json).map_err(|_| WRITE_ERROR)?;
            if !value["options"].is_object()
                || !value["pairs"].as_array().is_some_and(|p| p.len() <= 128)
            {
                return Err(WRITE_ERROR);
            }
            storage::write(&path, json.as_bytes()).map_err(|_| WRITE_ERROR)?;
            Ok(None)
        } else {
            match path.symlink_metadata() {
                Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
                Ok(meta) if meta.is_file() && meta.len() <= LIMIT => {
                    fs::read_to_string(path).map(Some).map_err(|_| READ_ERROR)
                }
                _ => Err(READ_ERROR),
            }
        }
    })
    .await
    .map_err(|_| READ_ERROR)?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn custom_accent_is_optional_and_round_trips_as_rgb() {
        let mut saved = serde_json::to_value(Preferences::default()).unwrap();
        assert!(saved.get("accent").is_none());
        saved["accent"] = "#614bFF".into();
        let prefs: Preferences = serde_json::from_value(saved.clone()).unwrap();
        assert!(valid_accent(prefs.accent.as_deref().unwrap()));
        assert_eq!(serde_json::to_value(prefs).unwrap(), saved);
        for color in ["#XYZ000", "#123", "#12345678", "112233", "red", ""] {
            assert!(!valid_accent(color));
        }
    }

    #[test]
    fn lyrics_sync_is_enabled_for_old_profiles_and_can_be_disabled() {
        let mut saved = serde_json::to_value(Preferences::default()).unwrap();
        assert!(saved.get("disableLyricsSync").is_none());
        let default: Preferences = serde_json::from_value(saved.clone()).unwrap();
        assert!(!default.disable_lyrics_sync);
        assert!(!default.disable_lyric_repeats);
        saved["disableLyricRepeats"] = true.into();
        let repeats: Preferences = serde_json::from_value(saved.clone()).unwrap();
        assert!(repeats.disable_lyric_repeats && !repeats.disable_lyrics_sync);
        saved["disableLyricsSync"] = true.into();
        let restored: Preferences = serde_json::from_value(saved.clone()).unwrap();
        assert!(restored.disable_lyrics_sync);
        assert_eq!(serde_json::to_value(restored).unwrap(), saved);
    }

    #[test]
    fn shuffle_round_trip_preserves_sound_settings() {
        let mut saved = serde_json::to_value(Preferences::default()).unwrap();
        assert!(saved.get("shuffle").is_none());
        assert!(saved.get("discovery").is_none());
        saved["discovery"] = "sound".into();
        saved["shuffle"] =
            serde_json::json!({"enabled":true,"randomStart":false,"separateArtists":true});
        let old: Preferences = serde_json::from_value(saved.clone()).unwrap();
        assert_eq!(serde_json::to_value(old).unwrap(), saved);
        saved["shuffle"]["rotation"] = "strong".into();
        let prefs: Preferences = serde_json::from_value(saved.clone()).unwrap();
        assert_eq!(serde_json::to_value(prefs).unwrap(), saved);
    }

    #[test]
    fn screamer_distinguishes_first_use_from_a_disabled_shortcut() {
        for screamer in [None, Some(true), Some(false)] {
            let value = Preferences {
                screamer,
                ..Default::default()
            };
            let saved = serde_json::to_value(&value).unwrap();
            assert_eq!(saved.get("screamer").is_some(), screamer.is_some());
            assert_eq!(serde_json::from_value::<Preferences>(saved).unwrap(), value);
        }
    }

    #[test]
    fn notice_choices_round_trip_independently() {
        let mut card: TrackNotice = serde_json::from_str(
            r#"{"look":"poster","enter":"cascade","exit":"side","wave":"dots","strength":125}"#,
        )
        .unwrap();
        assert!(card.valid());
        assert_eq!(card.mode, "desktop");
        assert_eq!(card.scale, 125);
        card.scale = 200;
        assert!(card.show_wave);
        assert_eq!(card.cover_accent, CoverAccent::Off);
        assert!(!card.hide_artist && !card.hide_time && !card.static_title && !card.large_keys);
        card.cover_accent = CoverAccent::Palette;
        card.hide_artist = true;
        card.hide_time = true;
        card.static_title = true;
        card.large_keys = true;
        assert_eq!(card.position, crate::notice::Position::TopRight);
        card.mode = "always".into();
        card.position = crate::notice::Position::BottomLeft;
        card.show_wave = false;
        assert!(card.valid());
        assert_eq!(card.poster.buttons, "under");
        assert_eq!(card.vinyl.wave, "controls");
        card.poster.wave = "cover".into();
        card.vinyl.buttons = "middle".into();
        card.vinyl.order = Some(["text", "keys", "wave", "art"].map(String::from));
        card.vinyl.wave = "inline".into();
        assert_eq!(card.exit, "side");
        card.exit = "off".into();
        assert!(card.valid());
        let saved = serde_json::to_vec(&card).unwrap();
        assert_eq!(serde_json::from_slice::<TrackNotice>(&saved).unwrap(), card);
        let wire: serde_json::Value = serde_json::from_slice(&saved).unwrap();
        assert_eq!(wire["coverAccent"], "palette");
        for field in ["hideArtist", "hideTime", "staticTitle", "largeKeys"] {
            assert_eq!(wire[field], true);
        }
        card.vinyl.order = Some(["text", "keys", "art", "art"].map(String::from));
        assert!(!card.valid());
        card.vinyl.order = None;
        assert!(card.valid());
        assert_eq!(card.height, 85);
        assert_eq!(serde_json::to_value(&card).unwrap()["exit"], "off");
        card.enter = "unknown".into();
        assert!(!card.valid());
        card.enter = "mist".into();
        card.strength = 151;
        assert!(!card.valid());
    }

    #[test]
    fn scale_settings_round_trip_and_fall_back_independently() {
        let path =
            std::env::temp_dir().join(format!("sealify-scale-{}.json", getrandom::u64().unwrap()));
        let mut value = Preferences {
            ui_scale: Some(135),
            notice: Some(TrackNotice {
                mode: "off".into(),
                scale: 175,
                ..Default::default()
            }),
            ..Default::default()
        };
        storage::write(&path, &serde_json::to_vec(&value).unwrap()).unwrap();
        assert_eq!(load(&path).unwrap(), value);
        for n in [-1, 74, 99, 151, 500] {
            value.ui_scale = Some(n);
            value.notice.as_mut().unwrap().scale = n;
            assert!(!value.notice.as_ref().unwrap().valid());
            storage::write(&path, &serde_json::to_vec(&value).unwrap()).unwrap();
            let restored = load(&path).unwrap();
            assert_eq!(restored.ui_scale, None);
            let notice = restored.notice.unwrap();
            assert_eq!(notice.mode, "off");
            assert_eq!(notice.scale, 125);
        }
        storage::forget(&path).unwrap();
    }

    #[test]
    fn old_notification_preferences_keep_motion_and_disabled_state() {
        for (look, mode) in [("line", "auto"), ("pill", "window"), ("remote", "off")] {
            let mut card: TrackNotice = serde_json::from_value(serde_json::json!({
                "look":look, "mode":mode, "wave":"ribbon", "exit":"cascade", "strength":120
            }))
            .unwrap();
            card = card.migrate();
            assert!(card.valid());
            assert_eq!(card.mode, if mode == "off" { "off" } else { "desktop" });
            assert_eq!(card.look, "vinyl");
            assert_eq!(card.wave, "ribbon");
            assert_eq!(card.exit, "cascade");
            assert_eq!(card.strength, 120);
            card.poster.wave = "unknown".into();
            assert!(!card.valid());
        }
    }

    #[test]
    fn cover_accent_is_opt_in_and_independent_of_the_saved_color() {
        for mode in ["palette", "artwork", "material", "off", "unknown"] {
            let mut data = serde_json::to_value(Preferences::default()).unwrap();
            data["accent"] = "#317fd5".into();
            data["glass"]["coverAccent"] = mode.into();
            let restored: Preferences = serde_json::from_value(data).unwrap();
            let saved = serde_json::to_value(restored).unwrap();
            assert_eq!(saved["accent"], "#317fd5");
            assert_eq!(saved["glass"]["coverBackground"], false);
            if matches!(mode, "palette" | "artwork" | "material") {
                assert_eq!(saved["glass"]["coverAccent"], mode);
            } else {
                assert!(saved["glass"].get("coverAccent").is_none());
            }
        }
    }

    #[test]
    fn material_controls_round_trip_and_invalid_values_leave_glass_intact() {
        let path = std::env::temp_dir().join(format!(
            "sealify-material-{}.json",
            getrandom::u64().unwrap()
        ));
        let mut data = serde_json::to_value(Preferences::default()).unwrap();
        assert!(data["glass"].get("material").is_none());
        data["glass"]["tone"] = "dark".into();
        data["glass"]["coverBackground"] = true.into();
        data["glass"]["coverAccent"] = "material".into();
        data["glass"]["material"] = serde_json::json!({
            "saturation":150, "backgroundStrength":0, "transitionMs":2000,
            "tintGlass":false, "tintNotifications":true, "tintWaveform":false
        });
        let value: Preferences = serde_json::from_value(data.clone()).unwrap();
        assert!(value.glass.valid());
        assert_eq!(serde_json::to_value(value).unwrap(), data);
        for (name, bad) in [
            ("saturation", 151),
            ("backgroundStrength", -1),
            ("transitionMs", 2001),
        ] {
            let mut invalid = data.clone();
            invalid["glass"]["material"][name] = bad.into();
            let prefs: Preferences = serde_json::from_value(invalid).unwrap();
            assert!(!prefs.glass.valid());
            storage::write(&path, &serde_json::to_vec(&prefs).unwrap()).unwrap();
            let restored = load(&path).unwrap();
            assert_eq!(restored.glass.tone, Tone::Dark);
            assert_eq!(restored.glass.cover_accent, CoverAccent::Material);
            assert!(restored.glass.material.is_none());
        }
        storage::forget(&path).unwrap();
    }

    #[test]
    fn retired_white_tone_keeps_the_other_glass_controls() {
        let glass: Glass =
            serde_json::from_str(r#"{"tone":"white","blur":18,"radius":13}"#).unwrap();
        assert_eq!(glass.tone, Tone::Milk);
        assert!(!glass.cover_background);
        assert_eq!((glass.blur, glass.radius), (18, 13));
        assert_eq!(serde_json::to_value(glass).unwrap()["tone"], "milk");
    }

    #[test]
    fn restores_only_validated_levels_from_old_preferences() {
        let path = std::env::temp_dir().join(format!(
            "sealify-preferences-{:x}.json",
            getrandom::u64().unwrap()
        ));
        let mut settings = load(&path).unwrap();
        assert_eq!(settings, Preferences::default());
        assert_eq!(
            serde_json::to_value(&settings.glass).unwrap(),
            serde_json::json!({"enabled":true,"tone":"milk","coverBackground":false,"transparency":3,"blur":0,"shine":34,"radius":28})
        );
        settings.equalizer = Equalizer {
            enabled: true,
            preamp: -3,
            bands: [5.0, 4.0, 2.0, 0.0, 0.0, -1.0, 0.0, 0.0, 1.0, 2.0],
        };
        let old = serde_json::json!({"accent":"#4376CE", "custom":null,
            "equalizer":{"enabled":true, "preamp":-3, "bands":[5,4,2,0,0,-1,0,0,1,2]}});
        storage::write(&path, &serde_json::to_vec(&old).unwrap()).unwrap();
        settings.accent = Some("#4376CE".into());
        let restored = load(&path).unwrap();
        assert_eq!(restored, settings);
        assert_eq!(
            serde_json::to_value(&restored).unwrap(),
            serde_json::json!({"accent":"#4376CE", "equalizer":settings.equalizer, "glass":Glass::default(), "animationSpeed":100, "sleeveIntensity":100, "logos":{"taskbar":"classic"}})
        );
        settings.glass.radius = 0;
        settings.disable_failover = true;
        settings.search_source = Source::Yandex;
        settings.playback_source = Source::Vk;
        settings
            .vk_playlists
            .push("https://vk.ru/music/playlist/-123_42".into());
        settings.glass.enabled = false;
        settings.glass.tone = Tone::Dark;
        settings.glass.cover_background = true;
        for speed in [0, 25, 125, 200] {
            settings.animation_speed = AnimationSpeed(speed);
            storage::write(&path, &serde_json::to_vec(&settings).unwrap()).unwrap();
            assert_eq!(load(&path).unwrap(), settings);
        }
        for intensity in [0, 5, 25, 95, 100] {
            settings.sleeve_intensity = SleeveIntensity(intensity);
            storage::write(&path, &serde_json::to_vec(&settings).unwrap()).unwrap();
            assert_eq!(load(&path).unwrap(), settings);
        }
        for invalid in [-5, 1, 105] {
            settings.sleeve_intensity = SleeveIntensity(invalid);
            storage::write(&path, &serde_json::to_vec(&settings).unwrap()).unwrap();
            settings.sleeve_intensity = SleeveIntensity::default();
            assert_eq!(load(&path).unwrap(), settings);
        }
        for invalid in [-25, 1, 225] {
            settings.animation_speed = AnimationSpeed(invalid);
            storage::write(&path, &serde_json::to_vec(&settings).unwrap()).unwrap();
            settings.animation_speed = AnimationSpeed::default();
            assert_eq!(load(&path).unwrap(), settings);
        }
        settings.glass.blur = 255;
        settings.disable_failover = false;
        settings.search_source = Source::All;
        settings.playback_source = Source::All;
        settings.vk_playlists.clear();
        storage::write(&path, &serde_json::to_vec(&settings).unwrap()).unwrap();
        assert_eq!(load(&path).unwrap(), restored);
        settings = restored;
        settings.equalizer.bands[0] = -0.1;
        settings.equalizer.bands[9] = 11.9;
        storage::write(&path, &serde_json::to_vec(&settings).unwrap()).unwrap();
        assert_eq!(load(&path).unwrap(), settings);
        settings.equalizer.bands[4] = 13.0;
        storage::write(&path, &serde_json::to_vec(&settings).unwrap()).unwrap();
        assert!(load(&path).is_err());
        storage::forget(&path).unwrap();
    }
}
