import { waveformUrl } from './Waveform.ts';

export const widgetOrigin = 'https://w.soundcloud.com';

export function widgetVolume(level: number) {
  if (level <= 0) return 0;
  const stepDb = level < 20 ? 2 : 0.5;
  const db = -40 + (Math.min(level, 100) - 20) * stepDb;
  return 50 * 10 ** (db / 20);
}

export function widgetUrl(id: string) {
  if (!/^[1-9]\d{0,19}$/.test(id)) throw new Error('Неверный номер трека SoundCloud.');
  const params = new URLSearchParams({
    url: `https://api.soundcloud.com/tracks/${id}`, visual: 'false', auto_play: 'false',
    color: '#dd603d', show_artwork: 'true', show_comments: 'false', show_reposts: 'false',
    download: 'false', buying: 'false', sharing: 'false',
  });
  return `${widgetOrigin}/player/?${params}`;
}

export type WidgetEvent = { kind: 'ready' | 'play' | 'pause' | 'finish' | 'error' }
  | { kind: 'getCurrentSound'; id: string; downloadable: boolean; credits?:string; albumTitle?:string; waveform?:string }
  | { kind: 'getDuration' | 'getPosition' | 'playProgress' | 'seek'; ms: number };

export function widgetEvent(event: MessageEvent, target: Window | null): WidgetEvent | undefined {
  if (!target || event.origin !== widgetOrigin || event.source !== target || typeof event.data !== 'string') return;
  let message;
  try { message = JSON.parse(event.data); } catch { return; }
  const kind = message?.method;
  if (kind === 'getCurrentSound') {
    const sound = message.value;
    if (!Number.isSafeInteger(sound?.id) || sound.id <= 0) return;
    if (sound.policy==='SNIP' || sound.policy==='BLOCK' || sound.playable===false || sound.streamable===false ||
        (sound.duration>0 && sound.full_duration>sound.duration+1500)) return {kind:'error'};
    const publisher=sound.publisher_metadata;
    const waveform=waveformUrl(sound.waveform_url);
    return {kind, id:String(sound.id), downloadable:sound.downloadable === true && sound.has_downloads_left !== false,
      ...(waveform && {waveform}),
      ...(typeof publisher?.artist==='string' && {credits:publisher.artist.slice(0,200)}),
      ...(typeof publisher?.album_title==='string' && {albumTitle:publisher.album_title.slice(0,250)})};
  }
  if (kind === 'ready' || kind === 'play' || kind === 'pause' || kind === 'finish' || kind === 'error') return { kind };
  if (kind !== 'playProgress' && kind !== 'seek' && kind !== 'getDuration' && kind !== 'getPosition') return;
  const ms = kind === 'getDuration' || kind === 'getPosition' ? message.value : message.value?.currentPosition;
  if (Number.isFinite(ms) && ms >= 0 && ms <= 86_400_000) return { kind, ms: Math.round(ms) };
}

export function connectWidget(frame: HTMLIFrameElement, id: string, receive: (msg: WidgetEvent) => void) {
  const src = widgetUrl(id);
  let ready = false;
  const retry = window.setTimeout(() => {
    if (!ready && frame.isConnected) frame.src = src;
  }, 6500);
  function send(method: string, value: number | string | null = null) {
    frame.contentWindow?.postMessage(JSON.stringify({ method, value }), widgetOrigin);
  }
  function listen(event: MessageEvent) {
    const message = widgetEvent(event, frame.contentWindow);
    if (!message) return;
    if (message.kind === 'ready' || message.kind === 'error') window.clearTimeout(retry);
    if (message.kind === 'ready') {
      if (ready) return;
      ready = true;
      for (const name of ['play','pause','playProgress','seek','finish','error']) send('addEventListener', name);
      send('getDuration');
      send('getCurrentSound');
    }
    if (ready || message.kind === 'error') receive(message);
  }
  window.addEventListener('message', listen);
  frame.src = src;
  return {
    play: () => send('play'),
    pause: () => send('pause'),
    position: () => send('getPosition'),
    seek: (ms: number) => send('seekTo', ms),
    volume: (level: number, gain=1) => send('setVolume', widgetVolume(level)*Math.max(0,Math.min(gain,1))),
    destroy() {
      window.clearTimeout(retry);
      window.removeEventListener('message', listen);
      if (ready) send('pause');
    },
  };
}

export type Widget = ReturnType<typeof connectWidget>;
