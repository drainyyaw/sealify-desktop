use super::{Imports, MAX_TRACK, UNAVAILABLE, metadata, regular_size, root, saved};
use crate::storage;
use base64::{Engine, engine::general_purpose::STANDARD};
use lofty::{
    config::WriteOptions,
    file::{FileType, TaggedFileExt},
    mp4::{Atom, AtomData, AtomIdent, Ilst},
    picture::{MimeType, Picture, PictureInformation, PictureType},
    tag::{Accessor, ItemKey, Tag, TagExt, TagType},
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs::File,
    io::{self, Read, Seek, Write},
    path::{Path, PathBuf},
    time::Duration,
};
use tauri::{AppHandle, Manager};

pub(super) const SIDECAR: &str = "tag-edits-v1.json";
const MAX_IMAGE: usize = 512 * 1024;
const LIMIT: usize = MAX_IMAGE + 32 * 1024;
const INVALID: &str = "Проверьте длину текста, год, номер трека и BPM.";
const IMAGE: &str = "Не удалось прочитать обложку. Выберите другое изображение.";
const SAVE: &str = "Не удалось сохранить теги в медиатеке.";
const EXPORT: &str = "Не удалось записать копию. Проверьте свободное место и права на запись.";
const UNSUPPORTED: &str =
    "Не удалось записать теги в этот формат или файл повреждён. Исходный файл не изменён.";
const EXISTS: &str = "Файл с таким именем уже существует. Выберите новое имя для копии.";
const BUSY: &str = "Дождитесь окончания импорта или сохранения.";

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Edits {
    title: String,
    artist: String,
    album: String,
    album_artist: String,
    genre: String,
    year: Option<u16>,
    track: Option<u16>,
    bpm: Option<u16>,
    composer: String,
    comment: String,
    // None keeps the original picture, an empty string explicitly removes it.
    cover: Option<String>,
}

impl Edits {
    fn validate(&self) -> Result<Option<Picture>, &'static str> {
        let text = |s: &str, max: usize, lines: bool| {
            s.len() <= max * 4
                && s.chars().count() <= max
                && !s.chars().any(|c| c.is_control() && !(lines && c == '\n'))
        };
        if self.title.trim().is_empty()
            || [
                &self.title,
                &self.artist,
                &self.album,
                &self.album_artist,
                &self.composer,
            ]
            .iter()
            .any(|s| !text(s, 300, false))
            || !text(&self.genre, 100, false)
            || !text(&self.comment, 2048, true)
            || self.year.is_some_and(|n| !(1000..=9999).contains(&n))
            || self.track == Some(0)
            || self.bpm.is_some_and(|n| !(1..=999).contains(&n))
        {
            return Err(INVALID);
        }
        let Some(data) = self.cover.as_deref().filter(|c| !c.is_empty()) else {
            return Ok(None);
        };
        if data.len() > MAX_IMAGE {
            return Err(IMAGE);
        }
        let bytes = STANDARD
            .decode(data.strip_prefix("data:image/jpeg;base64,").ok_or(IMAGE)?)
            .map_err(|_| IMAGE)?;
        let info = PictureInformation::from_jpeg(&bytes).map_err(|_| IMAGE)?;
        if !(1..=1024).contains(&info.width)
            || !(1..=1024).contains(&info.height)
            || !bytes.ends_with(&[0xff, 0xd9])
        {
            return Err(IMAGE);
        }
        Ok(Some(
            Picture::unchecked(bytes)
                .mime_type(MimeType::Jpeg)
                .pic_type(PictureType::CoverFront)
                .build(),
        ))
    }
}

pub(super) fn load(audio: &Path) -> Option<Edits> {
    let path = audio.with_file_name(SIDECAR);
    if regular_size(&path)? > LIMIT as u64 {
        return None;
    }
    let mut bytes = Vec::new();
    File::open(path)
        .ok()?
        .take((LIMIT + 1) as u64)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() > LIMIT {
        return None;
    }
    let edits: Edits = serde_json::from_slice(&bytes).ok()?;
    edits.validate().ok()?;
    Some(edits)
}

