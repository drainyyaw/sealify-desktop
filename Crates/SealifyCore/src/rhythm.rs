use std::{
    collections::VecDeque,
    f32::consts::TAU,
    sync::{Arc, Mutex},
};
use symphonia_core::dsp::{complex::Complex, fft::Fft};

const SIZE: usize = 512;
const BINS: usize = SIZE / 2;
const HISTORY: usize = 9;

pub type Hit = (u64, u8, u8, i8);

#[derive(Default)]
struct Events {
    until: u64,
    hits: VecDeque<Hit>,
}

#[derive(Clone, Default)]
pub(crate) struct Rhythm(Arc<Mutex<Events>>);

impl Rhythm {
    pub fn around(&self, position: u64, offset: u64) -> Option<Vec<Hit>> {
        let head = position.saturating_sub(offset);
        let mut data = self.0.lock().ok()?;
        if head > data.until || data.until == 0 {
            return None;
        }
        while data.hits.front().is_some_and(|h| h.0 + 900 < head) {
            data.hits.pop_front();
        }
        Some(
            data.hits
                .iter()
                .take_while(|h| h.0 <= head + 400)
                .map(|&(ms, k, s, d)| (ms + offset, k, s, d))
                .collect(),
        )
    }
}

pub(crate) struct Analyzer {
    rate: u32,
    channels: usize,
    stride: usize,
    sum: Complex,
    frames: u64,
    hop: usize,
    size: usize,
    samples: [Complex; SIZE],
    window: [f32; SIZE],
    fft: Fft,
    history: [[f32; BINS]; HISTORY],
    cursor: usize,
    floor: [f32; 2],
    last: Option<Hit>,
    direction: i8,
    pub events: Rhythm,
}

impl Analyzer {
    pub fn new(rate: u32, channels: u16) -> Self {
        let stride = (rate as usize / 12000).max(1);
        let hop = (rate as usize / (100 * stride)).clamp(1, SIZE / 2);
        Self {
            rate,
            channels: usize::from(channels),
            stride,
            hop,
            frames: 0,
            sum: Complex::default(),
            samples: [Complex::default(); SIZE],
            size: 0,
            window: std::array::from_fn(|i| {
                (1. - (TAU * i as f32 / SIZE as f32).cos()) / SIZE as f32
            }),
            fft: Fft::new(SIZE),
            history: [[0.; BINS]; HISTORY],
            cursor: 0,
            floor: [0.; 2],
            last: None,
            direction: 1,
            events: Rhythm::default(),
        }
    }

    pub fn record(&mut self, block: &[f32]) {
        for frame in block.chunks_exact(self.channels) {
            let l = frame[0];
            let r = frame.get(1).copied().unwrap_or(l);
            if l.is_finite() && r.is_finite() {
                self.sum += Complex::new(l, r);
            }
            self.frames += 1;
            if !self.frames.is_multiple_of(self.stride as u64) {
                continue;
            }
            self.samples[self.size] = self.sum.scale(1. / self.stride as f32);
            self.sum = Complex::default();
            self.size += 1;
            if self.size == SIZE {
                self.analyze();
                self.samples.copy_within(self.hop.., 0);
                self.size -= self.hop;
            }
        }
    }

    pub fn finish(&mut self) {
        if let Ok(mut data) = self.events.0.lock() {
            if let Some(hit) = self.last.take() {
                data.hits.push_back(hit);
            }
            data.until = self.frames * 1000 / u64::from(self.rate);
        }
    }

