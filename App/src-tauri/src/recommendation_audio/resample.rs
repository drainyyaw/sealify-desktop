use audioadapter_buffers::direct::InterleavedSlice;
use rubato::{
    Async, Fft, FixedAsync, FixedSync, Resampler, SincInterpolationParameters, WindowFunction,
};
use serde::Deserialize;
use std::borrow::Cow;

const RATE: u32 = 16_000;

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum AnalysisQuality {
    #[default]
    Fast,
    Balanced,
    Maximum,
}

pub(super) fn mono(input: &[f32], rate: u32, quality: AnalysisQuality) -> Option<Cow<'_, [f32]>> {
    if !(8_000..=96_000).contains(&rate) || input.len() > rate as usize * 24 {
        return None;
    }
    if rate == RATE || input.is_empty() {
        return Some(Cow::Borrowed(input));
    }
    let audio = InterleavedSlice::new(input, 1, input.len()).ok()?;
    let mut output = match quality {
        AnalysisQuality::Fast => return Some(Cow::Owned(average(input, rate))),
        AnalysisQuality::Balanced => {
            Fft::<f32>::new(rate as usize, RATE as usize, 256, 1, FixedSync::Both)
                .ok()?
                .process_all(&audio, input.len(), None)
        }
        AnalysisQuality::Maximum => {
            let taps = if rate > 48_000 { 1024 } else { 512 };
            let params = SincInterpolationParameters::new(taps, WindowFunction::BlackmanHarris2)
                .f_cutoff(0.94);
            Async::<f32>::new_sinc(
                f64::from(RATE) / f64::from(rate),
                1.0,
                &params,
                1024,
                1,
                FixedAsync::Input,
            )
            .ok()?
            .process_all(&audio, input.len(), None)
        }
    }
    .ok()?
    .take_data();
    // Rubato rounds up. Retain only complete 16 kHz sample intervals.
    output.truncate((input.len() as u64 * u64::from(RATE) / u64::from(rate)) as usize);
    Some(Cow::Owned(output))
}

fn average(input: &[f32], rate: u32) -> Vec<f32> {
    let step = f64::from(rate) / f64::from(RATE);
    (0..(input.len() as f64 / step) as usize)
        .map(|i| {
            let start = i as f64 * step;
            let j = start as usize;
            if step < 1. {
                let next = input.get(j + 1).copied().unwrap_or(input[j]);
                return input[j] + (next - input[j]) * start.fract() as f32;
            }
            let end = start + step;
            let mut sum = 0.;
            for (k, &sample) in input.iter().enumerate().take(end.ceil() as usize).skip(j) {
                let width = end.min((k + 1) as f64) - start.max(k as f64);
                sum += sample * width as f32;
            }
            sum / step as f32
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{AnalysisQuality::*, *};

    #[test]
    fn fast_default_preserves_averaging_and_linear_upsampling() {
        assert_eq!(AnalysisQuality::default(), Fast);
        let input = [1., 0., -1., 0.];
        assert_eq!(&*mono(&input, 32_000, Fast).unwrap(), &[0.5, -0.5]);
        assert_eq!(
            &*mono(&input, 8_000, Fast).unwrap(),
            &[1., 0.5, 0., -0.5, -1., -0.5, 0., 0.]
        );
        for quality in [Fast, Balanced, Maximum] {
            assert!(matches!(
                mono(&input, RATE, quality),
                Some(Cow::Borrowed(_))
            ));
            assert!(mono(&input, 0, quality).is_none());
            assert!(mono(&input, 96_001, quality).is_none());
            assert!(mono(&vec![0.; 8_000 * 24 + 1], 8_000, quality).is_none());
        }
    }

    #[test]
    fn rubato_keeps_duration_and_signal_across_partial_blocks() {
        for rate in [8_000, 22_050, 44_100, 48_000, 96_000] {
            let len = rate as usize / 4 + 29;
            let input = vec![0.5; len];
            for quality in [Balanced, Maximum] {
                let output = mono(&input, rate, quality).unwrap();
                assert_eq!(output.len(), len * RATE as usize / rate as usize);
                assert!(output.iter().all(|v| v.is_finite()));
                for &v in &output[32..output.len() - 32] {
                    assert!((v - 0.5).abs() < 0.01, "{quality:?}, {rate}: {v}");
                }
            }
        }
    }

    #[test]
    fn rubato_rejects_above_nyquist_tone_while_preserving_passband() {
        for rate in [44_100, 48_000, 96_000] {
            let rms = |hz: f64, quality| {
                let input: Vec<_> = (0..rate / 4)
                    .map(|i| (std::f64::consts::TAU * hz * i as f64 / rate as f64).sin() as f32)
                    .collect();
                let output = mono(&input, rate, quality).unwrap();
                let middle = &output[500..3500];
                (middle.iter().map(|v| v * v).sum::<f32>() / middle.len() as f32).sqrt()
            };
            // 12 kHz folds to 4 kHz at 16 kHz with the legacy box filter.
            assert!(rms(12_000., Fast) > 0.1);
            for quality in [Balanced, Maximum] {
                assert!(rms(12_000., quality) < 0.001, "{quality:?}, {rate}");
                assert!((rms(4_000., quality) - std::f32::consts::FRAC_1_SQRT_2).abs() < 0.01);
            }
        }
    }
}