fn local(root: &Path, id: &str) -> Result<PathBuf, &'static str> {
    let key = id.strip_prefix("local:").ok_or(UNAVAILABLE)?;
    let (_, path, size) = saved(root, key).ok_or(UNAVAILABLE)?;
    if !(1..=MAX_TRACK).contains(&size) {
        return Err(UNAVAILABLE);
    }
    Ok(path)
}

fn save(root: &Path, id: &str, edits: Option<Edits>) -> Result<metadata::Scan, &'static str> {
    let path = local(root, id)?;
    let mut result = metadata::local_scan(&path, false).ok_or(UNAVAILABLE)?;
    let sidecar = path.with_file_name(SIDECAR);
    if let Some(values) = &edits {
        values.validate()?;
        let bytes = serde_json::to_vec(values).map_err(|_| INVALID)?;
        if bytes.len() > LIMIT {
            return Err(INVALID);
        }
        storage::write(&sidecar, &bytes).map_err(|_| SAVE)?;
    } else {
        storage::forget(&sidecar).map_err(|_| SAVE)?;
    }
    result.edits = edits;
    Ok(result)
}

#[tauri::command]
pub async fn save_import_tags(
    app: AppHandle,
    id: String,
    edits: Option<Edits>,
) -> Result<metadata::Scan, &'static str> {
    let imports = app.state::<Imports>();
    let _guard = imports.busy.try_lock().map_err(|_| BUSY)?;
    let root = root(&app)?;
    tauri::async_runtime::spawn_blocking(move || save(&root, &id, edits))
        .await
        .map_err(|_| SAVE)?
}

fn set_text(tag: &mut Tag, key: ItemKey, value: &str) -> Result<(), &'static str> {
    if value.is_empty() {
        tag.remove_key(key);
    } else if !tag.insert_text(key, value.to_owned()) {
        return Err(UNSUPPORTED);
    }
    Ok(())
}

// Lofty's generic Tag converts integer tempo into text, but MP4 players read
// `tmpo` as a big-endian integer. Remove the old atom even when clearing BPM.
const TEMPO: AtomIdent<'static> = AtomIdent::Fourcc(*b"tmpo");

fn mp4_tags(tag: Tag, bpm: Option<u16>) -> Ilst {
    let mut ilst = Ilst::from(tag);
    let _ = ilst.remove(&TEMPO);
    if let Some(value) = bpm {
        ilst.insert(Atom::new(TEMPO, AtomData::SignedInteger(i32::from(value))));
    }
    ilst
}

fn front(tag: &Tag) -> impl Iterator<Item = &[u8]> {
    tag.pictures()
        .iter()
        .filter(|p| matches!(p.pic_type(), PictureType::CoverFront | PictureType::Other))
        .map(Picture::data)
}

