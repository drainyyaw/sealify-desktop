use std::{
    collections::HashMap,
    fs::File,
    io::{Read, Seek},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, Weak,
        atomic::{AtomicU64, Ordering},
        mpsc::{self, Receiver, TryRecvError},
    },
    time::Duration,
};

use crate::rhythm::{Analyzer, Rhythm};
use crate::waveform::StreamWave;
use rodio::{Decoder, Source};

const TARGETS: [usize; 2] = [10, 3];
const PLAYING_SECONDS: usize = 30;
const MAX_SAMPLES_PER_SECOND: usize = 100_000;

trait Input: Read + Seek + Send + Sync {}
impl<T: Read + Seek + Send + Sync> Input for T {}
type FileDecoder = Decoder<Box<dyn Input>>;
type Ready = Arc<Mutex<HashMap<usize, Prepared>>>;

#[derive(Default)]
pub(crate) struct Preloader {
    generation: Arc<()>,
    ready: Ready,
}

pub struct PreloadJob {
    generation: Weak<()>,
    ready: Ready,
    targets: Vec<(usize, PathBuf, usize)>,
}

impl Preloader {
    pub fn plan(
        &mut self,
        paths: &[PathBuf],
        upcoming: [Option<usize>; 2],
        replay: &[usize],
    ) -> PreloadJob {
        self.generation = Arc::new(());
        let mut targets = Vec::new();
        let recent = replay.iter().take(2).map(|&index| (Some(index), 2));
        for (index, seconds) in upcoming.into_iter().zip(TARGETS).chain(recent) {
            if let Some(index) = index
                && let Some(path) = paths.get(index)
                && !targets.iter().any(|(id, _, _)| *id == index)
            {
                targets.push((index, path.clone(), seconds));
            }
        }
        if let Ok(mut ready) = self.ready.lock() {
            ready.retain(|id, track| {
                targets.iter().any(|(index, _, seconds)| {
                    index == id && track.blocks.len() <= track.limit(*seconds)
                })
            });
        }
        PreloadJob {
            generation: Arc::downgrade(&self.generation),
            ready: self.ready.clone(),
            targets,
        }
    }

    pub fn take(&mut self, index: usize) -> Option<Prepared> {
        self.generation = Arc::new(());
        self.ready.lock().ok()?.remove(&index)
    }
}

impl PreloadJob {
    pub fn run(self) -> Vec<usize> {
        let mut completed = Vec::new();
        let current = || self.generation.strong_count() > 0;
        for (index, path, seconds) in self.targets {
            if !current() {
                break;
            }
            let Ok(mut ready) = self.ready.lock() else {
                break;
            };
            if !current() {
                break;
            }
            if ready.get(&index).is_some_and(|track| track.covers(seconds)) {
                completed.push(index);
                continue;
            }
            let existing = ready.remove(&index);
            drop(ready);
            let Some(mut track) = existing.or_else(|| Prepared::open(&path, Duration::ZERO).ok())
            else {
                continue;
            };
            while !track.covers(seconds) && current() {
                track.read_block();
            }
            let Ok(mut ready) = self.ready.lock() else {
                break;
            };
            if !current() {
                break;
            }
            ready.insert(index, track);
            completed.push(index);
        }
        completed
    }
}

pub struct Prepared {
    decoder: FileDecoder,
    rhythm: Option<Box<Analyzer>>,
    pub(crate) wave: Option<StreamWave>,
    blocks: Vec<Vec<f32>>,
    block_size: usize,
    eof: bool,
    pub duration: Option<Duration>,
}

impl Prepared {
    pub fn flow_clip(self) -> crate::Clip {
        use crate::flow::{CLIP_MS, CLIP_RATE};
        use rodio::{buffer::SamplesBuffer, source::UniformSourceIterator};
        let channels = self.decoder.channels();
        let rate = self.decoder.sample_rate();
        let head = SamplesBuffer::new(
            channels,
            rate,
            self.blocks.into_iter().flatten().collect::<Vec<_>>(),
        );
        let count = (CLIP_MS * u64::from(CLIP_RATE) * 2 / 1000) as usize;
        let samples = UniformSourceIterator::new(head, 2, CLIP_RATE)
            .chain(UniformSourceIterator::new(self.decoder, 2, CLIP_RATE))
            .take(count)
            .map(|s| if s.is_finite() { s.clamp(-1., 1.) } else { 0. })
            .collect();
        crate::Clip::new(samples)
    }

