use portable_atomic::AtomicU128;
use rodio::Source;
use serde::{Deserialize, Serialize};
use std::{
    f64::consts::{SQRT_2, TAU},
    sync::{Arc, atomic::Ordering},
    time::Duration,
};

const HZ: [f64; 10] = [
    31.0, 62.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0,
];

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Serialize)]
pub struct Equalizer {
    pub enabled: bool,
    pub bands: [f64; 10],
    pub preamp: i8,
}

impl Equalizer {
    pub fn valid(&self) -> bool {
        (-12..=6).contains(&self.preamp)
            && self.bands.iter().all(|db| {
                (-12.0..=12.0).contains(db) && (db * 10.0 - (db * 10.0).round()).abs() < 1e-8
            })
    }

    fn packed(self) -> u128 {
        if !self.enabled || !self.valid() {
            return 0;
        }
        let mut levels = [0; 16];
        for (slot, db) in levels.iter_mut().zip(self.bands) {
            *slot = (db * 10.0).round() as i8 as u8;
        }
        levels[10] = (self.preamp * 10) as u8;
        u128::from_le_bytes(levels)
    }
}

#[derive(Default)]
pub(super) struct Control(Arc<AtomicU128>);

impl Control {
    pub fn set(&self, eq: Equalizer) {
        self.0.store(eq.packed(), Ordering::Relaxed);
    }

    pub fn process<S: Source>(&self, source: S) -> impl Source + use<S> {
        let word = self.0.load(Ordering::Relaxed);
        let rate = source.sample_rate().get();
        let params = Parameters::new(word, rate);
        Filtered {
            states: vec![[Delay::default(); 10]; usize::from(source.channels().get())],
            source,
            control: self.0.clone(),
            word,
            current: params,
            target: params,
            channel: 0,
            until_check: 0,
            ramp: 0,
        }
    }
}

#[derive(Default, Clone, Copy)]
struct Delay {
    z1: f64,
    z2: f64,
}

#[derive(Default, Clone, Copy)]
struct Peak {
    a1: f64,
    a2: f64,
    gain: f64,
}

impl Peak {
    fn new(hz: f64, db: f64, rate: u32) -> Self {
        if hz * 2.0 >= f64::from(rate) {
            return Self::default();
        }
        let (sin, cos) = (TAU * hz / f64::from(rate)).sin_cos();
        let alpha = sin / (2.0 * SQRT_2);
        let a = 10_f64.powf(db / 40.0);
        let norm = 1.0 / (1.0 + alpha / a);
        Self {
            a1: -2.0 * cos * norm,
            a2: (1.0 - alpha / a) * norm,
            gain: alpha * (a - 1.0 / a) * norm,
        }
    }

    fn sample(self, input: f64, delay: &mut Delay) -> f64 {
        let band = input + delay.z1;
        delay.z1 = delay.z2 - self.a1 * band;
        delay.z2 = -input - self.a2 * band;
        input + self.gain * band
    }
}

#[derive(Clone, Copy)]
struct Parameters {
    peaks: [Peak; 10],
    level: f64,
}

impl Parameters {
    fn new(word: u128, rate: u32) -> Self {
        let levels = word.to_le_bytes();
        let db = |index: usize| f64::from(levels[index] as i8) / 10.0;
        Self {
            peaks: std::array::from_fn(|i| Peak::new(HZ[i], db(i), rate)),
            level: 10_f64.powf(db(10) / 20.0),
        }
    }

    fn approach(&mut self, target: &Self, step: f64) {
        self.level += (target.level - self.level) * step;
        for (p, end) in self.peaks.iter_mut().zip(&target.peaks) {
            p.gain += (end.gain - p.gain) * step;
            p.a1 += (end.a1 - p.a1) * step;
            p.a2 += (end.a2 - p.a2) * step;
        }
    }
}

struct Filtered<S> {
    source: S,
    control: Arc<AtomicU128>,
    states: Vec<[Delay; 10]>,
    channel: usize,
    word: u128,
    until_check: u8,
    ramp: u32,
    current: Parameters,
    target: Parameters,
}

impl<S: Source> Filtered<S> {
    fn begin_frame(&mut self) {
        if self.until_check == 0 {
            self.until_check = 64;
            let word = self.control.load(Ordering::Relaxed);
            if self.word != word {
                self.word = word;
                self.target = Parameters::new(word, self.source.sample_rate().get());
                self.ramp = (self.source.sample_rate().get() / 50).max(1);
            }
        }
        self.until_check -= 1;
        if self.ramp > 0 {
            self.current
                .approach(&self.target, 1.0 / f64::from(self.ramp));
            self.ramp -= 1;
            if self.ramp == 0 {
                self.current = self.target;
                if self.word == 0 {
                    self.states.fill([Delay::default(); 10]);
                }
            }
        }
    }
}

impl<S: Source> Iterator for Filtered<S> {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        let input = self.source.next()?;
        if self.channel == 0 {
            self.begin_frame();
        }
        let channel = self.channel;
        self.channel += 1;
        if self.channel == self.states.len() {
            self.channel = 0;
        }
        if self.word == 0 && self.ramp == 0 {
            return Some(input);
        }
        let mut sample = f64::from(input) * self.current.level;
        for (peak, delay) in self.current.peaks.iter().zip(&mut self.states[channel]) {
            sample = peak.sample(sample, delay);
        }
        let excess = sample.abs() - 1.6;
        if excess > 0.0 {
            sample = sample.signum() * (2.0 - 0.16 / (0.4 + excess));
        }
        Some(sample as f32)
    }
}