fn tag_copy(
    file: &mut File,
    ext: &str,
    edits: &Edits,
    picture: Option<Picture>,
) -> Result<(), &'static str> {
    file.rewind().map_err(|_| EXPORT)?;
    let mut parsed = lofty::read_from(file).map_err(|_| UNSUPPORTED)?;
    if !matches!(
        (ext, parsed.file_type()),
        ("wav", FileType::Wav)
            | ("mp3", FileType::Mpeg)
            | ("flac", FileType::Flac)
            | ("ogg", FileType::Vorbis | FileType::Opus)
            | ("m4a", FileType::Mp4)
    ) {
        return Err(UNSUPPORTED);
    }
    let kind = parsed.primary_tag_type();
    let mut tag = parsed.remove(kind).unwrap_or_else(|| Tag::new(kind));
    let tempo = if kind == TagType::VorbisComments {
        ItemKey::Bpm
    } else {
        ItemKey::IntegerBpm
    };
    let bpm = edits.bpm.map(|n| n.to_string()).unwrap_or_default();
    let fields = [
        (ItemKey::TrackTitle, edits.title.as_str()),
        (ItemKey::TrackArtist, edits.artist.as_str()),
        (ItemKey::AlbumTitle, edits.album.as_str()),
        (ItemKey::AlbumArtist, edits.album_artist.as_str()),
        (ItemKey::Genre, edits.genre.as_str()),
        (ItemKey::Composer, edits.composer.as_str()),
        (ItemKey::Comment, edits.comment.as_str()),
    ];
    tag.remove_key(ItemKey::Bpm);
    tag.remove_key(ItemKey::IntegerBpm);
    if kind != TagType::Mp4Ilst {
        set_text(&mut tag, tempo, &bpm)?;
    }
    for (key, text) in fields {
        set_text(&mut tag, key, text)?;
    }
    if let Some(n) = edits.track {
        tag.set_track(n.into());
    } else {
        tag.remove_track();
        tag.remove_track_total();
    }
    if edits.year != tag.date().map(|d| d.year) {
        tag.remove_date();
        if let Some(year) = edits.year {
            set_text(&mut tag, ItemKey::RecordingDate, &year.to_string())?;
        }
    }
    if edits.cover.is_some() {
        tag.remove_picture_type(PictureType::CoverFront);
        tag.remove_picture_type(PictureType::Other);
        if let Some(pic) = picture {
            tag.push_picture(pic);
        }
    }
    let expected = front(&tag).map(Sha256::digest).collect::<Vec<_>>();
    file.rewind().map_err(|_| EXPORT)?;
    if kind == TagType::Mp4Ilst {
        mp4_tags(tag, edits.bpm).save_to(file, WriteOptions::new())
    } else {
        tag.save_to(file, WriteOptions::new())
    }
    .map_err(|_| UNSUPPORTED)?;
    file.rewind().map_err(|_| EXPORT)?;
    let mut verify = lofty::read_from(file).map_err(|_| UNSUPPORTED)?;
    if verify.file_type() != parsed.file_type() {
        return Err(UNSUPPORTED);
    }
    let read = verify.primary_tag().ok_or(UNSUPPORTED)?;
    if fields
        .iter()
        .any(|(key, text)| read.get_string(*key).unwrap_or_default() != *text)
        || read.track() != edits.track.map(u32::from)
        || read.date().map(|d| d.year) != edits.year
        || front(read).map(Sha256::digest).ne(expected)
    {
        return Err(UNSUPPORTED);
    }
    if kind == TagType::Mp4Ilst {
        let ilst = Ilst::from(verify.remove(kind).ok_or(UNSUPPORTED)?);
        let expected = edits.bpm.map(|n| AtomData::SignedInteger(i32::from(n)));
        if ilst.get(&TEMPO).and_then(|atom| atom.data().next()) != expected.as_ref() {
            return Err(UNSUPPORTED);
        }
    } else if read.get_string(tempo).unwrap_or_default() != bpm {
        return Err(UNSUPPORTED);
    }
    Ok(())
}