    pub fn open(path: &Path, offset: Duration) -> Result<Self, String> {
        let file =
            File::open(path).map_err(|_| "Файл недоступен. Проверьте путь и права доступа")?;
        let length = file
            .metadata()
            .map_err(|_| "Не удалось определить размер файла")?
            .len();
        Self::decode(Box::new(file), length, offset, false)
    }

    pub fn network(
        input: impl Read + Seek + Send + Sync + 'static,
        length: u64,
        offset: Duration,
    ) -> Result<Self, String> {
        Self::decode(Box::new(input), length, offset, true)
    }

    pub fn segmented(
        input: impl Read + Seek + Send + Sync + 'static,
        duration: Duration,
        offset: Duration,
        skip: Duration,
    ) -> Result<Self, String> {
        if skip > offset || offset >= duration || skip > Duration::from_secs(60) {
            return Err("Недопустимая позиция в потоке".into());
        }
        let mut decoder = Decoder::builder()
            .with_data(Box::new(input) as Box<dyn Input>)
            .with_seekable(false)
            .build()
            .map_err(|_| "Не удалось открыть аудиопоток")?;
        let channels = decoder.channels();
        let rate = decoder.sample_rate();
        if !(1..=8).contains(&channels) || !(8000..=192000).contains(&rate) {
            return Err("Неподдерживаемый формат потока".into());
        }
        let frames = (skip.as_micros() * u128::from(rate) / 1_000_000) as usize;
        let samples = frames * usize::from(channels);
        if decoder.by_ref().take(samples).count() != samples {
            return Err("Не удалось перемотать поток".into());
        }
        let track = Self::from_decoder(decoder, Some(duration), offset, true)?;
        if track.blocks.is_empty() {
            return Err("Нет звука в запрошенном фрагменте".into());
        }
        Ok(track)
    }

    fn decode(
        input: Box<dyn Input>,
        length: u64,
        offset: Duration,
        network: bool,
    ) -> Result<Self, String> {
        let builder = Decoder::builder().with_data(input).with_byte_len(length);
        let builder = if network {
            builder.with_hint("mp3").with_coarse_seek(true)
        } else {
            builder
        };
        let mut decoder = builder
            .build()
            .map_err(|_| "Не удалось прочитать аудио в этом файле")?;
        let duration = decoder.total_duration();
        if !offset.is_zero() {
            decoder
                .try_seek(offset)
                .map_err(|_| "Для этого файла перемотка недоступна")?;
        }
        Self::from_decoder(decoder, duration, offset, network)
    }

    fn from_decoder(
        decoder: FileDecoder,
        duration: Option<Duration>,
        offset: Duration,
        network: bool,
    ) -> Result<Self, String> {
        let channels = usize::from(decoder.channels());
        let frames = (decoder.sample_rate() as usize / 10).clamp(1, 16384);
        if channels == 0 || channels > 32 || decoder.sample_rate() == 0 {
            return Err("Неподдерживаемый формат аудио".into());
        }
        let mut track = Self {
            rhythm: None,
            wave: network
                .then(|| StreamWave::new(offset, decoder.sample_rate(), decoder.channels())),
            decoder,
            blocks: Vec::new(),
            block_size: frames.min(16_384 / channels) * channels,
            eof: false,
            duration,
        };
        track.read_block();
        if track.blocks.is_empty() && offset.is_zero() {
            return Err("В файле нет доступных аудиоданных".into());
        }
        Ok(track)
    }

    fn limit(&self, seconds: usize) -> usize {
        let rate = self.decoder.sample_rate() as usize * self.decoder.channels() as usize;
        (rate.min(MAX_SAMPLES_PER_SECOND) * seconds / self.block_size).clamp(1, 300)
    }

