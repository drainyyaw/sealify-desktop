use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};

use rodio::{DeviceSinkBuilder, MixerDeviceSink, Player as AudioPlayer};
use serde::{Deserialize, Serialize};

mod equalizer;
mod flow;
mod rhythm;
pub use equalizer::Equalizer;
pub use flow::{CLIP_MS, Clip, Transition};
mod waveform;
pub use waveform::{WaveformJob, vocal_samples, vocal_stream};
mod preload;
use preload::Preloader;
pub use preload::{PreloadJob, Prepared};
mod tags;
pub use tags::{Cover, Tags, read as read_tags};

fn output_gain(percent: u8) -> f32 {
    if percent == 0 {
        return 0.0;
    }
    let step_db = if percent < 20 { 2.0 } else { 0.5 };
    let db = -40.0 + (f32::from(percent.min(100)) - 20.0) * step_db;
    0.5 * 10.0_f32.powf(db / 20.0)
}

pub const FORMATS: &[&str] = &["mp3", "flac", "wav", "ogg", "m4a"];

#[derive(Serialize)]
pub struct Track {
    pub index: usize,
    title: String,
    format: String,
}

#[derive(Deserialize)]
#[serde(tag = "type", content = "value", rename_all = "camelCase")]
pub enum Action {
    Play(usize),
    Mix {
        index: usize,
        cue_ms: u64,
        plan: Transition,
    },
    Toggle,
    Stop,
    Next,
    Previous,
    Seek(u64),
    Volume(u8),
    Status,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Playback {
    pub index: Option<usize>,
    pub playing: bool,
    pub ended: bool,
    pub position_ms: u64,
    pub duration_ms: Option<u64>,
    pub volume: u8,
    pub overlap_ms: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub keylock: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fade_in_ms: Option<u64>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub levels: Vec<(u64, u8)>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rhythm: Option<Vec<rhythm::Hit>>,
}

pub struct Player {
    paths: Vec<PathBuf>,
    index: Option<usize>,
    duration: Option<Duration>,
    volume: u8,
    equalizer: equalizer::Control,
    sink: Option<AudioPlayer>,
    deck: Option<flow::Output>,
    outgoing: Option<AudioPlayer>,
    overlap_ms: u64,
    keylock: Option<bool>,
    fade_in_ms: Option<u64>,
    preview: Option<AudioPlayer>,
    output: Option<MixerDeviceSink>,
    playback: Arc<()>,
    levels: Option<waveform::Levels>,
    rhythm: Option<rhythm::Rhythm>,
    preloader: Preloader,
    offset: Duration,
    stalls: Arc<AtomicU64>,
}

impl Default for Player {
    fn default() -> Self {
        Self {
            paths: Vec::new(),
            index: None,
            duration: None,
            volume: 10,
            equalizer: equalizer::Control::default(),
            sink: None,
            deck: None,
            outgoing: None,
            overlap_ms: 0,
            keylock: None,
            fade_in_ms: None,
            preview: None,
            output: None,
            playback: Arc::new(()),
            levels: None,
            rhythm: None,
            preloader: Preloader::default(),
            offset: Duration::ZERO,
            stalls: Arc::default(),
        }
    }
}

impl Player {
    pub fn set_equalizer(&self, settings: Equalizer) {
        self.equalizer.set(settings);
    }

    pub fn preload_job(&mut self, upcoming: [Option<usize>; 2]) -> PreloadJob {
        self.preload_with_replay(upcoming, &[])
    }

    pub fn preload_with_replay(
        &mut self,
        upcoming: [Option<usize>; 2],
        replay: &[usize],
    ) -> PreloadJob {
        self.preloader.plan(&self.paths, upcoming, replay)
    }

    pub fn waveform_job(&self, index: usize) -> Option<WaveformJob> {
        if self.index != Some(index) {
            return None;
        }
        Some(self.scan(self.paths.get(index)?.clone()))
    }

    pub fn saved_waveform_job(&self, path: PathBuf) -> Option<WaveformJob> {
        (self.index.is_none() && self.sink.is_some()).then(|| self.scan(path))
    }

    fn scan(&self, path: PathBuf) -> WaveformJob {
        WaveformJob {
            path,
            playback: Arc::downgrade(&self.playback),
        }
    }

    pub fn register_path(&mut self, path: PathBuf) -> Option<usize> {
        let extension = path.extension()?.to_str()?;
        if !FORMATS
            .iter()
            .any(|ext| ext.eq_ignore_ascii_case(extension))
        {
            return None;
        }
        let index = self.paths.len();
        self.paths.push(path);
        Some(index)
    }

    pub fn add(&mut self, paths: Vec<PathBuf>) -> Vec<Track> {
        let mut added = Vec::new();
        for path in paths {
            let Some(index) = self.register_path(path) else {
                continue;
            };
            let path = &self.paths[index];
            let extension = path.extension().expect("registered audio format");
            added.push(Track {
                index,
                title: path
                    .file_stem()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned(),
                format: extension.to_string_lossy().to_ascii_uppercase(),
            });
        }
        added
    }

