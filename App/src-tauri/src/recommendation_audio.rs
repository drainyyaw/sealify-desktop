use crate::{imports, library};
use serde::Serialize;
use tauri::AppHandle;
mod resample;
mod spectrum;
pub use resample::AnalysisQuality;

#[derive(Serialize)]
pub struct Features {
    levels: Vec<f32>,
    bass: f32,
    treble: f32,
    #[serde(skip_serializing_if = "Option::is_none")]
    embedding: Option<Vec<f32>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    harmony: Option<spectrum::Harmony>,
}

fn measure(rate: u32, samples: impl Iterator<Item = f32>) -> Option<Features> {
    if !(8_000..=96_000).contains(&rate) {
        return None;
    }
    let alpha = |hz: f32| 1.0 - (-std::f32::consts::TAU * hz / rate as f32).exp();
    let (low, high) = (alpha(160.0), alpha(2800.0));
    let (mut bass, mut smooth) = (0.0, 0.0);
    let (mut power, mut bottom, mut top) = (0.0_f64, 0.0_f64, 0.0_f64);
    let mut levels = Vec::with_capacity(2400);
    let mut frame = 0;
    let mut sum = 0.0;
    for (i, x) in samples.take(rate as usize * 24).enumerate() {
        bass += low * (x - bass);
        smooth += high * (x - smooth);
        sum += x * x;
        bottom += f64::from(bass * bass);
        top += f64::from((x - smooth).powi(2));
        if (i + 1) * 100 >= (levels.len() + 1) * rate as usize {
            levels.push((sum / (i + 1 - frame) as f32).sqrt());
            power += f64::from(sum);
            frame = i + 1;
            sum = 0.0;
        }
    }
    if levels.len() < 400 || !power.is_finite() || power < frame as f64 * 1e-8 {
        return None;
    }
    Some(Features {
        levels,
        bass: (bottom / power).clamp(0.0, 1.0) as f32,
        treble: (top / power).clamp(0.0, 1.0) as f32,
        embedding: None,
        harmony: None,
    })
}

#[tauri::command]
pub async fn recommendation_audio(
    app: AppHandle,
    id: String,
    neural: Option<bool>,
    harmony: Option<bool>,
    quality: Option<AnalysisQuality>,
) -> Option<Features> {
    static JOBS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(1);
    let permit = JOBS.acquire().await.ok()?;
    tauri::async_runtime::spawn_blocking(move || {
        let _permit = permit;
        let file = match id.strip_prefix("local:") {
            Some(key) => imports::audio_file(&app, key)?,
            None => library::audio_file(&library::folder(&app, &id).ok()?)?,
        };
        let (rate, samples) = sealify_core::vocal_samples(&file)?;
        if neural != Some(true) && harmony != Some(true) {
            return measure(rate, samples);
        }
        let pcm: Vec<_> = samples.take(rate as usize * 24).collect();
        let mut result = measure(rate, pcm.iter().copied())?;
        let Some(mono) = resample::mono(&pcm, rate, quality.unwrap_or_default()) else {
            return Some(result);
        };
        if harmony == Some(true) {
            result.harmony = spectrum::harmony(&mono);
        }
        if neural == Some(true) {
            result.embedding = spectrum::embedding(&mono);
        }
        Some(result)
    })
    .await
    .ok()?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bands_are_gain_invariant_and_the_scan_is_bounded() {
        let tone = |hz: f32, gain: f32| {
            measure(
                22050,
                (0..).map(|i| gain * (i as f32 * std::f32::consts::TAU * hz / 22050.).sin()),
            )
            .unwrap()
        };
        let bass = tone(65., 0.5);
        let treble = tone(6400., 0.1);
        assert_eq!(bass.levels.len(), 2400);
        assert!(bass.bass > 0.8 && treble.bass < 0.02);
        assert!(treble.treble > 0.25 && bass.treble < 0.01);
        assert!((bass.bass - tone(65., 0.05).bass).abs() < 0.001);
        assert!(measure(8000, std::iter::repeat(0.)).is_none());
        assert!(measure(8000, std::iter::repeat_n(0.1, 200)).is_none());
    }
}
