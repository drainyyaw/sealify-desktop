use std::{
    collections::VecDeque,
    fs::File,
    path::PathBuf,
    sync::{Arc, Mutex, Weak},
    time::Duration,
};

use rodio::{Decoder, Source};

const MAX_BINS: usize = 3072;

pub fn vocal_samples(path: &std::path::Path) -> Option<(u32, impl Iterator<Item = f32> + use<>)> {
    vocal_mono(Decoder::try_from(File::open(path).ok()?).ok()?)
}

pub fn vocal_stream(
    input: impl std::io::Read + std::io::Seek + Send + Sync + 'static,
    length: u64,
) -> Option<(u32, impl Iterator<Item = f32>)> {
    let decoder = Decoder::builder()
        .with_data(input)
        .with_byte_len(length)
        .with_hint("mp3")
        .build()
        .ok()?;
    vocal_mono(decoder)
}

fn vocal_mono(mut decoder: impl Source<Item = f32>) -> Option<(u32, impl Iterator<Item = f32>)> {
    let rate = decoder.sample_rate().get();
    let channels = decoder.channels().get();
    if !(8_000..=96_000).contains(&rate) || !(1..=2).contains(&channels) {
        return None;
    }
    let mono = std::iter::from_fn(move || {
        let first = decoder.next()?;
        let level = if channels == 2 {
            (first + decoder.next()?) * 0.5
        } else {
            first
        };
        Some(if level.is_finite() {
            level.clamp(-1.0, 1.0)
        } else {
            0.0
        })
    });
    Some((rate, mono))
}

pub struct WaveformJob {
    pub(crate) path: PathBuf,
    pub(crate) playback: Weak<()>,
}

impl WaveformJob {
    pub fn analyze(self) -> Option<Vec<u8>> {
        let active = || self.playback.strong_count() > 0;
        if !active() {
            return None;
        }
        let decoder = Decoder::try_from(File::open(self.path).ok()?).ok()?;
        let channels = usize::from(decoder.channels().get());
        envelope(decoder, channels, active)
    }
}

#[derive(Clone, Copy, Default)]
struct Bin {
    peak: f32,
    energy: f64,
    count: usize,
}

impl Bin {
    fn push(&mut self, sample: f32) {
        let level = if sample.is_finite() {
            sample.abs().min(1.0)
        } else {
            0.0
        };
        self.peak = self.peak.max(level);
        self.energy += f64::from(level * level);
        self.count += 1;
    }

    fn merge(self, other: Self) -> Self {
        Self {
            peak: self.peak.max(other.peak),
            energy: self.energy + other.energy,
            count: self.count + other.count,
        }
    }

    fn level(self) -> u8 {
        let rms = (self.energy / self.count as f64).sqrt() as f32;
        (255.0 * (0.75 * rms + 0.25 * self.peak)).round() as u8
    }
}

fn envelope(
    samples: impl Iterator<Item = f32>,
    channels: usize,
    active: impl Fn() -> bool,
) -> Option<Vec<u8>> {
    let mut bins = Vec::<Bin>::with_capacity(MAX_BINS);
    let mut span = channels.max(1) * 32;
    let mut bin = Bin::default();
    for (i, sample) in samples.enumerate() {
        if i % 8192 == 0 && !active() {
            return None;
        }
        if bins.len() == MAX_BINS {
            for j in 0..MAX_BINS / 2 {
                bins[j] = bins[2 * j].merge(bins[2 * j + 1]);
            }
            bins.truncate(MAX_BINS / 2);
            span *= 2;
        }
        bin.push(sample);
        if bin.count == span {
            bins.push(bin);
            bin = Bin::default();
        }
    }
    if bin.count > 0 {
        bins.push(bin);
    }
    if !active() || bins.is_empty() {
        return None;
    }
    Some(bins.into_iter().map(Bin::level).collect())
}

pub(crate) type Levels = Arc<Mutex<VecDeque<(u64, u8)>>>;

pub(crate) struct StreamWave {
    pub levels: Levels,
    offset_ms: u64,
    samples: u64,
    samples_per_second: u64,
}