    fn start(&mut self, index: usize) -> Result<(), String> {
        self.start_local(index, 0, None)
    }

    pub fn clip_path(&self, index: usize) -> Option<PathBuf> {
        self.paths.get(index).cloned()
    }

    fn start_local(
        &mut self,
        index: usize,
        cue_ms: u64,
        plan: Option<Transition>,
    ) -> Result<(), String> {
        let path = self.paths.get(index).ok_or("Трека нет в очереди")?;
        let offset = Duration::from_millis(cue_ms.min(86_400_000));
        let track = match self.preloader.take(index) {
            Some(prepared) if offset.is_zero() => prepared,
            _ => Prepared::open(path, offset)?,
        };
        self.install(track, offset, false, plan)?;
        self.index = Some(index);
        self.playback = Arc::new(());
        Ok(())
    }

    pub fn play_network(
        &mut self,
        track: Prepared,
        offset: Duration,
        paused: bool,
    ) -> Result<Playback, String> {
        self.mix_network(track, offset, paused, None)
    }

    pub fn mix_network(
        &mut self,
        track: Prepared,
        offset: Duration,
        paused: bool,
        plan: Option<Transition>,
    ) -> Result<Playback, String> {
        self.install(track, offset, paused, plan)?;
        self.index = None;
        self.playback = Arc::new(());
        self.control(Action::Status)
    }

    fn new_sink(&mut self) -> Result<AudioPlayer, String> {
        if self.output.is_none() {
            self.output = Some(
                DeviceSinkBuilder::open_default_sink()
                    .map_err(|_| "Не удалось открыть устройство вывода звука")?,
            );
        }
        let output = self.output.as_ref().expect("output was opened above");
        let sink = AudioPlayer::connect_new(output.mixer());
        sink.set_volume(output_gain(self.volume));
        Ok(sink)
    }

    pub fn preview(
        &mut self,
        a: &Clip,
        b: &Clip,
        start: u64,
        cue: u64,
        plan: Transition,
    ) -> Result<(), String> {
        let fragment = a.preview(b, start, cue, plan)?;
        let sink = self.new_sink()?;
        self.preview = None;
        sink.append(self.equalizer.process(fragment));
        self.preview = Some(sink);
        Ok(())
    }

    pub fn stop_preview(&mut self) {
        self.preview = None;
    }

    fn position(&self) -> Duration {
        let Some(sink) = &self.sink else {
            return Duration::ZERO;
        };
        let stalls = Duration::from_micros(self.stalls.load(Ordering::Relaxed));
        let position = self.offset + sink.get_pos().saturating_sub(stalls);
        self.duration.unwrap_or(position).min(position)
    }

    fn install(
        &mut self,
        track: Prepared,
        offset: Duration,
        paused: bool,
        plan: Option<Transition>,
    ) -> Result<(), String> {
        let duration = track.duration;
        let levels = track.wave.as_ref().map(|wave| wave.levels.clone());
        let stream = track.start()?;
        let sink = self.new_sink()?;
        if paused {
            sink.pause();
        }
        self.preview = None;
        self.outgoing = None;
        self.keylock = None;
        let plan = plan.and_then(|mut p| {
            let old = self.sink.as_ref()?;
            if !p.valid() || paused || old.is_paused() || old.empty() {
                return None;
            }
            if let Some(end) = self.duration {
                p.duration_ms = p
                    .duration_ms
                    .min(end.saturating_sub(self.position()).as_millis() as u64);
            }
            if let Some(end) = duration {
                let room = end.saturating_sub(offset).as_millis() as u64 / 2;
                p.duration_ms = p.duration_ms.min(room);
                p.fade_in_ms = p.fade_in_ms.map(|ms| ms.min(room));
            }
            p.position_clips(
                self.position().as_millis() as u64,
                offset.as_millis() as u64,
            );
            let lock = p.fit_beat();
            if !p.valid() || !self.deck.as_ref()?.finish(p.clone()) {
                return None;
            }
            self.keylock = lock;
            Some(p)
        });
        self.overlap_ms = plan.as_ref().map_or(0, |p| p.duration_ms);
        self.fade_in_ms = plan.as_ref().and_then(|p| p.fade_in_ms);
        if plan.is_some() {
            self.outgoing = self.sink.take();
        }
        self.sink = None;
        self.stalls = stream.stalls.clone();
        self.rhythm = Some(stream.rhythm.clone());
        self.levels = levels;
        self.offset = offset;
        let (deck, control) = flow::deck(stream, plan);
        sink.append(self.equalizer.process(deck));
        self.deck = Some(control);
        self.sink = Some(sink);
        self.duration = duration;
        Ok(())
    }

