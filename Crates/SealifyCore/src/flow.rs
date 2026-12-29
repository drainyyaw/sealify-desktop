use rodio::{Source, buffer::SamplesBuffer, nz};
use serde::Deserialize;
use std::{
    f32::consts::FRAC_PI_2,
    sync::{Arc, mpsc},
    time::Duration,
};
mod tempo;

#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum Effect {
    Crossfade,
    Bass,
    Echo,
    Filter,
    Vinyl,
    Reverb,
    Beat,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum Curve {
    Power,
    Linear,
    Smooth,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
enum Stem {
    #[default]
    Full,
    Vocals,
    Instrumental,
}

#[derive(Clone, Debug)]
struct StemAudio {
    samples: Arc<[f32]>,
    offset_ms: u64,
    rate: u32,
    keylocked: bool,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Transition {
    pub duration_ms: u64,
    pub(crate) fade_in_ms: Option<u64>,
    effect: Effect,
    curve: Curve,
    intensity: u8,
    rate: f32,
    #[serde(default)]
    preserve_pitch: bool,
    beat_start: Option<u64>,
    balance: f32,
    #[serde(default)]
    stem_out: Stem,
    #[serde(default)]
    stem_in: Stem,
    clip_out: Option<u64>,
    clip_in: Option<u64>,
    #[serde(skip)]
    audio: [Option<StemAudio>; 2],
}

impl Transition {
    pub fn bind_clips(&mut self, get: impl Fn(u64) -> Option<(u64, Clip)>) {
        for (i, token) in [self.clip_out, self.clip_in].into_iter().enumerate() {
            if let Some((offset, clip)) = token.and_then(&get) {
                self.audio[i] = clip.stem([self.stem_out, self.stem_in][i], offset);
                if i == 0 {
                    self.bind_beat(&clip, offset);
                }
            }
        }
    }

    pub(crate) fn position_clips(&mut self, start: u64, cue: u64) {
        for (audio, ms) in self.audio.iter_mut().zip([start, cue]) {
            if let Some(stem) = audio {
                if let Some(local) = ms.checked_sub(stem.offset_ms).filter(|&t| t < CLIP_MS) {
                    stem.offset_ms = local;
                } else {
                    *audio = None;
                }
            }
        }
    }

    fn fade_ms(&self, incoming: bool) -> u64 {
        if incoming {
            self.fade_in_ms.unwrap_or(self.duration_ms)
        } else {
            self.duration_ms
        }
    }

    pub fn valid(&self) -> bool {
        (150..=12000).contains(&self.duration_ms)
            && (150..=12000).contains(&self.fade_ms(true))
            && self.intensity <= 100
            && (0.92..=1.08).contains(&self.rate)
            && (-0.5..=0.5).contains(&self.balance)
    }
}

pub(crate) struct Output {
    tx: mpsc::Sender<Fade>,
    rate: u32,
    channels: u16,
}

impl Output {
    pub fn finish(&self, plan: Transition) -> bool {
        self.tx
            .send(Fade::new(plan, false, self.rate, self.channels))
            .is_ok()
    }
}

struct Delay {
    samples: Vec<f32>,
    pos: usize,
}

impl Delay {
    fn tick(&mut self, input: f32, feedback: f32) -> f32 {
        let delayed = self.samples[self.pos];
        self.samples[self.pos] = input + delayed * feedback;
        self.pos = (self.pos + 1) % self.samples.len();
        delayed
    }
}

struct Fade {
    plan: Transition,
    incoming: bool,
    frames: u64,
    end: u64,
    stem: Option<StemReader>,
    at: u64,
    amount: f32,
    bass_alpha: f32,
    low: [f32; 32],
    delays: Vec<Delay>,
}

struct StemReader {
    samples: Arc<[f32]>,
    position: f64,
    step: f64,
    ramp: f32,
}

impl StemReader {
    fn new(audio: StemAudio, frames: u64, rate: u32) -> Option<Self> {
        let position = (audio.offset_ms as f64 * f64::from(audio.rate) / 1000.).round();
        let step = f64::from(audio.rate) / f64::from(rate);
        if position + frames as f64 * step
            > (audio.samples.len() / 2) as f64 + 0.015 * f64::from(audio.rate)
        {
            return None;
        }
        Some(Self {
            samples: audio.samples,
            position,
            step,
            ramp: (frames as f32 * 0.2).min(rate as f32 * 0.02).max(1.),
        })
    }

    fn apply(&mut self, frame: &mut [f32], distance: u64, speed: f32) {
        let index = self.position as usize * 2;
        let f = self.position.fract() as f32;
        self.position += self.step * f64::from(speed);
        let t = (distance as f32 / self.ramp).min(1.);
        let weight = t * t * (3. - 2. * t);
        let sample = |i| self.samples.get(i).copied().unwrap_or(0.);
        let channel = |c| sample(index + c) * (1. - f) + sample(index + c + 2) * f;
        let stereo = [channel(0), channel(1)];
        let mono = frame.len() == 1;
        for (i, s) in frame.iter_mut().enumerate() {
            let target = if mono {
                (stereo[0] + stereo[1]) * 0.5
            } else {
                stereo.get(i).copied().unwrap_or(0.)
            };
            *s += (target - *s) * weight;
        }
    }
}

impl Fade {
    fn new(mut plan: Transition, incoming: bool, rate: u32, channels: u16) -> Self {
        let taps: &[usize] = match (incoming, plan.effect) {
            (false, Effect::Echo) => &[245],
            (false, Effect::Reverb) => &[31, 43, 59, 73],
            _ => &[],
        };
        let delays = taps
            .iter()
            .map(|ms| Delay {
                samples: vec![
                    0.;
                    (rate.min(192000) as usize * ms / 1000).max(1) * channels as usize
                ],
                pos: 0,
            })
            .collect();
        let frames = (u64::from(rate) * plan.fade_ms(incoming) / 1000).max(1);
        let span = if incoming {
            frames.max(u64::from(rate) * plan.duration_ms / 1000)
        } else {
            frames
        };
        let stem = plan.audio[usize::from(incoming)]
            .take()
            .and_then(|audio| StemReader::new(audio, span, rate));
        plan.audio = [None, None];
        Self {
            incoming,
            frames,
            end: if stem.is_some() { span } else { frames },
            stem,
            at: 0,
            amount: f32::from(plan.intensity) / 100.,
            bass_alpha: 1. - (-std::f32::consts::TAU * 180. / rate as f32).exp(),
            low: [0.; 32],
            delays,
            plan,
        }
    }

    fn apply(&mut self, frame: &mut [f32]) -> f32 {
        let t = (self.at as f32 / self.frames as f32).min(1.);
        let speed = match self.plan.effect {
            Effect::Vinyl if !self.incoming => 1. - self.amount * t * t,
            Effect::Beat if !self.incoming && !self.plan.preserve_pitch => self.plan.rate,
            _ => 1.,
        };
        if let Some(stem) = &mut self.stem {
            stem.apply(
                frame,
                if self.incoming {
                    self.end - self.at - 1
                } else {
                    self.at
                },
                speed,
            );
        }
        self.at += 1;
        let x = if self.incoming { t } else { 1. - t };
        let gain = match self.plan.curve {
            Curve::Linear => x,
            Curve::Power => (x * FRAC_PI_2).sin(),
            Curve::Smooth => x * x * (3. - 2. * x),
        };
        let trim = if self.incoming {
            self.plan.balance
        } else {
            -self.plan.balance
        };
        let gain = gain * (1. - trim.max(0.) * 4. * x * (1. - x));
        let wet = self.amount * (1. - x);
        for (c, sample) in frame.iter_mut().enumerate() {
            let dry = *sample;
            match self.plan.effect {
                Effect::Bass => {
                    self.low[c] += self.bass_alpha * (dry - self.low[c]);
                    *sample -= self.low[c] * self.amount * ((0.65 - x) * 4.).clamp(0., 1.);
                }
                Effect::Filter => {
                    let alpha = self.bass_alpha + (1. - self.bass_alpha) * x.powi(5);
                    self.low[c] += alpha * (dry - self.low[c]);
                    *sample += self.amount * (self.low[c] - dry);
                }
                Effect::Echo | Effect::Reverb if !self.incoming => {
                    let feedback = if self.plan.effect == Effect::Echo {
                        0.46
                    } else {
                        0.72
                    };
                    let reflections: f32 =
                        self.delays.iter_mut().map(|d| d.tick(dry, feedback)).sum();
                    *sample = dry * (1. - wet) + wet * reflections / self.delays.len() as f32;
                }
                _ => {}
            }
            *sample *= gain;
        }
        speed
    }
}

pub(crate) struct Deck<S> {
    source: S,
    rx: mpsc::Receiver<Fade>,
    fade: Option<Fade>,
    frame: [f32; 32],
    current: [f32; 32],
    next: [f32; 32],
    fraction: f32,
    channel: usize,
    channels: usize,
    check: u8,
}

pub(crate) fn deck<S: Source>(source: S, plan: Option<Transition>) -> (Deck<S>, Output) {
    let (tx, rx) = mpsc::channel();
    let rate = source.sample_rate().get();
    let channels = source.channels().get();
    let fade = plan.map(|p| Fade::new(p, true, rate, channels));
    let input = Deck {
        source,
        rx,
        fade,
        frame: [0.; 32],
        current: [0.; 32],
        next: [0.; 32],
        fraction: 2.,
        channel: 0,
        channels: usize::from(channels),
        check: 0,
    };
    (input, Output { tx, rate, channels })
}

impl<S: Source> Iterator for Deck<S> {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        if self.channel == 0 {
            if self.check == 0
                && let Ok(fade) = self.rx.try_recv()
            {
                self.fade = Some(fade);
            }
            self.check = (self.check + 1) % 32;
            if let Some(fade) = &self.fade
                && fade.at >= fade.end
            {
                if !fade.incoming {
                    return None;
                }
                self.fade = None;
            }
            let resample = self.fade.as_ref().is_some_and(|f| {
                !f.incoming
                    && (f.plan.effect == Effect::Vinyl
                        || f.plan.effect == Effect::Beat && !f.plan.preserve_pitch)
            });
            let frame = &mut self.frame[..self.channels];
            if resample {
                while self.fraction >= 1. {
                    self.fraction -= 1.;
                    for i in 0..self.channels {
                        self.current[i] = self.next[i];
                        self.next[i] = self.source.next().unwrap_or(0.);
                    }
                }
                for (i, s) in frame.iter_mut().enumerate() {
                    *s = self.current[i] + self.fraction * (self.next[i] - self.current[i]);
                }
            } else {
                for s in &mut *frame {
                    *s = self.source.next()?;
                }
            }
            if let Some(fade) = &mut self.fade {
                let step = fade.apply(frame);
                if resample {
                    self.fraction += step;
                }
            }
        }
        let sample = self.frame[self.channel];
        self.channel = (self.channel + 1) % self.channels;
        Some(sample)
    }
}

impl<S: Source> Source for Deck<S> {
    fn channels(&self) -> rodio::ChannelCount {
        self.source.channels()
    }
    fn sample_rate(&self) -> rodio::SampleRate {
        self.source.sample_rate()
    }
    fn total_duration(&self) -> Option<Duration> {
        self.source.total_duration()
    }
    fn current_span_len(&self) -> Option<usize> {
        self.source.current_span_len()
    }
}

pub const CLIP_RATE: u32 = 48_000;
pub const CLIP_MS: u64 = 18000;

#[derive(Clone)]
pub struct Clip {
    mix: SamplesBuffer,
    len: usize,
    split: Option<[Arc<[f32]>; 2]>,
    beat: Arc<tempo::BeatSource>,
}

impl Clip {
    #[cfg(test)]
    pub(crate) fn new(samples: Vec<f32>) -> Self {
        Self::at_rate(samples, CLIP_RATE)
    }

    fn at_rate(samples: Vec<f32>, rate: u32) -> Self {
        Self {
            len: samples.len(),
            mix: SamplesBuffer::new(nz!(2), rodio::SampleRate::new(rate).unwrap(), samples),
            split: None,
            beat: Arc::default(),
        }
    }

    pub(crate) fn from_source(
        mut input: impl Iterator<Item = f32>,
        channels: u16,
        rate: u32,
    ) -> Self {
        use audioadapter_buffers::direct::InterleavedSlice;
        use rubato::{Fft, FixedSync, Resampler};
        if !(8000..=192000).contains(&rate) || !(1..=32).contains(&channels) {
            return Self::at_rate(Vec::new(), CLIP_RATE);
        }
        let count = (u64::from(rate) * CLIP_MS / 1000) as usize;
        let mut stereo = Vec::with_capacity(2 * count);
        let clean = |s: f32| if s.is_finite() { s } else { 0. };
        for _ in 0..count {
            let Some(left) = input.next() else { break };
            let right = if channels == 1 {
                left
            } else {
                let Some(right) = input.next() else { break };
                if channels > 2 && input.nth(usize::from(channels - 3)).is_none() {
                    break;
                }
                right
            };
            stereo.extend([clean(left), clean(right)]);
        }
        // A native-rate residual retains the original transients and high band.
        if matches!(rate, 44_100 | CLIP_RATE) {
            return Self::at_rate(stereo, rate);
        }
        let frames = stereo.len() / 2;
        let resample = || {
            let audio = InterleavedSlice::new(&stereo, 2, frames).ok()?;
            let mut converter =
                Fft::<f32>::new(rate as usize, CLIP_RATE as usize, 1024, 2, FixedSync::Both)
                    .ok()?;
            let mut out = converter
                .process_all(&audio, frames, None)
                .ok()?
                .take_data();
            out.truncate(2 * (frames * CLIP_RATE as usize / rate as usize));
            Some(out)
        };
        Self::at_rate(
            if frames == 0 {
                Vec::new()
            } else {
                resample().unwrap_or_default()
            },
            CLIP_RATE,
        )
    }

    pub fn sample_rate(&self) -> u32 {
        self.mix.sample_rate().get()
    }

    pub fn samples(&self) -> impl Iterator<Item = f32> + use<> {
        self.mix.clone()
    }

    pub fn separate(&mut self, vocals: Vec<f32>) -> Result<(), &'static str> {
        if vocals.len() != self.len
            || vocals.is_empty()
            || !vocals.len().is_multiple_of(2)
            || vocals.iter().any(|v| !v.is_finite() || v.abs() > 8.)
        {
            return Err("Некорректные данные вокала");
        }
        let backing = self.samples().zip(&vocals).map(|(x, v)| x - v).collect();
        self.split = Some([vocals.into(), backing]);
        Ok(())
    }

    fn stem(&self, stem: Stem, offset_ms: u64) -> Option<StemAudio> {
        let index = match stem {
            Stem::Full => return None,
            Stem::Vocals => 0,
            Stem::Instrumental => 1,
        };
        Some(StemAudio {
            samples: self.split.as_ref()?[index].clone(),
            offset_ms,
            rate: self.sample_rate(),
            keylocked: false,
        })
    }

    pub fn stem_levels(&self) -> Option<[Vec<f32>; 2]> {
        Some(
            self.split
                .as_ref()?
                .each_ref()
                .map(|pcm| self.measure(pcm.iter().copied())),
        )
    }

    pub fn levels(&self) -> Vec<f32> {
        self.measure(self.samples())
    }

    fn measure(&self, samples: impl Iterator<Item = f32>) -> Vec<f32> {
        let mut result = Vec::new();
        let mut sum = 0.;
        let step = self.sample_rate() as usize * 2 / 100;
        for (i, sample) in samples.enumerate() {
            sum += sample * sample;
            if (i + 1) % step == 0 {
                result.push((sum / step as f32).sqrt());
                sum = 0.;
            }
        }
        result
    }

    pub(crate) fn preview(
        &self,
        other: &Self,
        start: u64,
        cue: u64,
        mut plan: Transition,
    ) -> Result<impl Source + Send + use<>, String> {
        if !plan.valid() || start >= CLIP_MS || cue >= CLIP_MS {
            return Err("Недопустимые параметры перехода".into());
        }
        let span = plan.duration_ms.max(plan.fade_ms(true));
        let slice = |clip: &Clip, ms, needed| {
            let mut source = clip.mix.clone();
            source
                .try_seek(Duration::from_millis(ms))
                .map_err(|_| "Не удалось выбрать фрагмент")?;
            if source.total_duration().unwrap_or_default() + Duration::from_millis(15)
                < Duration::from_millis(ms + needed)
            {
                return Err("Не хватает аудио. Уменьшите длительность перехода.");
            }
            Ok(source)
        };
        plan.audio = [
            self.stem(plan.stem_out, start),
            other.stem(plan.stem_in, cue),
        ];
        if (plan.stem_out != Stem::Full && plan.audio[0].is_none())
            || (plan.stem_in != Stem::Full && plan.audio[1].is_none())
        {
            return Err("Разделение дорожек ещё не завершено.".into());
        }
        if plan.needs_beat() {
            if plan.beat_start != Some(start) || !plan.bind_beat(self, 0) {
                return Err("Не удалось подготовить переход с сохранением тональности.".into());
            }
            if let Some(beat) = &mut plan.audio[0] {
                beat.offset_ms = 0;
            }
        }
        let (first, handle) = deck(slice(self, start, plan.duration_ms)?, None);
        handle.finish(plan.clone());
        let (second, _) = deck(slice(other, cue, span)?, Some(plan));
        Ok(first.mix(second).take_duration(Duration::from_millis(span)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn linear() -> Transition {
        Transition {
            duration_ms: 500,
            fade_in_ms: None,
            effect: Effect::Crossfade,
            curve: Curve::Linear,
            intensity: 0,
            rate: 1.,
            preserve_pitch: false,
            beat_start: None,
            balance: 0.,
            stem_out: Stem::Full,
            stem_in: Stem::Full,
            clip_out: None,
            clip_in: None,
            audio: [None, None],
        }
    }

    #[test]
    fn native_stems_reconstruct_stereo_and_keep_the_upper_band() {
        for rate in [44_100, 48_000] {
            let mut mix = Vec::new();
            let mut voice = Vec::new();
            for i in 0..rate {
                let phase = std::f64::consts::TAU * i as f64 / f64::from(rate);
                let high = (15_000. * phase).sin() as f32 * 0.45;
                let low = (440. * phase).sin() as f32 * 0.65;
                mix.extend([low + high, low - high]);
                voice.extend([low, low]);
            }
            let mut clip = Clip::from_source(mix.iter().copied(), 2, rate);
            assert_eq!(clip.sample_rate(), rate);
            assert_eq!(clip.levels().len(), 100);
            assert!(clip.samples().eq(mix.iter().copied()));
            clip.separate(voice).unwrap();
            let [vocals, backing] = clip.split.as_ref().unwrap();
            for (i, sample) in mix.iter().enumerate() {
                assert!((sample - (vocals[i] + backing[i])).abs() < 2e-7);
            }
            let mut reader =
                StemReader::new(clip.stem(Stem::Instrumental, 0).unwrap(), rate.into(), rate)
                    .unwrap();
            let mut frame = [0.25; 2];
            reader.apply(&mut frame, u64::from(rate / 50), 1.);
            assert_eq!(frame, [0., 0.]);
            reader.apply(&mut frame, u64::from(rate / 50 + 1), 1.);
            assert!(frame[0] > 0.3 && frame[1] < -0.3);
        }
    }

    #[test]
    fn resampled_excerpts_keep_clock_and_reject_ultrasonic_aliases() {
        let input = (0..96_000).flat_map(|i| {
            let t = std::f64::consts::TAU * f64::from(i) / 96_000.;
            [(15_000. * t).sin() as f32, (33_000. * t).sin() as f32]
        });
        let clip = Clip::from_source(input, 2, 96_000);
        assert_eq!(clip.sample_rate(), 48_000);
        assert_eq!(clip.levels().len(), 100);
        let pcm: Vec<_> = clip.samples().collect();
        let frames = &pcm.as_chunks::<2>().0[1000..47000];
        assert!(frames.iter().all(|s| s[1].abs() < 0.001));
        assert!(frames.iter().any(|s| s[0].abs() > 0.99));
    }

    #[test]
    fn keylock_uses_selected_stem_at_44100_and_rejects_unrendered_stems() {
        let mut clip = Clip::at_rate(vec![0.5; 88_200], 44_100);
        clip.separate(vec![0.; 88_200]).unwrap();
        let mut plan = Transition {
            effect: Effect::Beat,
            rate: 1.04,
            preserve_pitch: true,
            beat_start: Some(100),
            clip_out: Some(7),
            stem_out: Stem::Vocals,
            ..linear()
        };
        plan.bind_clips(|_| Some((0, clip.clone())));
        assert_eq!(plan.fit_beat(), Some(false));
        clip.prepare_beat(&plan).unwrap();
        plan.bind_clips(|_| Some((0, clip.clone())));
        plan.position_clips(100, 0);
        assert_eq!(plan.fit_beat(), Some(true));
        let audio = plan.audio[0].as_ref().unwrap();
        assert_eq!(audio.rate, 44_100);
        assert!(audio.samples.iter().all(|s| s.abs() < 1e-6));
        plan.stem_out = Stem::Instrumental;
        plan.bind_clips(|_| Some((0, clip.clone())));
        assert_eq!(plan.fit_beat(), Some(false));
    }

    #[test]
    fn keylock_preserves_a4_in_preview_and_after_a_late_deck_handoff() {
        let pcm = (0..96_000)
            .flat_map(|i| {
                let sample = (std::f32::consts::TAU * 440. * i as f32 / 48000.).sin() * 0.5;
                [sample, sample]
            })
            .collect();
        let clip = Clip::new(pcm);
        let silent = Clip::new(vec![0.; 96000]);
        let mut plan = Transition {
            duration_ms: 1000,
            effect: Effect::Beat,
            preserve_pitch: true,
            beat_start: Some(250),
            rate: 125. / 120.,
            clip_out: Some(1),
            ..linear()
        };
        assert!(clip.preview(&silent, 250, 0, plan.clone()).is_err());
        clip.prepare_beat(&plan).unwrap();
        let check = |samples: Vec<f32>, hz: usize| {
            let mono: Vec<_> = samples
                .into_iter()
                .step_by(2)
                .skip(hz / 5)
                .take(hz / 2)
                .collect();
            let crossings = mono.windows(2).filter(|x| x[0] <= 0. && x[1] > 0.).count();
            assert!(crossings.abs_diff(220) <= 1, "{} Hz", 2 * crossings);
        };
        check(
            clip.preview(&silent, 250, 0, plan.clone())
                .unwrap()
                .collect(),
            CLIP_RATE as usize,
        );
        plan.duration_ms -= 50;
        plan.bind_clips(|_| Some((1000, clip.clone())));
        plan.position_clips(1300, 0);
        assert_eq!(plan.fit_beat(), Some(true));
        assert!(plan.duration_ms.abs_diff(950) <= 8);
        let (first, handle) = deck(
            SamplesBuffer::new(nz!(2), nz!(48000), vec![0.; 96000]),
            None,
        );
        assert!(handle.finish(plan));
        check(first.collect(), 48000);
    }

    #[test]
    fn missed_keylock_uses_original_pitch_and_late_start_trims_to_pcm() {
        let mut plan = Transition {
            effect: Effect::Beat,
            preserve_pitch: true,
            rate: 0.96,
            ..linear()
        };
        assert_eq!(plan.fit_beat(), Some(false));
        let mut fade = Fade::new(plan.clone(), false, 48000, 2);
        assert_eq!(fade.apply(&mut [0.5; 2]), 1.);
        plan.audio[0] = Some(StemAudio {
            samples: vec![0.25; 48000].into(),
            offset_ms: 100,
            rate: 48000,
            keylocked: true,
        });
        assert_eq!(plan.fit_beat(), Some(true));
        assert_eq!(plan.duration_ms, 400);
        plan.audio[0].as_mut().unwrap().offset_ms = 390;
        assert_eq!(plan.fit_beat(), Some(false));
        assert!(plan.audio[0].is_none());
    }

    #[test]
    fn isolated_stereo_in_preview_and_live_mix_returns_to_original_audio() {
        let mut a = Clip::new(vec![0.75; 192000]);
        let mut b = Clip::new(vec![0.5; 192000]);
        let mut plan = Transition {
            duration_ms: 1000,
            fade_in_ms: Some(500),
            stem_out: Stem::Instrumental,
            stem_in: Stem::Vocals,
            clip_out: Some(1),
            clip_in: Some(2),
            ..linear()
        };
        assert!(a.preview(&b, 500, 500, plan.clone()).is_err());
        assert!(a.separate(vec![f32::NAN; 192000]).is_err());
        assert!(a.separate(vec![0.; 24]).is_err());
        a.separate([vec![0.; 48000], vec![0.25; 144000]].concat())
            .unwrap();
        b.separate([vec![0.; 48000], [0.125, 0.25].repeat(72000)].concat())
            .unwrap();
        let preview: Vec<_> = a.preview(&b, 500, 500, plan.clone()).unwrap().collect();
        assert_eq!(preview[0], 0.75);
        assert!((preview[48000] - 0.375).abs() < 0.001);
        assert!((preview[48001] - 0.5).abs() < 0.001);
        assert!((preview[95996] - 0.5).abs() < 0.001);
        plan.bind_clips(|id| {
            Some(if id == 1 {
                (9500, a.clone())
            } else {
                (2000, b.clone())
            })
        });
        plan.position_clips(10000, 2500);
        let (first, output) = deck(
            SamplesBuffer::new(nz!(2), nz!(48000), vec![0.75; 192000]),
            None,
        );
        let (second, _) = deck(
            SamplesBuffer::new(nz!(2), nz!(44100), vec![0.5; 176400]),
            Some(plan.clone()),
        );
        assert!(output.finish(plan.clone()));
        let outgoing: Vec<_> = first.collect();
        let incoming: Vec<_> = second.collect();
        assert_eq!(outgoing.len(), 96000);
        assert_eq!(outgoing[48000], 0.25);
        assert_eq!(&incoming[44100..44102], &[0.125, 0.25]);
        assert_eq!(&incoming[66150..66152], &[0.125, 0.25]);
        assert!(incoming[88198..].iter().all(|s| *s == 0.5));
        plan.stem_out = Stem::Vocals;
        plan.stem_in = Stem::Instrumental;
        let inverse: Vec<_> = a.preview(&b, 500, 500, plan).unwrap().collect();
        assert!((inverse[48000] - 0.5).abs() < 0.001);
        assert!((inverse[48001] - 0.375).abs() < 0.001);
    }

    #[test]
    fn preview_uses_both_cues_and_leaves_cached_clips_untouched() {
        let plan = linear();
        let frames = CLIP_RATE as usize;
        let clip = |level| Clip::new([vec![0.; frames], vec![level; frames]].concat());
        let (left, right) = (clip(0.2), clip(0.8));
        let samples = left
            .preview(&right, 500, 500, plan.clone())
            .unwrap()
            .collect::<Vec<_>>();
        assert!((samples[0] - 0.2).abs() < 0.001);
        assert!((samples[frames / 2] - 0.5).abs() < 0.001);
        assert!((samples[frames - 2] - 0.8).abs() < 0.001);
        assert!(left.preview(&right, 501, 990, plan.clone()).is_err());
        assert!(
            left.preview(
                &right,
                0,
                0,
                Transition {
                    duration_ms: 0,
                    ..plan
                }
            )
            .is_err()
        );
        assert_eq!(left.levels()[0], 0.);
    }

    #[test]
    fn different_lengths_use_separate_clocks_in_both_directions() {
        let mut plan = linear();
        for (out_ms, in_ms) in [(500, 1000), (1000, 500)] {
            plan.duration_ms = out_ms;
            plan.fade_in_ms = Some(in_ms);
            let (first, output) = deck(
                SamplesBuffer::new(nz!(2), nz!(48000), vec![1.; 192000]),
                None,
            );
            let (second, _) = deck(
                SamplesBuffer::new(nz!(2), nz!(44100), vec![1.; 176400]),
                Some(plan.clone()),
            );
            assert!(output.finish(plan.clone()));
            let first: Vec<_> = first.collect();
            let second: Vec<_> = second.collect();
            assert_eq!(first.len(), 96 * out_ms as usize);
            assert!((first[first.len() / 2] - 0.5).abs() < 0.001);
            let full = 44100 * 2 * in_ms as usize / 1000;
            assert!((second[full / 2] - 0.5).abs() < 0.001);
            assert_eq!(second[full], 1.);
            let a = Clip::new(vec![0.2; 96 * out_ms as usize]);
            let b = Clip::new(vec![0.8; 96000]);
            let mix: Vec<_> = a.preview(&b, 0, 0, plan.clone()).unwrap().collect();
            assert!(mix.len().abs_diff(96000) < 8);
            let expected = if in_ms > out_ms { 0.6 } else { 0.85 };
            assert!((mix[72000] - expected).abs() < 0.001);
        }
        for ms in [0, 149, 12001, u64::MAX] {
            assert!(
                !Transition {
                    fade_in_ms: Some(ms),
                    ..plan.clone()
                }
                .valid()
            );
        }
    }

    #[test]
    fn mixed_decks_have_frame_aligned_envelopes_and_a_finite_tail() {
        for effect in [
            Effect::Crossfade,
            Effect::Bass,
            Effect::Echo,
            Effect::Reverb,
            Effect::Filter,
            Effect::Vinyl,
            Effect::Beat,
        ] {
            let plan = Transition {
                duration_ms: 500,
                fade_in_ms: None,
                effect,
                curve: Curve::Power,
                intensity: 80,
                ..linear()
            };
            let music = || SamplesBuffer::new(nz!(2), nz!(1000), vec![0.5; 2400]);
            let (a, handle) = deck(music(), None);
            assert!(handle.finish(plan.clone()));
            let (b, _) = deck(music(), Some(plan));
            let a: Vec<_> = a.collect();
            let b: Vec<_> = b.collect();
            assert_eq!(a.len(), 1000);
            assert_eq!(a[0], 0.5);
            assert_eq!(b.len(), 2400);
            assert_eq!(b[0], 0.);
            assert_eq!(b[1000], 0.5);
            assert!(a[999].abs() < 0.01);
            assert!(
                a.as_chunks::<2>()
                    .0
                    .iter()
                    .chain(b.as_chunks::<2>().0)
                    .all(|p| p[0] == p[1] && p[0].is_finite())
            );
            if effect == Effect::Crossfade {
                assert!((a[500].powi(2) + b[500].powi(2) - 0.25).abs() < 0.0001);
            }
        }
    }
}