impl StreamWave {
    pub fn new(offset: Duration, rate: u32, channels: u16) -> Self {
        Self {
            levels: Levels::default(),
            offset_ms: offset.as_millis() as u64,
            samples: 0,
            samples_per_second: u64::from(rate) * u64::from(channels),
        }
    }

    pub fn record(&mut self, block: &[f32]) {
        if block.is_empty() {
            return;
        }
        let mut bin = Bin::default();
        for &sample in block {
            bin.push(sample);
        }
        let ms = self.offset_ms + self.samples * 1000 / self.samples_per_second;
        self.samples += block.len() as u64;
        if let Ok(mut levels) = self.levels.lock() {
            if levels.len() == 512 {
                levels.pop_front();
            }
            levels.push_back((ms, bin.level()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn streaming_levels_follow_stereo_time_after_a_seek() {
        let mut wave = StreamWave::new(Duration::from_millis(1234), 48000, 2);
        wave.record(&[0.0; 9600]);
        wave.record(&[-0.5; 4800]);
        wave.record(&[]);
        wave.record(&[1.0; 32]);
        assert_eq!(
            *wave.levels.lock().unwrap(),
            [(1234, 0), (1334, 128), (1384, 255)]
        );
        for _ in 0..550 {
            wave.record(&[0.0; 32]);
        }
        assert_eq!(wave.levels.lock().unwrap().len(), 512);
    }

    #[test]
    fn decodes_quiet_and_loud_halves_of_a_wav() {
        use std::{io::Write, sync::Arc};
        let path = std::env::temp_dir().join(format!("Sealify-wave-{}.wav", std::process::id()));
        let mut file = File::create_new(&path).unwrap();
        let mut data = b"RIFF".to_vec();
        data.extend(96_036_u32.to_le_bytes());
        data.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
        data.extend(48_000_u32.to_le_bytes());
        data.extend(96_000_u32.to_le_bytes());
        data.extend(b"\x02\0\x10\0data");
        data.extend(96_000_u32.to_le_bytes());
        data.resize(96_044, 0);
        let (samples, _) = data[44 + 48_000..].as_chunks_mut::<2>();
        for (i, sample) in samples.iter_mut().enumerate() {
            let value: i16 = if i % 48 < 24 { 16384 } else { -16384 };
            *sample = value.to_le_bytes();
        }
        file.write_all(&data).unwrap();
        drop(file);
        let active = Arc::new(());
        let job = WaveformJob {
            path: path.clone(),
            playback: Arc::downgrade(&active),
        };
        let envelope = job.analyze();
        std::fs::remove_file(path).unwrap();
        let bins = envelope.unwrap();
        assert_eq!(bins.len(), 1500);
        assert!(bins[..750].iter().all(|&x| x == 0));
        assert!(bins[750..].iter().all(|&x| x == 128));
    }

    #[test]
    fn preserves_silence_dynamics_and_short_transients() {
        let input = [0.0; 32]
            .into_iter()
            .chain([0.25; 32])
            .chain([-1.0; 32])
            .chain([1.0]);
        assert_eq!(envelope(input, 1, || true).unwrap(), [0, 64, 255, 255]);
        let impulse = (0..32).map(|i| if i == 7 { 1.0 } else { 0.0 });
        assert!(envelope(impulse, 1, || true).unwrap()[0] > 0);
    }

    #[test]
    fn stereo_stays_aligned_across_compactions() {
        let frames = MAX_BINS * 32 * 4;
        let input = (0..frames).flat_map(|i| {
            if i < frames / 2 {
                [0.0, 0.0]
            } else {
                [-0.8, 0.8]
            }
        });
        let bins = envelope(input, 2, || true).unwrap();
        assert_eq!(bins.len(), MAX_BINS);
        assert!(bins[..MAX_BINS / 2].iter().all(|&b| b == 0));
        assert!(bins[MAX_BINS / 2..].iter().all(|&b| b == 204));
    }

    #[test]
    fn abandoned_scan_exits_before_end() {
        let count = std::cell::Cell::new(0);
        let input = (0..100_000).map(|i| {
            count.set(i);
            0.5
        });
        assert!(envelope(input, 1, || count.get() < 1000).is_none());
        assert_eq!(count.get(), 8192);
    }
}