    pub fn control(&mut self, action: Action) -> Result<Playback, String> {
        let mut levels = Vec::new();
        match action {
            Action::Play(index) => self.start(index)?,
            Action::Mix {
                index,
                cue_ms,
                plan,
            } => self.start_local(index, cue_ms, Some(plan))?,
            Action::Toggle => match &self.sink {
                Some(sink) if sink.is_paused() => {
                    self.preview = None;
                    if let Some(old) = &self.outgoing {
                        old.play();
                    }
                    sink.play();
                }
                Some(sink) if !sink.empty() => {
                    if let Some(old) = &self.outgoing {
                        old.pause();
                    }
                    sink.pause();
                }
                _ if self.index.is_none() && self.sink.is_some() => {
                    return Err("Нажмите Play для повтора трека".into());
                }
                _ => self.start(self.index.unwrap_or(0))?,
            },
            Action::Stop => {
                self.preview = None;
                self.deck = None;
                self.outgoing = None;
                self.playback = Arc::new(());
                self.levels = None;
                self.rhythm = None;
                self.sink = None;
                self.index = None;
                self.duration = None;
            }
            Action::Next => self.start(self.index.map_or(0, |i| i + 1))?,
            Action::Previous => self.start(self.index.unwrap_or(0).saturating_sub(1))?,
            Action::Seek(ms) => {
                if let (Some(index), Some(sink), Some(duration)) =
                    (self.index, &self.sink, self.duration)
                {
                    let offset = Duration::from_millis(ms).min(duration);
                    let track = Prepared::open(&self.paths[index], offset)?;
                    self.install(track, offset, sink.is_paused(), None)?;
                }
            }
            Action::Volume(value) => {
                self.volume = value.min(100);
                for sink in self.sink.iter().chain(&self.outgoing).chain(&self.preview) {
                    sink.set_volume(output_gain(self.volume));
                }
            }
            Action::Status => {
                if let Some(queue) = &self.levels
                    && let Ok(mut queue) = queue.lock()
                {
                    levels.extend(queue.drain(..));
                }
            }
        }
        let position_ms = self.position().as_millis() as u64;
        if self.outgoing.as_ref().is_some_and(AudioPlayer::empty) {
            self.outgoing = None;
        }
        if self.sink.as_ref().is_none_or(AudioPlayer::empty)
            || (self.outgoing.is_none()
                && self.fade_in_ms.is_none_or(|ms| {
                    position_ms.saturating_sub(self.offset.as_millis() as u64) >= ms
                }))
        {
            self.outgoing = None;
            self.overlap_ms = 0;
            self.fade_in_ms = None;
            self.keylock = None;
        }
        Ok(Playback {
            index: self.index,
            ended: self.sink.as_ref().is_some_and(AudioPlayer::empty),
            playing: self
                .sink
                .as_ref()
                .is_some_and(|s| !s.is_paused() && !s.empty()),
            position_ms,
            rhythm: self
                .rhythm
                .as_ref()
                .and_then(|r| r.around(position_ms, self.offset.as_millis() as u64)),
            overlap_ms: self.overlap_ms,
            keylock: self.keylock,
            fade_in_ms: self.fade_in_ms,
            duration_ms: self.duration.map(|value| value.as_millis() as u64),
            volume: self.volume,
            levels,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn queue_preserves_order_and_filters_formats() {
        let mut player = Player::default();
        let tracks = player.add(vec!["Снег.MP3".into(), "art.png".into(), "Sea.flac".into()]);
        assert_eq!(tracks.len(), 2);
        assert_eq!(tracks[0].title, "Снег");
        assert_eq!(tracks[1].format, "FLAC");
        assert_eq!(player.paths.len(), 2);
    }

    #[test]
    fn invalid_selection_does_not_open_output_or_move_cursor() {
        let mut player = Player::default();
        assert!(player.control(Action::Next).is_err());
        player.add(vec!["missing-audio-file.wav".into()]);
        assert!(player.control(Action::Play(1)).is_err());
        assert!(player.control(Action::Play(0)).is_err());
        assert_eq!(player.index, None);
        assert!(player.output.is_none());
    }

    #[test]
    fn volume_is_bounded_before_first_play() {
        let mut player = Player::default();
        assert_eq!(player.control(Action::Status).unwrap().volume, 10);
        assert_eq!(output_gain(255), 0.5);
        assert_eq!(player.control(Action::Volume(230)).unwrap().volume, 100);
        assert_eq!(player.control(Action::Volume(0)).unwrap().volume, 0);
    }

    #[test]
    fn volume_increases_smoothly_from_a_quiet_first_step() {
        assert!(output_gain(1) > 0.0 && output_gain(1) < 0.00007);
        for percent in 1..100 {
            let ratio = output_gain(percent + 1) / output_gain(percent);
            let expected_db = if percent < 20 { 2.0 } else { 0.5 };
            assert!((20.0 * ratio.log10() - expected_db).abs() < 0.001);
        }
    }

    #[test]
    fn sink_applies_the_gain_and_keeps_the_display_percentage() {
        let (sink, _output) = AudioPlayer::new();
        let mut player = Player {
            sink: Some(sink),
            ..Player::default()
        };
        for (percent, gain) in [(100, 0.5), (20, 0.005), (0, 0.0), (10, 0.0005)] {
            assert_eq!(
                player.control(Action::Volume(percent)).unwrap().volume,
                percent
            );
            assert_eq!(player.sink.as_ref().unwrap().volume(), gain);
        }
    }
}