impl<S: Source> Source for Filtered<S> {
    fn current_span_len(&self) -> Option<usize> {
        self.source.current_span_len()
    }
    fn channels(&self) -> rodio::ChannelCount {
        self.source.channels()
    }
    fn sample_rate(&self) -> rodio::SampleRate {
        self.source.sample_rate()
    }
    fn total_duration(&self) -> Option<Duration> {
        self.source.total_duration()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rodio::{buffer::SamplesBuffer, nz};

    #[test]
    fn minimum_levels_are_distinct_from_bypass() {
        let eq = Equalizer {
            enabled: true,
            bands: [-12.0; 10],
            preamp: -12,
        };
        assert_ne!(eq.packed(), 0);
        assert_eq!(
            Equalizer {
                enabled: false,
                ..eq
            }
            .packed(),
            0
        );
        assert_eq!(
            Equalizer {
                enabled: true,
                ..Default::default()
            }
            .packed(),
            0
        );
        assert_eq!(Equalizer { preamp: 7, ..eq }.packed(), 0);
    }

    #[test]
    fn tenths_round_trip_in_every_band_without_leaking_into_neighbors() {
        let mut eq = Equalizer {
            enabled: true,
            ..Default::default()
        };
        for band in 0..10 {
            for tenth in -120..=120 {
                eq.bands[band] = f64::from(tenth) / 10.0;
                let word = eq.packed();
                assert_eq!(word == 0, tenth == 0);
                let params = Parameters::new(word, 48000);
                assert_eq!(params.level, 1.0);
                for (i, peak) in params.peaks.iter().enumerate() {
                    assert_eq!(peak.gain, Peak::new(HZ[i], eq.bands[i], 48000).gain);
                }
            }
            eq.bands[band] = 0.0;
        }
        for bad in [f64::NAN, f64::INFINITY, -12.1, 12.1, 0.01] {
            eq.bands[3] = bad;
            assert!(!eq.valid());
            assert_eq!(eq.packed(), 0);
        }
    }

    #[test]
    fn live_preamp_ramps_both_channels_then_returns_to_exact_bypass() {
        let control = Control::default();
        let source = SamplesBuffer::new(nz!(2), nz!(48000), vec![0.25; 6000]);
        let mut stream = control.process(source);
        assert_eq!(stream.channels().get(), 2);
        assert_eq!(stream.sample_rate().get(), 48000);
        let mut eq = Equalizer {
            enabled: true,
            preamp: -6,
            ..Default::default()
        };
        let mut last = 0.25_f32;
        for frame in 0..3000 {
            if frame == 7 {
                control.set(eq);
            }
            if frame == 1500 {
                eq.enabled = false;
                control.set(eq);
            }
            let left = stream.next().unwrap();
            assert_eq!(stream.next(), Some(left));
            assert!((last - left).abs() < 0.001);
            if frame == 1200 {
                assert!((left - 0.1253).abs() < 0.0001);
            }
            if frame > 2600 {
                assert_eq!(left, 0.25);
            }
            last = left;
        }
        assert_eq!(stream.next(), None);
    }

    #[test]
    fn boost_and_cut_are_frequency_selective_with_no_channel_bleed() {
        for db in [6.0, -6.0, 0.1, -0.1, 2.7, -3.4] {
            let control = Control::default();
            let mut eq = Equalizer {
                enabled: true,
                ..Default::default()
            };
            eq.bands[5] = db;
            control.set(eq);
            for hz in [100.0, 1000.0, 10000.0] {
                let data: Vec<_> = (0..4800)
                    .flat_map(|i| [0.1 * (TAU * hz * f64::from(i) / 48000.0).sin() as f32, 0.0])
                    .collect();
                let output: Vec<_> = control
                    .process(SamplesBuffer::new(nz!(2), nz!(48000), data))
                    .skip(4800)
                    .collect();
                assert!(output.iter().skip(1).step_by(2).all(|&x| x == 0.0));
                let ratio = (output.iter().map(|x| x * x).sum::<f32>() / 12.0).sqrt();
                let (expected, tolerance) = if hz == 1000.0 {
                    (db as f32, 0.005)
                } else {
                    (0.0, 0.1)
                };
                assert!((20.0 * ratio.log10() - expected).abs() < tolerance);
            }
        }
    }

    #[test]
    fn low_rate_skips_high_bands_and_extreme_settings_stay_bounded() {
        let control = Control::default();
        let mut eq = Equalizer {
            enabled: true,
            ..Default::default()
        };
        eq.bands[9] = 12.0;
        control.set(eq);
        let data = vec![0.5; 1000];
        assert!(
            control
                .process(SamplesBuffer::new(nz!(1), nz!(22050), data.clone()))
                .eq(data)
        );
        eq.bands = [12.0; 10];
        eq.preamp = 6;
        control.set(eq);
        let output = control.process(SamplesBuffer::new(nz!(1), nz!(44100), vec![1.0; 5000]));
        assert!(output.into_iter().all(|v| v.abs() <= 2.0));
    }
}
