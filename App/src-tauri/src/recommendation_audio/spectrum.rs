use serde::Serialize;
use std::{f32::consts::TAU, sync::OnceLock};

pub fn resample(input: &[f32], rate: u32) -> Vec<f32> {
    if rate == 16000 {
        return input.to_vec();
    }
    let step = rate as f64 / 16000.;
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
            for k in j..(end.ceil() as usize).min(input.len()) {
                let width = end.min((k + 1) as f64) - start.max(k as f64);
                sum += input[k] * width as f32;
            }
            sum / step as f32
        })
        .collect()
}

fn spectrum(frame: &[f32], size: usize) -> Vec<f32> {
    let mut bins = vec![(0., 0.); size];
    for (i, &x) in frame.iter().enumerate() {
        let rev = i.reverse_bits() >> (usize::BITS - size.ilog2());
        bins[rev].0 = x * (0.5 - 0.5 * (TAU * i as f32 / frame.len() as f32).cos());
    }
    let mut half = 1;
    while half < size {
        let (sin, cos) = (-TAU / (2 * half) as f32).sin_cos();
        for part in bins.chunks_exact_mut(2 * half) {
            let (mut re, mut im) = (1., 0.);
            for j in 0..half {
                let (a, b) = part[j];
                let (c, d) = part[j + half];
                let (u, v) = (c * re - d * im, c * im + d * re);
                part[j] = (a + u, b + v);
                part[j + half] = (a - u, b - v);
                (re, im) = (re * cos - im * sin, re * sin + im * cos);
            }
        }
        half *= 2;
    }
    bins[..=size / 2]
        .iter()
        .map(|(x, y)| (x * x + y * y).sqrt())
        .collect()
}

fn normalize(v: &mut [f32]) -> bool {
    let norm = v.iter().map(|x| x * x).sum::<f32>().sqrt();
    if !norm.is_finite() || norm < 1e-6 {
        return false;
    }
    for x in v {
        *x /= norm;
    }
    true
}

#[derive(Serialize)]
pub(super) struct Harmony {
    chroma: [f32; 12],
    bass: [f32; 12],
    intervals: [f32; 12],
    key: Option<usize>,
}

fn key(chroma: &[f32; 12]) -> Option<usize> {
    const PROFILES: [[f32; 12]; 2] = [
        [
            6.35, 2.23, 3.48, 2.33, 4.38, 4.09, 2.52, 5.19, 2.39, 3.66, 2.29, 2.88,
        ],
        [
            6.33, 2.68, 3.52, 5.38, 2.60, 3.53, 2.54, 4.75, 3.98, 2.69, 3.34, 3.17,
        ],
    ];
    let mut notes = *chroma;
    let center = |v: &mut [f32; 12]| {
        let mean = v.iter().sum::<f32>() / 12.;
        for x in v.iter_mut() {
            *x -= mean;
        }
        normalize(v)
    };
    if !center(&mut notes) || chroma.iter().filter(|&&x| x > 0.15).count() < 3 {
        return None;
    }
    let mut scores = Vec::new();
    for (mode, mut profile) in PROFILES.into_iter().enumerate() {
        center(&mut profile);
        for root in 0..12 {
            let score = (0..12)
                .map(|i| profile[i] * notes[(i + root) % 12])
                .sum::<f32>();
            scores.push((score, root + 12 * mode));
        }
    }
    scores.sort_by(|a, b| b.0.total_cmp(&a.0));
    (scores[0].0 > 0.53 && scores[0].0 - scores[1].0 > 0.035).then_some(scores[0].1)
}

pub(super) fn harmony(samples: &[f32]) -> Option<Harmony> {
    let (mut chroma, mut bass, mut intervals) = ([0.; 12], [0.; 12], [0.; 12]);
    let mut last: Option<usize> = None;
    for frame in samples.windows(4096).step_by(3200) {
        let mag = spectrum(frame, 4096);
        let max = mag[10..520].iter().copied().fold(0., f32::max);
        if max < 0.1 {
            continue;
        }
        let mut current = [0.; 12];
        for i in 10..520 {
            let (l, x, r) = (mag[i - 1], mag[i], mag[i + 1]);
            if x < max * 0.08 || x <= l || x <= r {
                continue;
            }
            let f = (i as f32 + 0.5 * (l - r) / (l - 2. * x + r)) * 16000. / 4096.;
            let midi = 69. + 12. * (f / 440.).log2();
            let note = midi.round() as usize % 12;
            let w = (x / max).sqrt() * (1. - (midi - midi.round()).abs());
            current[note] += w;
            if f < 190. {
                bass[note] += w;
            }
        }
        if !normalize(&mut current) {
            continue;
        }
        for i in 0..12 {
            chroma[i] += current[i];
        }
        let root = (0..12).max_by(|&a, &b| current[a].total_cmp(&current[b]))?;
        if let Some(prev) = last
            && prev != root
        {
            intervals[(root + 12 - prev) % 12] += 1.;
        }
        last = Some(root);
    }
    if !normalize(&mut chroma) {
        return None;
    }
    normalize(&mut bass);
    normalize(&mut intervals);
    Some(Harmony {
        chroma,
        bass,
        intervals,
        key: key(&chroma),
    })
}

