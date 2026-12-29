import { soundCue, startupGain, type Clip, type Kind } from './Selection';
import { beats } from './Variants';

const files = import.meta.glob<string>('../Assets/Startup/*.mp3', { eager:true, import:'default', query:'?no-inline' });

// The sound can outlast the visual transition. It never enters the music queue.
export function playStartupSound(kind:Kind, clip:Clip | undefined, volume:number, rate:number, start:number) {
  if (!clip || !volume || document.hidden) return;
  const started = performance.now();
  const url = files[`../Assets/Startup/${clip}.mp3`];
  if (!url) return;
  let context:AudioContext;
  try { context = new AudioContext(); } catch { return; }
  const stop = () => {
    clearTimeout(timeout);
    document.removeEventListener('visibilitychange', stop);
    if (context.state !== 'closed') void context.close().catch(() => {});
  };
  const timeout = window.setTimeout(stop, 4500);
  document.addEventListener('visibilitychange', stop);
  const decode = async () => {
    const response = await fetch(url, { signal:AbortSignal.timeout(850) });
    if (!response.ok) throw new Error('Missing startup sound');
    return context.decodeAudioData(await response.arrayBuffer());
  };
  const scheduled = started + (soundCue(clip, beats[kind]) - start) / rate;
  void Promise.all([context.resume(), decode()]).then(([, buffer]) => {
    const delay = (scheduled - performance.now()) / 1000;
    if (context.state !== 'running' || delay < -.15 || document.hidden) return stop();
    const source = context.createBufferSource();
    source.buffer = buffer;
    const gain = context.createGain();
    gain.gain.value = startupGain(clip) * Math.min(.65, volume / 100);
    source.connect(gain).connect(context.destination);
    source.onended = stop;
    source.start(context.currentTime + Math.max(0, delay));
  }).catch(stop);
}