    fn analyze(&mut self) {
        let mut spectrum =
            std::array::from_fn::<_, SIZE, _>(|i| self.samples[i].scale(self.window[i]));
        self.fft.fft_inplace(&mut spectrum);
        let power = |z: Complex| z.re * z.re + z.im * z.im;
        let hz = self.rate as f32 / (self.stride * SIZE) as f32;
        let mut mag = [0.; BINS];
        for k in 1..BINS {
            mag[k] = ((power(spectrum[k]) + power(spectrum[SIZE - k])) * 0.5).sqrt();
        }

        let previous = &self.history[(self.cursor + HISTORY - 1) % HISTORY];
        let mut flux = [0_f32; 2];
        for k in 1..BINS - 2 {
            let freq = k as f32 * hz;
            if freq < 20. || (freq > 145. && freq < 1500.) {
                continue;
            }
            let band = usize::from(freq > 145.);
            let rise =
                (mag[k] - previous[k].max(previous[k - 1]).max(previous[k + 1]) * 1.03).max(0.);
            if rise < 0.0002 {
                continue;
            }
            let mut time = std::array::from_fn::<_, HISTORY, _>(|i| self.history[i][k]);
            time.sort_unstable_by(f32::total_cmp);
            let harmonic = time[HISTORY / 2];
            let mut frequency = [
                mag[k.saturating_sub(2)],
                mag[k - 1],
                mag[k],
                mag[k + 1],
                mag[k + 2],
            ];
            frequency.sort_unstable_by(f32::total_cmp);
            let percussive = frequency[2];
            let mask = percussive / (percussive + harmonic + 0.0001);
            let weight = if band == 0 {
                ((155. - freq) / 62.).clamp(0., 1.)
            } else {
                1.
            };
            flux[band] += (rise * mask * weight).powi(2);
        }
        self.history[self.cursor] = mag;
        self.cursor = (self.cursor + 1) % HISTORY;
        let mut strength = [0_u8; 2];
        for i in 0..2 {
            let attack = flux[i].sqrt();
            let gate = [0.006, 0.005][i] + self.floor[i] * 2.1;
            let impulse = (attack - gate).max(0.);
            strength[i] = (255. * (impulse / (impulse + gate + [0.04, 0.035][i])).sqrt()) as u8;
            self.floor[i] += 0.045 * (attack - self.floor[i]);
        }
        let ms = (self.frames - (SIZE / 2 * self.stride) as u64) * 1000 / u64::from(self.rate);
        let [kick, snap] = strength;
        let mut ready = None;
        if let Some(hit) = self.last
            && ms >= hit.0 + 82
        {
            ready = self.last.take();
        }
        if kick.max(snap) >= 44 {
            if let Some(hit) = &mut self.last {
                hit.1 = hit.1.max(kick);
                hit.2 = hit.2.max(snap);
            } else {
                self.direction = -self.direction;
                self.last = Some((ms, kick, snap, self.direction));
            }
        }
        if let Ok(mut data) = self.events.0.lock() {
            if let Some(hit) = ready {
                if data.hits.len() == 512 {
                    data.hits.pop_front();
                }
                data.hits.push_back(hit);
            }
            data.until = ms.saturating_sub(82);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pattern(rate: u32, kicks: &[u64], snaps: &[u64]) -> Vec<Hit> {
        let mut analyzer = Analyzer::new(rate, 2);
        let mut noise = 17_u32;
        let mut samples = Vec::new();
        for i in 0..rate * 2 {
            let t = i as f32 / rate as f32;
            let phase = TAU * 260. * t + 0.6 * (TAU * 5. * t).sin();
            let voice = (phase.sin() + 0.4 * (2. * phase).sin() + 0.25 * (3. * phase).sin())
                * (0.16 + 0.12 * (TAU * 3. * t).sin());
            let mut low = 0.;
            for (n, ms) in kicks.iter().enumerate() {
                let age = t - *ms as f32 / 1000.;
                if (0.0..0.2).contains(&age) {
                    low = (TAU * 64. * age).sin()
                        * (-age * 24.).exp()
                        * if n + 1 == kicks.len() { 0.16 } else { 0.68 };
                }
            }
            let mut high = 0.;
            for ms in snaps {
                let age = t - *ms as f32 / 1000.;
                if (0.0..0.06).contains(&age) {
                    noise = noise.wrapping_mul(1664525).wrapping_add(1013904223);
                    high = (noise as i32 as f32 / i32::MAX as f32) * (-age * 65.).exp() * 0.6;
                }
            }
            samples.extend([voice + low + high, voice - low + high]);
        }
        for block in samples.chunks(8190) {
            analyzer.record(block);
        }
        analyzer.finish();
        let Rhythm(events) = analyzer.events;
        events.lock().unwrap().hits.iter().copied().collect()
    }

    #[test]
    fn tracks_rhythm_changes_and_quiet_kicks_under_harmonics() {
        for rate in [44100, 48000] {
            for beats in [[220, 720, 1220, 1720], [140, 386, 940, 1660]] {
                let hits = pattern(rate, &beats, &[]);
                assert_eq!(hits.len(), beats.len(), "{rate} Hz: {hits:?}");
                for (&ms, hit) in beats.iter().zip(&hits) {
                    assert!(
                        hit.0.abs_diff(ms) <= 22 && hit.1 > hit.2,
                        "{rate} Hz: {hits:?}"
                    );
                }
                assert!(hits[0].1 > hits[3].1);
            }
        }
    }

    #[test]
    fn separates_short_percussion_from_sustained_harmonics() {
        let voice = pattern(48000, &[], &[]);
        assert!(voice.is_empty(), "{voice:?}");
        let hits = pattern(48000, &[350, 1100], &[600, 1400]);
        assert_eq!(hits.len(), 4, "{hits:?}");
        assert!(hits[0].1 > hits[0].2 && hits[1].2 > hits[1].1, "{hits:?}");
    }

    #[test]
    fn new_clock_offsets_and_silence_are_explicit() {
        let mut analyzer = Analyzer::new(48000, 1);
        assert!(analyzer.events.around(5000, 5000).is_none());
        analyzer.record(&vec![0.; 24000]);
        analyzer.record(
            &(0..4800)
                .map(|i| (TAU * 60. * i as f32 / 48000.).sin() * 0.4)
                .collect::<Vec<_>>(),
        );
        analyzer.finish();
        assert_eq!(analyzer.events.around(5000, 5000), Some(vec![]));
        let hits = analyzer.events.around(5460, 5000).unwrap();
        assert_eq!(hits.len(), 1);
        assert!(hits[0].0.abs_diff(5500) <= 20);
    }
}