    fn covers(&self, seconds: usize) -> bool {
        self.eof || self.blocks.len() >= self.limit(seconds)
    }

    pub fn prime(&mut self) {
        while !self.covers(1) {
            self.read_block();
        }
    }

    fn read_block(&mut self) {
        if !self.blocks.is_empty() {
            self.analyze_head();
        }
        let block = decode_block(&mut self.decoder, self.block_size);
        if let Some(analyzer) = &mut self.rhythm {
            analyzer.record(&block);
        }
        if let Some(wave) = &mut self.wave {
            wave.record(&block);
        }
        self.eof = block.len() < self.block_size;
        if !block.is_empty() {
            self.blocks.push(block);
        }
    }

    fn analyze_head(&mut self) {
        if self.rhythm.is_none() {
            let mut analyzer = Box::new(Analyzer::new(
                self.decoder.sample_rate(),
                self.decoder.channels(),
            ));
            for block in &self.blocks {
                analyzer.record(block);
            }
            self.rhythm = Some(analyzer);
        }
    }

    pub(crate) fn start(mut self) -> Result<LocalStream, String> {
        self.analyze_head();
        let mut analyzer = self.rhythm.take().expect("analysed head");
        let rhythm = analyzer.events.clone();
        let capacity = self.limit(PLAYING_SECONDS).saturating_sub(2).max(1);
        let (tx, rx) = mpsc::sync_channel(capacity);
        let channels = self.decoder.channels();
        let rate = self.decoder.sample_rate();
        let mut blocks = self.blocks.into_iter();
        let first = blocks.next().unwrap_or_default();
        for block in blocks {
            tx.try_send(block)
                .map_err(|_| "Не удалось подготовить буфер")?;
        }
        if self.eof {
            analyzer.finish();
        } else {
            let mut decoder = self.decoder;
            let mut wave = self.wave;
            std::thread::Builder::new()
                .name("SealifyDecode".into())
                .spawn(move || {
                    loop {
                        let block = decode_block(&mut decoder, self.block_size);
                        analyzer.record(&block);
                        if let Some(wave) = &mut wave {
                            wave.record(&block);
                        }
                        let last = block.len() < self.block_size;
                        if last {
                            analyzer.finish();
                        }
                        if block.is_empty() || tx.send(block).is_err() || last {
                            break;
                        }
                    }
                })
                .map_err(|_| "Не удалось запустить декодер")?;
        }
        Ok(LocalStream {
            rhythm,
            rx,
            channels,
            rate,
            samples: first.into_iter(),
            duration: self.duration,
            silence: 0,
            stalls: Arc::new(AtomicU64::new(0)),
        })
    }
}

fn decode_block(decoder: &mut FileDecoder, size: usize) -> Vec<f32> {
    let mut block = Vec::with_capacity(size);
    block.extend(decoder.take(size));
    block
}

pub(crate) struct LocalStream {
    pub rhythm: Rhythm,
    rx: Receiver<Vec<f32>>,
    samples: std::vec::IntoIter<f32>,
    channels: u16,
    rate: u32,
    duration: Option<Duration>,
    silence: usize,
    pub stalls: Arc<AtomicU64>,
}

impl Iterator for LocalStream {
    type Item = f32;

    fn next(&mut self) -> Option<Self::Item> {
        if let Some(sample) = self.samples.next() {
            return Some(sample);
        }
        if self.silence > 0 {
            self.silence -= 1;
            return Some(0.0);
        }
        match self.rx.try_recv() {
            Ok(block) => {
                self.samples = block.into_iter();
                self.samples.next()
            }
            Err(TryRecvError::Disconnected) => None,
            Err(TryRecvError::Empty) => {
                let frames = (self.rate / 200).max(1);
                self.silence = frames as usize * usize::from(self.channels) - 1;
                self.stalls.fetch_add(
                    u64::from(frames) * 1_000_000 / u64::from(self.rate),
                    Ordering::Relaxed,
                );
                Some(0.0)
            }
        }
    }
}