fn export(root: &Path, id: &str, edits: &Edits, target: &Path) -> Result<(), &'static str> {
    let audio = local(root, id)?;
    let ext = super::extension(&audio).ok_or(UNSUPPORTED)?;
    if super::extension(target) != Some(ext)
        || target
            .file_name()
            .is_none_or(|s| s.to_string_lossy().contains(':'))
    {
        return Err("Сохраните копию с исходным расширением файла.");
    }
    if target.try_exists().map_err(|_| EXPORT)? {
        return Err(EXISTS);
    }
    let dir = target.parent().ok_or(EXPORT)?;
    let base = dir.canonicalize().map_err(|_| EXPORT)?;
    if base.starts_with(root.canonicalize().map_err(|_| EXPORT)?) {
        return Err("Выберите папку за пределами медиатеки Sealify.");
    }
    let picture = edits.validate()?;
    let mut input = File::open(&audio).map_err(|_| UNAVAILABLE)?;
    let mut copy = tempfile::NamedTempFile::new_in(dir).map_err(|_| EXPORT)?;
    let file = copy.as_file_mut();
    let mut hash = Sha256::new();
    let mut total = 0;
    let mut buf = vec![0; 64 * 1024];
    loop {
        let n = input.read(&mut buf).map_err(|_| UNAVAILABLE)?;
        if n == 0 {
            break;
        }
        total += n as u64;
        if total > MAX_TRACK {
            return Err(UNAVAILABLE);
        }
        hash.update(&buf[..n]);
        file.write_all(&buf[..n]).map_err(|_| EXPORT)?;
    }
    if id.strip_prefix("local:") != Some(super::content_key(hash).as_str()) {
        return Err(UNAVAILABLE);
    }
    tag_copy(file, ext, edits, picture)?;
    file.sync_all().map_err(|_| EXPORT)?;
    sealify_core::Prepared::open(copy.path(), Duration::ZERO).map_err(|_| UNSUPPORTED)?;
    // Also refuse a file created after the picker closed, including a link.
    copy.persist_noclobber(target).map_err(|err| {
        if err.error.kind() == io::ErrorKind::AlreadyExists {
            EXISTS
        } else {
            EXPORT
        }
    })?;
    Ok(())
}

fn suggested_name(title: &str, ext: &str) -> String {
    let name: String = title
        .chars()
        .take(80)
        .filter(|c| !c.is_control() && !"<>:\"/\\|?*".contains(*c))
        .collect();
    format!("Копия — {}.{ext}", name.trim_matches([' ', '.']))
}

