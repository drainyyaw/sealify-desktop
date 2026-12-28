import { invoke } from '@tauri-apps/api/core';

const cache = new Map<string, Uint8Array>();
const maxSamples = 16_384;

export function cachedWaveform(id: string) {
  const samples = cache.get(id);
  if (samples) {
    cache.delete(id);
    cache.set(id, samples);
  }
  return samples;
}

export function parseEnvelope(data: unknown): Uint8Array | undefined {
  if (!data || typeof data !== 'object' || !('samples' in data) || !('height' in data)) return;
  const { samples, height } = data;
  if (typeof height !== 'number' || !Number.isFinite(height) || height <= 0 ||
      !Array.isArray(samples) || !samples.length || samples.length > maxSamples ||
      !samples.every(v => Number.isFinite(v) && v >= 0)) return;
  return Uint8Array.from(samples, v => Math.min(255, Math.round(v * 255 / height)));
}

export function waveformUrl(value: unknown) {
  if (typeof value !== 'string' || !URL.canParse(value)) return;
  const url = new URL(value);
  if (url.origin !== 'https://wave.sndcdn.com' || url.username || url.password ||
      !/^\/[\w-]+\.json$/.test(url.pathname)) return;
  return url.origin + url.pathname;
}

async function fetchEnvelope(url: string, signal: AbortSignal) {
  const response = await fetch(url, {
    signal: AbortSignal.any([signal, AbortSignal.timeout(6500)]),
    credentials: 'omit', referrerPolicy: 'no-referrer', redirect: 'error',
  });
  if (!response.ok || Number(response.headers.get('content-length')) > 128 * 1024) return;
  return parseEnvelope(await response.json());
}

export type WaveSource = number | string | { saved: string };

export function forgetWaveform(id: string) {
  cache.delete(id);
}

export async function loadWaveform(id: string, source: WaveSource, signal: AbortSignal) {
  const cached = cachedWaveform(id);
  if (cached) return cached;
  let samples: Uint8Array | undefined;
  if (typeof source !== 'string') {
    const args = typeof source === 'number' ? { index: source } : { url: source.saved };
    const bins = await invoke<number[] | null>('local_waveform', args);
    if (bins?.length) samples = new Uint8Array(bins);
  } else {
    const url = waveformUrl(source);
    if (url) samples = await fetchEnvelope(url, signal);
  }
  if (!signal.aborted && samples) {
    if (cache.size >= 48) cache.delete(cache.keys().next().value!);
    cache.set(id, samples);
    return samples;
  }
}

export function streamEnvelope(previous: Uint8Array | undefined, duration: number, levels: [number, number][]) {
  if (!duration || !levels.length) return previous;
  const count = Math.max(1, Math.min(1536, Math.floor(duration / 100)));
  let bins = previous?.length === count ? previous : new Uint8Array(count);
  for (const [ms, level] of levels) {
    const i = Math.floor(ms * count / duration);
    if (i >= 0 && i < count && level > bins[i]) {
      if (bins === previous) bins = bins.slice();
      bins[i] = level;
    }
  }
  return bins;
}

export function wavePath(samples: Uint8Array | undefined, width: number): string {
  if (!samples?.length || width <= 0) return '';
  const count = Math.max(1, Math.min(720, Math.floor(width / 3)));
  const mean = samples.reduce((sum, value) => sum + value, 0) / (samples.length * 255);
  const exponent = Math.min(4, Math.max(0.7, 1 + (mean - .45) * 7));
  let path = '';
  for (let i = 0; i < count; i++) {
    const from = Math.floor(i * samples.length / count);
    const to = Math.max(from + 1, Math.floor((i + 1) * samples.length / count));
    let peak = 0, sum = 0;
    for (let j = from; j < to; j++) {
      peak = Math.max(peak, samples[j]);
      sum += samples[j];
    }
    const amplitude = (peak * .18 + (sum / (to - from)) * .82) / 255;
    const size = Math.round(amplitude ** exponent * 19);
    const x = ((i + .5) * width / count).toFixed(1);
    path += `M${x} ${20 - size}v${size * 2 || .1}`;
  }
  return path;
}
