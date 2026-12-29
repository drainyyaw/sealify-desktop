use super::{CLIP_MS, Clip, Effect, Stem, StemAudio, Transition};
use rodio::Source;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use timestretch::{Parameters, SessionConfig, TempoRate, render};

#[derive(Default)]
pub(super) struct BeatSource {
    rendered: Mutex<Option<Rendered>>,
}

struct Rendered {
    start: u64,
    tempo: f32,
    stem: Stem,
    samples: Arc<[f32]>,
}

impl Rendered {
    fn matches(&self, plan: &Transition) -> bool {
        Some(self.start) == plan.beat_start && self.tempo == plan.rate && self.stem == plan.stem_out
    }
}

impl Transition {
    pub(super) fn needs_beat(&self) -> bool {
        self.preserve_pitch && self.effect == Effect::Beat && self.rate != 1.
    }

    // A seek or a delayed incoming decoder may leave less PCM than the UI
    // scheduled. Shorten the fade to the actual remaining part of the render.
    pub(crate) fn fit_beat(&mut self) -> Option<bool> {
        if !self.needs_beat() {
            return None;
        }
        if let Some(audio) = &self.audio[0]
            && audio.keylocked
        {
            let total = audio.samples.len() as u64 * 500 / u64::from(audio.rate);
            let available = total.saturating_sub(audio.offset_ms);
            if available >= 150 {
                self.duration_ms = self.duration_ms.min(available);
                return Some(true);
            }
            self.audio[0] = None;
        }
        Some(false)
    }

    pub(super) fn bind_beat(&mut self, clip: &Clip, offset: u64) -> bool {
        if !self.needs_beat() {
            return false;
        }
        let Ok(cache) = clip.beat.rendered.lock() else {
            return false;
        };
        let Some(beat) = cache.as_ref().filter(|beat| beat.matches(self)) else {
            return false;
        };
        self.audio[0] = Some(StemAudio {
            samples: beat.samples.clone(),
            offset_ms: offset.saturating_add(beat.start),
            rate: clip.sample_rate(),
            keylocked: true,
        });
        true
    }
}

impl Clip {
    // Called by a bounded background job, never under the player lock. Only
    // cache the latest stretch per excerpt; changing the curve reuses the PCM.
    pub fn prepare_beat(&self, plan: &Transition) -> Result<(), &'static str> {
        const ERROR: &str = "Не удалось подготовить переход с сохранением тональности.";
        if !plan.valid() || !plan.needs_beat() {
            return Err(ERROR);
        }
        let start = plan.beat_start.filter(|&s| s < CLIP_MS).ok_or(ERROR)?;
        let source = &self.beat;
        let rate = self.sample_rate();
        let enough =
            |len: usize| len as u64 * 500 >= plan.duration_ms.saturating_sub(15) * u64::from(rate);
        if source
            .rendered
            .lock()
            .map_err(|_| ERROR)?
            .as_ref()
            .is_some_and(|r| r.matches(plan) && enough(r.samples.len()))
        {
            return Ok(());
        }
        let frames = (plan.duration_ms as f64 * f64::from(plan.rate) * f64::from(rate) / 1000.)
            .ceil() as usize;
        let pcm = if plan.stem_out == Stem::Full {
            let mut mix = self.mix.clone();
            mix.try_seek(Duration::from_millis(start))
                .map_err(|_| ERROR)?;
            mix.take(frames * 2).collect::<Vec<_>>()
        } else {
            let stem = self.stem(plan.stem_out, 0).ok_or(ERROR)?;
            let begin = ((start * u64::from(rate) + 500) / 1000) as usize * 2;
            let input = stem.samples.get(begin..).ok_or(ERROR)?;
            input[..input.len().min(frames * 2)].to_vec()
        };
        if pcm.len() < rate as usize / 5 {
            return Err(ERROR);
        }
        let config = SessionConfig {
            source_sample_rate: rate,
            output_sample_rate: rate,
            channels: 2,
            parameters: Parameters::keylock(
                TempoRate::new(f64::from(plan.rate)).map_err(|_| ERROR)?,
            ),
            ..Default::default()
        };
        let result = render(&pcm, config).map_err(|_| ERROR)?;
        if !enough(result.samples.len()) || !result.samples.iter().all(|x| x.is_finite()) {
            return Err(ERROR);
        }
        *source.rendered.lock().map_err(|_| ERROR)? = Some(Rendered {
            start,
            tempo: plan.rate,
            stem: plan.stem_out,
            samples: result.samples.into(),
        });
        Ok(())
    }
}
