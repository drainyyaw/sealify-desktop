use super::Lyrics;
use crate::{imports, library, network::Network, soundcloud::SearchClient};
use std::{
    io::{BufWriter, Read, Write},
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
use tauri::{Manager, State, WebviewWindow};

const FAILED: &str = "Не удалось разобрать запись. Используйте ручную разметку.";
const UNAVAILABLE: &str = "Для разметки по вокалу нужна папка LyricsSync рядом с Sealify.exe.";
const MISMATCH: &str =
    "Не удалось уверенно сопоставить строки с вокалом. Проверьте текст или разметьте его вручную.";

impl Lyrics {
    pub fn cancel_alignment(&self) {
        self.alignment.fetch_add(1, Ordering::Relaxed);
    }
}

pub(crate) struct Worker(pub(crate) Child);
impl Drop for Worker {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct Alignment {
    marks: Vec<u64>,
    uncertain: Vec<usize>,
    #[serde(default)]
    estimated: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    order: Vec<Option<usize>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    skipped: Vec<usize>,
}

#[derive(PartialEq)]
struct FileVersion(PathBuf, u64, std::time::SystemTime);

fn version(path: &Path) -> Option<FileVersion> {
    let info = path.metadata().ok()?;
    Some(FileVersion(path.into(), info.len(), info.modified().ok()?))
}

#[derive(PartialEq)]
struct AnalysisKey {
    audio: FileVersion,
    worker: FileVersion,
    lines: Vec<String>,
    restore: bool,
    quick: bool,
    duration: u64,
}

pub(super) struct Recent(AnalysisKey, Alignment);

impl Alignment {
    fn valid(&self, count: usize, restore: bool) -> bool {
        if self.skipped.len() > 3.min(count / 4)
            || self.skipped.last().is_some_and(|&i| i >= count)
            || self.skipped.windows(2).any(|p| p[0] >= p[1])
            || self.marks.len() > 400
            || self.marks.windows(2).any(|p| p[0] >= p[1])
            || self.marks.last().is_none_or(|ms| *ms >= 360_000)
            || self.uncertain.iter().any(|&i| i >= self.marks.len())
            || self.uncertain.windows(2).any(|pair| pair[0] >= pair[1])
        {
            return false;
        }
        let count = count - self.skipped.len();
        if self.order.is_empty() {
            return self.marks.len() == count;
        }
        if self.order.len() != self.marks.len()
            || self.order[0].is_none()
            || self
                .order
                .windows(2)
                .any(|p| p[0].is_none() && p[1].is_none())
            || self.uncertain.iter().any(|&i| self.order[i].is_none())
        {
            return false;
        }
        let mut next = 0;
        for &index in self.order.iter().flatten() {
            if index == next {
                next += 1;
            } else if !restore || index > next {
                return false;
            }
        }
        next == count && self.order.iter().flatten().count() <= 200
    }
}

#[cfg(test)]
pub(crate) fn test_target() -> PathBuf {
    std::env::var_os("SEALIFY_TEST_LYRICS_TARGET")
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target"))
}

pub(crate) fn helper_dir() -> Option<PathBuf> {
    #[cfg(test)]
    let dir = test_target().join("release/LyricsSync");
    #[cfg(not(test))]
    let dir = std::env::current_exe().ok()?.parent()?.join("LyricsSync");
    Some(dir)
}

fn helper() -> Option<PathBuf> {
    let dir = helper_dir()?;
    let exe = dir.join("LyricsSync.exe");
    (exe.is_file() && dir.join("model.int8.onnx").is_file()).then_some(exe)
}

fn align(
    exe: &Path,
    (rate, samples): (u32, impl Iterator<Item = f32> + Send + 'static),
    lines: &[String],
    restore: bool,
    duration_ms: u64,
    quick: bool,
    cancelled: impl Fn() -> bool,
) -> Result<Alignment, &'static str> {
    if !(2..=200).contains(&lines.len())
        || lines.iter().any(|s| s.trim().is_empty() || s.len() > 2048)
    {
        return Err(FAILED);
    }
    let input = serde_json::to_vec(lines).map_err(|_| FAILED)?;
    if input.len() > 48 * 1024 || cancelled() {
        return Err(FAILED);
    }
    let mut command = Command::new(exe);
    command.arg(rate.to_string()).stderr(Stdio::null());
    if quick {
        if !exe.with_file_name("silero.onnx").is_file() {
            return Err("Для быстрой разметки обновите папку LyricsSync рядом с Sealify.exe.");
        }
        command.arg("--quick");
    }
    if !restore {
        command.arg("--no-repeats");
    }
    #[cfg(test)]
    if std::env::var_os("SEALIFY_TEST_ALIGN").is_some() {
        command.arg("--diagnostics").stderr(Stdio::inherit());
    }
    let mut worker = Worker(
        command
            .current_dir(exe.parent().ok_or(FAILED)?)
            .creation_flags(windows_sys::Win32::System::Threading::CREATE_NO_WINDOW)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .map_err(|_| UNAVAILABLE)?,
    );
    let mut stdin = BufWriter::with_capacity(65536, worker.0.stdin.take().ok_or(FAILED)?);
    let stdout = worker.0.stdout.take().ok_or(FAILED)?;
    let reader = std::thread::Builder::new()
        .spawn(move || {
            let mut bytes = Vec::new();
            stdout
                .take(16385)
                .read_to_end(&mut bytes)
                .map_err(|_| FAILED)?;
            if bytes.len() > 16384 {
                return Err(FAILED);
            }
            serde_json::from_slice::<Option<Alignment>>(&bytes).map_err(|_| FAILED)
        })
        .map_err(|_| FAILED)?;
    let writer = std::thread::Builder::new()
        .spawn(move || {
            stdin.write_all(&input)?;
            stdin.write_all(b"\n")?;
            let mut frames = 0u64;
            for sample in samples.take(rate as usize * 360 + 1) {
                stdin.write_all(&sample.to_le_bytes())?;
                frames += 1;
            }
            stdin.flush()?;
            Ok::<_, std::io::Error>(frames * 1000 / u64::from(rate))
        })
        .map_err(|_| FAILED)?;
    let deadline = Instant::now() + Duration::from_secs(240);
    loop {
        if cancelled() || Instant::now() >= deadline {
            return Err(FAILED);
        }
        if let Some(status) = worker.0.try_wait().map_err(|_| FAILED)? {
            if !status.success() {
                return Err(FAILED);
            }
            break;
        }
        std::thread::sleep(Duration::from_millis(75));
    }
    let decoded_ms = writer.join().map_err(|_| FAILED)?.map_err(|_| FAILED)?;
    if decoded_ms + 1500 < duration_ms {
        return Err(MISMATCH);
    }
    let result = reader.join().map_err(|_| FAILED)??.ok_or(MISMATCH)?;
    if !result.valid(lines.len(), restore)
        || result.marks.last().is_some_and(|&t| t >= decoded_ms)
        || (quick && !result.estimated)
    {
        return Err(MISMATCH);
    }
    Ok(result)
}

#[tauri::command]
pub async fn lyrics_align(
    window: WebviewWindow,
    lyrics: State<'_, Lyrics>,
    id: Option<String>,
    lines: Option<Vec<String>>,
    restore_repeats: Option<bool>,
    duration_ms: Option<u64>,
    quick: Option<bool>,
) -> Result<Option<Alignment>, &'static str> {
    if window.label() != "main" {
        return Err(FAILED);
    }
    let generation = lyrics.alignment.clone();
    let job = generation.fetch_add(1, Ordering::Relaxed).wrapping_add(1);
    let Some(id) = id else {
        return Ok(None);
    };
    let lines = lines.ok_or(FAILED)?;
    let quick = quick.unwrap_or(false);
    let restore = !quick && restore_repeats.unwrap_or(true);
    let duration = duration_ms.unwrap_or_default();
    let exe = helper().ok_or(UNAVAILABLE)?;
    let app = window.app_handle();
    let file = if let Some(key) = id.strip_prefix("local:") {
        Some(imports::audio_file(app, key).ok_or(FAILED)?)
    } else {
        library::audio_file(&library::folder(app, &id).map_err(|_| FAILED)?)
    };
    let key = file.as_deref().and_then(|path| {
        Some(AnalysisKey {
            audio: version(path)?,
            worker: version(&exe)?,
            lines: lines.clone(),
            restore,
            quick,
            duration,
        })
    });
    if let Some(key) = &key
        && let Some(Recent(previous, data)) = lyrics.recent.lock().map_err(|_| FAILED)?.as_ref()
        && previous == key
    {
        #[cfg(test)]
        println!("Reused vocal alignment for unchanged audio and text");
        return Ok(Some(data.clone()));
    }
    let failed = Arc::new(AtomicBool::new(false));
    let stream = if file.is_none() {
        let client = app.state::<SearchClient>();
        app.state::<Network>().lyrics_reader(
            &id,
            client.http().map_err(|_| FAILED)?,
            failed.clone(),
        )
    } else {
        None
    };
    let result = tauri::async_runtime::spawn_blocking(move || {
        let cancelled =
            || generation.load(Ordering::Relaxed) != job || failed.load(Ordering::Relaxed);
        if let Some(file) = file {
            let samples = sealify_core::vocal_samples(&file).ok_or(FAILED)?;
            return align(&exe, samples, &lines, restore, duration, quick, cancelled);
        }
        let (reader, length) = stream.ok_or(FAILED)?;
        let samples = sealify_core::vocal_stream(reader, length).ok_or(FAILED)?;
        let result = align(&exe, samples, &lines, restore, duration, quick, cancelled)?;
        if cancelled() {
            return Err(FAILED);
        }
        Ok(result)
    })
    .await
    .map_err(|_| FAILED)?;
    if lyrics.alignment.load(Ordering::Relaxed) != job {
        return Err(FAILED);
    }
    if let (Some(key), Ok(data)) = (key, &result)
        && version(&key.audio.0).as_ref() == Some(&key.audio)
    {
        *lyrics.recent.lock().map_err(|_| FAILED)? = Some(Recent(key, data.clone()));
    }
    match result {
        Err(MISMATCH) => Ok(None),
        other => other.map(Some),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires App/scripts/lyrics-sync/build.py and its speech fixture"]
    fn packaged_lyrics_alignment() {
        let root = test_target();
        let exe = root.join("release/LyricsSync/LyricsSync.exe");
        let audio = root.join("lyrics-sync-build/example.wav");
        let lines = [
            "Ничьих не требуя похвал",
            "Счастлив уж я надеждой сладкой",
            "Что дева с трепетом любви",
            "Посмотрит может быть украдкой",
            "На песни грешные мои",
            "У лукоморья дуб зелёный",
        ]
        .map(str::to_owned);
        let samples = || sealify_core::vocal_samples(&audio).unwrap();
        let result = align(&exe, samples(), &lines, true, 11290, false, || false).unwrap();
        assert!(result.uncertain.is_empty());
        let marks = result.marks;
        println!("Packaged offline aligner: {marks:?}");
        assert_eq!(marks.len(), 6);
        assert!(marks[0] < 450 && marks[5].abs_diff(9120) < 450);
        assert!(align(&exe, samples(), &lines, true, 11290, false, || true).is_err());
        assert!(matches!(
            align(&exe, samples(), &lines, true, 40000, false, || false),
            Err(MISMATCH)
        ));
        let repeated = sealify_core::vocal_samples(&audio.with_file_name("repeat.wav")).unwrap();
        let result = align(&exe, repeated, &lines, true, 0, false, || false).unwrap();
        assert_eq!(result.order, [0, 1, 2, 3, 1, 2, 4, 5].map(Some));
        assert!(result.marks[4].abs_diff(7080) < 450);
        println!("Repeated vocal marks: {:?}", result.marks);
        let intro = sealify_core::vocal_samples(&audio.with_file_name("intro.wav")).unwrap();
        let result = align(&exe, intro, &lines, false, 34290, true, || false).unwrap();
        assert!(result.estimated && result.marks[0].abs_diff(17000) < 250);
        assert_eq!(result.uncertain.len(), lines.len());
        assert!(result.order.contains(&None));
    }

    #[test]
    fn lyrics_alignment_validates_repeated_rows_and_pauses() {
        let mut data = Alignment {
            estimated: false,
            marks: vec![0, 500, 1500, 2500, 3500],
            order: vec![Some(0), Some(1), None, Some(0), Some(2)],
            uncertain: vec![3],
            skipped: vec![],
        };
        assert!(data.valid(3, true));
        data.skipped = vec![1];
        assert!(data.valid(4, true));
        data.skipped = vec![4];
        assert!(!data.valid(4, true));
        data.skipped = vec![1, 1];
        assert!(!data.valid(5, true));
        data.skipped.clear();
        assert!(!data.valid(3, false));
        data.uncertain = vec![2];
        assert!(!data.valid(3, true));
        data.uncertain.clear();
        data.order[3] = Some(3);
        assert!(!data.valid(3, true));
        data.order[3] = None;
        assert!(!data.valid(3, true));
    }
}