fn mel_patch(samples: &[f32]) -> Vec<f32> {
    let mel = |hz: f32| (1. + hz / 700.).ln();
    let mut patch = Vec::with_capacity(96 * 64);
    for frame in samples.windows(400).step_by(160).take(96) {
        let mut bands = [0.; 64];
        for (i, x) in spectrum(frame, 512).into_iter().enumerate().skip(1) {
            let u = 65. * (mel(i as f32 * 31.25) - mel(125.)) / (mel(7500.) - mel(125.)) - 1.;
            let lower = u.floor() as i32;
            for k in [lower, lower + 1] {
                if (0..64).contains(&k) {
                    bands[k as usize] += x * (1. - (u - k as f32).abs());
                }
            }
        }
        patch.extend(bands.map(|x| (x + 0.001).ln()));
    }
    patch
}

fn weights() -> &'static [f32] {
    static MODEL: OnceLock<Vec<f32>> = OnceLock::new();
    MODEL.get_or_init(|| {
        include_bytes!("yamnet6.bin")
            .chunks_exact(4)
            .map(|b| f32::from_le_bytes(b.try_into().unwrap()))
            .collect()
    })
}

fn encode(mut input: Vec<f32>) -> Vec<f32> {
    let mut w = weights();
    let mut take = |n: usize| {
        let (a, b) = w.split_at(n);
        w = b;
        a
    };
    let (mut h, mut width, mut channels) = (96, 64, 1);
    for (stride, out) in [(2, 32), (1, 64), (2, 128), (1, 128), (2, 256), (1, 256)] {
        let first = channels == 1;
        let depth = if first { out } else { channels };
        let bias = take(depth);
        let filter = take(9 * depth);
        let (oh, ow) = (h / stride, width / stride);
        let mut hidden = vec![0.; oh * ow * depth];
        for (at, dst) in hidden.chunks_exact_mut(depth).enumerate() {
            dst.copy_from_slice(bias);
            for k in 0usize..9 {
                let y = (at / ow * stride + k / 3).wrapping_sub(2 - stride);
                let x = (at % ow * stride + k % 3).wrapping_sub(2 - stride);
                if y >= h || x >= width {
                    continue;
                }
                let offset = (y * width + x) * channels;
                let kernel = &filter[k * depth..(k + 1) * depth];
                for c in 0..depth {
                    dst[c] += kernel[c] * input[offset + if first { 0 } else { c }];
                }
            }
            for x in dst {
                *x = x.max(0.);
            }
        }
        input = if first {
            hidden
        } else {
            let bias = take(out);
            let matrix = take(depth * out);
            let mut result = vec![0.; oh * ow * out];
            for (src, dst) in hidden.chunks_exact(depth).zip(result.chunks_exact_mut(out)) {
                dst.copy_from_slice(bias);
                for (&v, row) in src.iter().zip(matrix.chunks_exact(out)) {
                    if v > 0. {
                        for (d, a) in dst.iter_mut().zip(row) {
                            *d += v * a;
                        }
                    }
                }
                for x in dst {
                    *x = x.max(0.);
                }
            }
            result
        };
        (h, width, channels) = (oh, ow, out);
    }
    debug_assert!(w.is_empty());
    input
}

pub(super) fn embedding(samples: &[f32]) -> Option<Vec<f32>> {
    const PATCH: usize = 15600;
    if samples.len() < PATCH {
        return None;
    }
    let mut result = vec![0.; 256];
    for part in 0..3 {
        let start = (samples.len() - PATCH) * (1 + 2 * part) / 6;
        let frame = &samples[start..start + PATCH];
        if frame.iter().all(|x| x.abs() < 0.001) {
            continue;
        }
        let values = encode(mel_patch(frame));
        for row in values.chunks_exact(256) {
            for (x, &v) in result.iter_mut().zip(row) {
                *x += v;
            }
        }
    }
    normalize(&mut result).then_some(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn matches_unfolded_yamnet_reference() {
        let signal: Vec<_> = (0..15600)
            .map(|i| if i % 32 < 16 { 0.25 } else { -0.25 })
            .collect();
        let e = embedding(&signal).unwrap();
        for (index, expected) in [
            (166, 0.1646865),
            (111, 0.1701586),
            (247, 0.1706559),
            (54, 0.1708387),
            (42, 0.1778804),
            (240, 0.1862063),
            (131, 0.2522518),
            (109, 0.2541721),
        ] {
            assert!(
                (e[index] - expected).abs() < 5e-4,
                "channel {index}: {}",
                e[index]
            );
        }
    }

    #[test]
    fn major_minor_and_unpitched_input() {
        let chord = |freq: [f32; 3]| {
            (0..64000)
                .map(|i| {
                    freq.iter()
                        .map(|f| (TAU * i as f32 * f / 16000.).sin() * 0.25)
                        .sum()
                })
                .collect::<Vec<f32>>()
        };
        let c = chord([261.63, 329.63, 392.]);
        assert_eq!(harmony(&c).unwrap().key, Some(0));
        assert_eq!(
            harmony(&chord([220., 261.63, 329.63])).unwrap().key,
            Some(21)
        );
        assert!(harmony(&vec![0.; 64000]).is_none());
        assert!(embedding(&vec![0.; 64000]).is_none());
        let e = embedding(&c).unwrap();
        assert_eq!(e.len(), 256);
        assert!((e.iter().map(|v| v * v).sum::<f32>() - 1.).abs() < 1e-4);
    }
}