impl Source for LocalStream {
    fn channels(&self) -> u16 {
        self.channels
    }
    fn sample_rate(&self) -> u32 {
        self.rate
    }
    fn total_duration(&self) -> Option<Duration> {
        self.duration
    }
    fn current_span_len(&self) -> Option<usize> {
        Some(4096 * usize::from(self.channels))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn queues_next_and_recent_heads_and_continues_from_first_unread_frame() {
        let path = std::env::temp_dir().join(format!("Sealify-preload-{}.wav", std::process::id()));
        let mut file = File::create_new(&path).unwrap();
        let mut bytes = b"RIFF".to_vec();
        bytes.extend(192_036_u32.to_le_bytes());
        bytes.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
        bytes.extend(8_000_u32.to_le_bytes());
        bytes.extend(16_000_u32.to_le_bytes());
        bytes.extend(b"\x02\0\x10\0data");
        bytes.extend(192_000_u32.to_le_bytes());
        for i in 0..96_000 {
            let value: i16 = if i < 80_000 { 8192 } else { -16384 };
            bytes.extend(value.to_le_bytes());
        }
        file.write_all(&bytes).unwrap();
        drop(file);
        let paths = vec![path.clone(); 4];
        let mut primed = Prepared::open(&path, Duration::ZERO).unwrap();
        primed.prime();
        primed.prime();
        assert_eq!(primed.blocks.len(), 10);
        assert_eq!(primed.blocks.concat(), vec![0.25; 8_000]);
        drop(primed);
        let mut loader = Preloader::default();
        let stale = loader.plan(&paths, [Some(3), None], &[]);
        let job = loader.plan(&paths, [Some(1), Some(2)], &[0]);
        assert!(stale.run().is_empty());
        assert_eq!(job.run(), [1, 2, 0]);
        let first = loader.take(1).unwrap();
        assert_eq!(first.blocks.len(), 100);
        assert_eq!(first.limit(PLAYING_SECONDS), 300);
        assert_eq!(loader.ready.lock().unwrap()[&2].blocks.len(), 30);
        assert_eq!(loader.ready.lock().unwrap()[&0].blocks.len(), 20);

        let mut stream = first.start().unwrap();
        assert!(stream.by_ref().take(80_000).all(|v| v == 0.25));
        let tail: Vec<_> = stream.rx.iter().flatten().collect();
        assert_eq!(tail.len(), 16_000);
        assert!(tail.iter().all(|&v| v == -0.5));
        assert_eq!(stream.next(), None);

        let mut end = Prepared::open(&path, Duration::from_millis(11_950)).unwrap();
        while !end.eof {
            end.read_block();
        }
        let mut partial = end.start().unwrap();
        assert_eq!(
            partial.by_ref().take(400).filter(|&v| v == -0.5).count(),
            400
        );
        assert_eq!(partial.next(), None);
        assert_eq!(
            loader.plan(&paths, [Some(2), Some(3)], &[1, 0, 2]).run(),
            [2, 3, 1, 0]
        );
        assert_eq!(loader.ready.lock().unwrap()[&2].blocks.len(), 100);
        assert_eq!(loader.take(0).unwrap().blocks.len(), 20);
        assert_eq!(
            loader.plan(&paths, [Some(3), Some(2)], &[3, 2]).run(),
            [3, 2]
        );
        assert_eq!(loader.ready.lock().unwrap()[&2].blocks.len(), 30);
        assert_eq!(loader.ready.lock().unwrap()[&3].blocks.len(), 100);
        assert!(loader.plan(&paths, [None, None], &[]).run().is_empty());
        assert!(loader.ready.lock().unwrap().is_empty());
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn a_missing_next_file_does_not_poison_the_plan() {
        let mut loader = Preloader::default();
        let paths = vec![PathBuf::from("missing-track.wav")];
        assert!(
            loader
                .plan(&paths, [Some(0), Some(99)], &[])
                .run()
                .is_empty()
        );
        assert!(loader.take(0).is_none());
    }
}
