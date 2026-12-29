use crate::lyrics::alignment::{Worker, helper_dir};
use sealify_core::Clip;
use std::{
    io::{Read, Write},
    os::windows::process::CommandExt,
    process::{Command, Stdio},
    time::{Duration, Instant},
};

const MISSING: &str =
    "Для разделения дорожек нужна папка LyricsSync из этой сборки рядом с Sealify.exe.";
const FAILED: &str =
    "Не удалось разделить дорожки. Проверьте версию LyricsSync или выберите «Весь трек».";

pub fn split(clip: &mut Clip, cancelled: impl Fn() -> bool) -> Result<(), &'static str> {
    let dir = helper_dir().ok_or(MISSING)?;
    if ![
        "LyricsSync.exe",
        "UVR-MDX-NET-Voc_FT.onnx",
        "UVR-MDX-NET-Inst_HQ_4.onnx",
    ]
    .iter()
    .all(|file| dir.join(file).is_file())
    {
        return Err(MISSING);
    }
    let input: Vec<_> = clip.samples().flat_map(f32::to_le_bytes).collect();
    let size = input.len();
    if cancelled() || size == 0 || !size.is_multiple_of(8) {
        return Err(FAILED);
    }
    let mut worker = Worker(
        Command::new(dir.join("LyricsSync.exe"))
            .current_dir(dir)
            .arg("--flow-mdx")
            .arg(clip.sample_rate().to_string())
            .creation_flags(windows_sys::Win32::System::Threading::CREATE_NO_WINDOW)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| MISSING)?,
    );
    let mut stdin = worker.0.stdin.take().ok_or(FAILED)?;
    let stdout = worker.0.stdout.take().ok_or(FAILED)?;
    let writer = std::thread::Builder::new()
        .spawn(move || stdin.write_all(&input))
        .map_err(|_| FAILED)?;
    let reader = std::thread::Builder::new()
        .spawn(move || {
            let mut data = Vec::with_capacity(size + 1);
            stdout
                .take(size as u64 + 1)
                .read_to_end(&mut data)
                .map_err(|_| FAILED)?;
            if data.len() != size {
                return Err(FAILED);
            }
            Ok(data
                .as_chunks::<4>()
                .0
                .iter()
                .copied()
                .map(f32::from_le_bytes)
                .collect())
        })
        .map_err(|_| FAILED)?;
    let deadline = Instant::now() + Duration::from_secs(120);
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
        std::thread::sleep(Duration::from_millis(30));
    }
    writer.join().map_err(|_| FAILED)?.map_err(|_| FAILED)?;
    clip.separate(reader.join().map_err(|_| FAILED)??)
}