#[tauri::command]
pub async fn export_import(app: AppHandle, id: String, edits: Edits) -> Result<bool, &'static str> {
    let root = root(&app)?;
    let audio = local(&root, &id)?;
    let ext = super::extension(&audio).ok_or(UNSUPPORTED)?;
    let dialog = rfd::AsyncFileDialog::new()
        .set_title("Экспортировать копию с тегами")
        .set_file_name(suggested_name(&edits.title, ext))
        .add_filter("Аудио", &[ext]);
    let Some(file) = dialog.save_file().await else {
        return Ok(false);
    };
    let target = file.path().to_owned();
    let imports = app.state::<Imports>();
    let _guard = imports.busy.try_lock().map_err(|_| BUSY)?;
    tauri::async_runtime::spawn_blocking(move || export(&root, &id, &edits, &target))
        .await
        .map_err(|_| UNSUPPORTED)??;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::imports::{self, tests::silence};
    use sealify_core::Player;
    use std::{
        fs,
        sync::{Mutex, atomic::AtomicBool},
    };
    use tauri::ipc::Channel;

    const ART: &str = concat!(
        "data:image/jpeg;base64,/9j/4AAQSkZJRgABAQEAYABgAAD/2wBDAAgGBgcGBQgHBwcJCQgKDBQNDAsLDBkSEw8UHRofHh0aHBwgJC4nICIsIxwcKDcpLDAxNDQ0Hyc5PTgyPC4zNDL/",
        "2wBDAQkJCQwLDBgNDRgyIRwhMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjL/wAARCAACAAMDASIAAhEBAxEB/8QAHwAAAQUBAQEBAQEAAAAAAAAAAAECAwQFBgcICQoL/",
        "8QAtRAAAgEDAwIEAwUFBAQAAAF9AQIDAAQRBRIhMUEGE1FhByJxFDKBkaEII0KxwRVS0fAkM2JyggkKFhcYGRolJicoKSo0NTY3ODk6Q0RFRkdISUpTVFVWV1hZWmNkZWZnaGlqc3R1dnd4eXqDhIWGh4iJipKTlJWWl5iZmqKjpKWmp6ipqrKztLW2t7i5usLDxMXGx8jJytLT1NXW19jZ2uHi4+Tl5ufo6erx8vP09fb3+Pn6/",
        "8QAHwEAAwEBAQEBAQEBAQAAAAAAAAECAwQFBgcICQoL/8QAtREAAgECBAQDBAcFBAQAAQJ3AAECAxEEBSExBhJBUQdhcRMiMoEIFEKRobHBCSMzUvAVYnLRChYkNOEl8RcYGRomJygpKjU2Nzg5OkNERUZHSElKU1RVVldYWVpjZGVmZ2hpanN0dXZ3eHl6goOEhYaHiImKkpOUlZaXmJmaoqOkpaanqKmqsrO0tba3uLm6wsPExcbHyMnK0tPU1dbX2Nna4uPk5ebn6Onq8vP09fb3+Pn6/9oADAMBAAIRAxEAPwD5/ooooA//2Q=="
    );

    fn edits() -> Edits {
        Edits {
            title: "День / ночь".into(),
            artist: "Группа".into(),
            album: "Релиз".into(),
            album_artist: "Артист альбома".into(),
            genre: "Электроника".into(),
            year: Some(2024),
            track: Some(12),
            bpm: Some(138),
            composer: "Автор".into(),
            comment: "Личная заметка\nСтрока 2".into(),
            cover: Some(ART.into()),
        }
    }

    fn import(root: &Path, path: &Path) -> imports::Report {
        imports::run(
            root,
            vec![path.into()],
            &Mutex::new(Player::default()),
            &AtomicBool::new(false),
            &Channel::new(|_| Ok(())),
        )
    }

    #[test]
    fn reversible_edits_survive_refresh_and_restore_without_changing_identity() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("Imports");
        let path = dir.path().join("Запись.wav");
        fs::write(&path, silence(1)).unwrap();
        let row = import(&root, &path).tracks.pop().unwrap();
        let id = format!("local:{}", row.id);
        let audio = local(&root, &id).unwrap();
        let cache = audio.with_file_name(metadata::CACHE);
        let original = fs::read(&cache).unwrap();
        let info = fs::read(audio.with_file_name("info.json")).unwrap();
        fs::write(audio.with_file_name("liked"), b"").unwrap();
        let result = save(&root, &id, Some(edits())).unwrap();
        assert_eq!(
            serde_json::to_value(result).unwrap()["edits"]["albumArtist"],
            "Артист альбома"
        );
        assert_eq!(fs::read(&cache).unwrap(), original);
        assert_eq!(fs::read(audio.with_file_name("info.json")).unwrap(), info);
        assert_eq!(import(&root, &path).duplicates, 1);
        let rows = imports::restore(&root, &Mutex::new(Player::default())).unwrap();
        assert_eq!(rows.len(), 1);
        assert!(rows[0].liked);
        assert_eq!(rows[0].id, row.id);
        for refresh in [false, true, false] {
            let scan = metadata::local_scan(&audio, refresh).unwrap();
            assert_eq!(scan.edits.unwrap().cover.as_deref(), Some(ART));
        }
        assert!(!fs::read_to_string(&cache).unwrap().contains("edits"));
        assert!(save(&root, &id, None).unwrap().edits.is_none());
        assert!(!audio.with_file_name(SIDECAR).exists());
        assert!(metadata::local_scan(&audio, false).unwrap().edits.is_none());
        assert_eq!(fs::read(&path).unwrap(), silence(1));
        assert_eq!(fs::read(&audio).unwrap(), silence(1));
    }

    #[test]
    fn export_roundtrips_tags_and_art_without_overwriting_existing_files() {
        for (ext, bytes) in [
            ("wav", silence(2)),
            ("ogg", STANDARD.decode(concat!(
                "T2dnUwACAAAAAAAAAABkAAAAAAAAAHKb758BHgF2b3JiaXMAAAAAAYC7AAAAAAAAAAAAAAAAAACZAU9nZ1MAAAAAAAAAAAAAZAAAAAEAAABKJR0vAhQ0A3ZvcmJpcwQAAABUZXN0AAAAAAEFdm9yYmlz",
                "AEJDVgEAAgAAAAAAAAAQAABAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAABT2dnUwAEABAAAAAAAABkAAAAAgAAADBSRxERAQEBAQEBAQEBAQEBAQEBAQEAAAAAAAAAAAAAAAAAAAAAAA=="
            )).unwrap()),
            ("m4a", STANDARD.decode(concat!(
                "AAAAHGZ0eXBNNEEgAAAAAE00QSBpc29tbXA0MgAAAFBtZGF0IRAEYIwcIRAEYIwcIRAEYIwcIRAEYIwcIRAEYIwcIRAEYIwcIRAEYIwcIRAEYIwcIRAEYIwcIRAEYIwcIRAEYIwcIRAEYIwc",
                "AAACKG1vb3YAAABsbXZoZAAAAAAAAAAAAAAAAAAAu4AAADAAAAEAAAEAAAAAAAAAAAAAAAABAAAAAAAAAAAAAAAAAAAAAQAAAAAAAAAAAAAAAAAAQAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAIAAAG0dHJhawAAAFx0a2hkAAAAAwAAAAAAAAAAAAAAAQAAAAAAADAAAAAAAAAAAAAAAAAAAQAAAAABAAAAAAAAAAAAAAAAAAAAAQAAAAAAAAAAAAAAAAAAQAAAAAAAAAAAAAAAAAABUG1kaWEAAAAgbWRoZAAAAAAAAAAAAAAAAAAAu4AAADAAVcQAAAAAAC1oZGxyAAAAAAAAAABzb3VuAAAAAAAAAAAAAAAAU291bmRIYW5kbGVyAAAAAPttaW5mAAAAEHNtaGQAAAAAAAAAAAAAACRkaW5mAAAAHGRyZWYAAAAAAAAAAQAAAAx1cmwgAAAAAQAAAL9zdGJsAAAAW3N0c2QAAAAAAAAAAQAAAEttcDRhAAAAAAAAAAEAAAAAAAAAAAACABAAAAAAu4AAAAAAACdlc2RzAAAAAAMZAAEABBFAFQAAAAAAAAAAAAAABQIRkAYBAgAAABhzdHRzAAAAAAAAAAEAAAAMAAAEAAAAABxzdHNjAAAAAAAAAAEAAAABAAAADAAAAAEAAAAUc3RzegAAAAAAAAAGAAAADAAAABRzdGNvAAAAAAAAAAEAAAAk"
            )).unwrap()),
            (
                "flac",
                STANDARD
                    .decode(
                        "ZkxhQ4AAACIQABAAAAAAAAAAC7gA8AAAEAAAAAAAAAAAAAAAAAAAAAAA//jKCAAoAAAABrs=",
                    )
                    .unwrap(),
            ),
            (
                "mp3",
                include_bytes!("../../../src/Assets/Screamer/Screamer.mp3").to_vec(),
            ),
        ] {
            let dir = tempfile::tempdir().unwrap();
            let root = dir.path().join("Imports");
            let path = dir.path().join(format!("Запись.{ext}"));
            fs::write(&path, &bytes).unwrap();
            let id = format!("local:{}", import(&root, &path).tracks[0].id);
            let audio = local(&root, &id).unwrap();
            let edit = edits();
            let target = dir.path().join(suggested_name(&edit.title, ext));
            assert_eq!(export(&root, &id, &edit, &path), Err(EXISTS));
            assert_eq!(export(&root, &id, &edit, &audio), Err(EXISTS));
            assert!(export(&root, &id, &edit, &root.join(format!("copy.{ext}"))).is_err());
            assert!(export(&root, &id, &edit, &dir.path().join("copy.exe")).is_err());
            export(&root, &id, &edit, &target).unwrap();
            assert_eq!(export(&root, &id, &edit, &target), Err(EXISTS));
            let tagged = lofty::read_from_path(&target).unwrap();
            let tag = tagged.primary_tag().unwrap();
            assert_eq!(tag.title().as_deref(), Some(edit.title.as_str()));
            let tempo = if matches!(ext, "flac" | "ogg") {
                ItemKey::Bpm
            } else {
                ItemKey::IntegerBpm
            };
            if ext != "m4a" { assert_eq!(tag.get_string(tempo), Some("138")); }
            assert_eq!(tag.comment().as_deref(), Some(edit.comment.as_str()));
            assert_eq!(tag.track(), Some(12));
            assert_eq!(tag.date().unwrap().year, 2024);
            assert_eq!(
                tag.pictures()[0].data(),
                edit.validate().unwrap().unwrap().data()
            );
            assert_eq!(fs::read(&audio).unwrap(), bytes);
            assert_eq!(fs::read(&path).unwrap(), bytes);
            assert!(!audio.with_file_name(SIDECAR).exists());
            let mut edit = edit;
            let reimport = format!("local:{}", import(&root, &target).tracks[0].id);
            let again = metadata::local_scan(&local(&root, &reimport).unwrap(), false).unwrap();
            let json = serde_json::to_value(again).unwrap();
            assert_eq!(json["tags"]["title"], edit.title);
            assert_eq!(json["tags"]["bpm"], "138", "{ext}");
            assert_eq!(json["hasCover"], true);
            edit.cover = Some(String::new());
            edit.track = None;
            edit.year = None;
            edit.artist.clear();
            let cleared = dir.path().join(format!("Без обложки.{ext}"));
            export(&root, &reimport, &edit, &cleared).unwrap();
            let cleared = lofty::read_from_path(cleared).unwrap();
            let tag = cleared.primary_tag().unwrap();
            assert!(
                tag.pictures().is_empty()
                    && tag.artist().is_none()
                    && tag.date().is_none()
                    && tag.track().is_none()
            );
        }
    }

    #[test]
    fn rejects_nonlocal_ids_invalid_edits_mismatched_formats_and_changed_audio() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("Imports");
        let src = dir.path().join("mislabeled.mp3");
        fs::write(&src, silence(1)).unwrap();
        let id = format!("local:{}", import(&root, &src).tracks[0].id);
        let audio = local(&root, &id).unwrap();
        for bad in ["https://example.org/song", "local:../x", &id[6..]] {
            assert!(save(&root, bad, Some(edits())).is_err());
        }
        for invalid in [
            Edits {
                year: Some(1),
                ..edits()
            },
            Edits {
                track: Some(0),
                ..edits()
            },
            Edits {
                bpm: Some(1000),
                ..edits()
            },
            Edits {
                title: "\0".into(),
                ..edits()
            },
            Edits {
                comment: "x".repeat(2049),
                ..edits()
            },
            Edits {
                cover: Some("https://example.org/cover".into()),
                ..edits()
            },
        ] {
            assert!(save(&root, &id, Some(invalid)).is_err());
            assert!(!audio.with_file_name(SIDECAR).exists());
        }
        fs::write(audio.with_file_name(SIDECAR), b"bad").unwrap();
        assert!(metadata::local_scan(&audio, false).unwrap().edits.is_none());
        let target = dir.path().join("copy.mp3");
        assert_eq!(export(&root, &id, &edits(), &target), Err(UNSUPPORTED));
        fs::write(&audio, silence(2)).unwrap();
        assert_eq!(export(&root, &id, &edits(), &target), Err(UNAVAILABLE));
        assert!(!target.exists());
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 2);
    }
}
