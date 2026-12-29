import { Channel, invoke } from '@tauri-apps/api/core';
import { catalogPage, libraryUrl, type CatalogInfo } from './Catalog.ts';

export const openAccount = () => invoke<void>('open_account');
export const openTrackPage = (url: string) => invoke<void>('open_track_page', {url:trackUrl(url)});
export const openSite = (track: string) => invoke<void>('soundcloud_site', {track});

const invalidLink = 'Вставьте публичную ссылку вида https://soundcloud.com/артист/трек';

export function trackUrl(input: string): string {
  let url: URL;
  try {
    url = new URL(input.trim().replace(/^(?=(?:www\.|m\.)?soundcloud\.com\/)/i, 'https://'));
  } catch { throw new Error(invalidLink); }
  if (url.protocol !== 'https:' || url.port || url.username || url.password ||
    !['soundcloud.com', 'm.soundcloud.com', 'www.soundcloud.com'].includes(url.hostname) ||
    !/^\/[^/]+\/[^/]+\/?$/.test(url.pathname) || /^\/(search|you|discover|stations)\//.test(url.pathname)) {
    throw new Error(invalidLink);
  }
  return 'https://soundcloud.com' + url.pathname.replace(/\/$/, '');
}

export type CloudTrack = {
  url: string;
  title: string;
  artist: string;
  artwork?: string;
  artistAvatar?: string;
  durationMs?: number;
  access?: 'rss' | 'widget' | 'unavailable';
  credits?: string;
  isrc?:string;
  upc?:string;
  fromFilename?:boolean;
  copies?:CloudTrack[];
  editionFile?:CloudTrack;
  albumTitle?: string;
  albumPosition?: [disc:number, number:number];
  widgetId?: string;
  officialDownload?: boolean;
  genre?:string;
  tags?:string;
  bpm?:number;
  waveform?:string;
  plays?:number;
  popularity?:number;
  released?:number;
  fromLikes?: boolean;
  catalog?: CatalogInfo;
};

type Saved = { track: CloudTrack; liked: boolean; offline: boolean; likedAt?: number; offlineAt?: number; copySource?: CloudTrack; format?:string };
export const savedTracks = () => invoke<Saved[]>('saved_tracks');
export const savedFormat = (url:string) => invoke<string|null>('saved_format',{url});
export const archiveDownloads = (enabled?: boolean) => invoke<boolean>('archive_downloads', { enabled });

export function metadata({ url, title, artist, artwork, durationMs, catalog, credits,albumTitle,isrc,upc,plays,popularity }: CloudTrack) {
  const recording={...(credits && {credits}),...(albumTitle && {albumTitle}),...(isrc && {isrc}),...(upc && {upc}),
    ...(plays!=null && Number.isSafeInteger(plays) && plays>=0 && {plays}),
    ...(popularity!=null && Number.isSafeInteger(popularity) && popularity>=0 && {popularity})};
  if (catalog) return { url: libraryUrl(url), title, artist, artwork, durationMs,...recording,
    catalog:{provider:catalog.provider, downloadable:catalog.downloadable, license:catalog.license,
      ...(catalog.provider==='vk' && catalog.playlist && {playlist:libraryUrl(catalog.playlist)})} };
  return { url: trackUrl(url), title, artist,...recording,
    artwork: artwork?.startsWith('https://i1.sndcdn.com/') ? artwork : undefined, durationMs };
}

export const setFavorite = (track: CloudTrack, liked: boolean) => invoke<void>('set_favorite', { track: metadata(track), liked });
export const cancelDownload = (requestId:number) => invoke<void>('cancel_download',{requestId});
export const downloadTrack = (track: CloudTrack, update: (percent: number) => void, alternate?:CloudTrack, confirmedItem?:string, background=false, requestId?:number) =>
  invoke<CloudTrack|null>('download_track', { track: metadata(track), progress: new Channel<number>(update), requestId,
    ...(confirmedItem && {confirmedItem:libraryUrl(confirmedItem)}),
    ...(alternate && {alternate:libraryUrl(alternate.url)}),
    ...(background && {background:true}) });
export const attachTrack = (track: CloudTrack) => invoke<boolean>('attach_track', { track: metadata(track) });
export const removeDownload = (url: string) => invoke<void>('remove_download', { url: catalogPage(url) ?? trackUrl(url) });

export function profileTracks(handle: string) {
  return invoke<CloudTrack[]>('profile_tracks', { handle });
}

export function publicTrack(hit: SearchHit): CloudTrack {
  const url = trackUrl(hit.url);
  return { url, title: hit.title, artist: `@${hit.handle}` };
}

export function parseEmbed(url: string, data: Record<string, unknown>): CloudTrack {
  const src = typeof data.html === 'string' && data.html.match(/\bsrc=["']([^"']+)["']/)?.[1];
  const source = src && src.replaceAll('&amp;', '&');
  const embed = source && URL.canParse(source) ? new URL(source) : null;
  const resource = embed?.searchParams.get('url') ?? '';
  const id = resource.match(/^https?:\/\/api\.soundcloud\.com\/tracks\/([1-9]\d{0,19})\/?$/)?.[1];
  if (embed?.origin !== 'https://w.soundcloud.com' || embed.pathname !== '/player/' || embed.username || embed.password || !id || typeof data.title !== 'string') {
    throw new Error('Нужна ссылка на отдельный трек, доступный для встраивания.');
  }
  const artist = typeof data.author_name === 'string' ? data.author_name : 'SoundCloud';
  const suffix = ' by ' + artist;
  const title = data.title.endsWith(suffix) ? data.title.slice(0, -suffix.length) : data.title;
  const artwork = typeof data.thumbnail_url === 'string' && /^https:\/\/[\w-]+\.sndcdn\.com\//i.test(data.thumbnail_url)
    ? data.thumbnail_url : undefined;
  return { url, title, artist, artwork, widgetId: id };
}

export async function resolveTrack(link: string, signal: AbortSignal): Promise<CloudTrack> {
  const url = trackUrl(link);
  const params = new URLSearchParams({ format: 'json', url });
  let response: Response;
  try {
    response = await fetch(`https://soundcloud.com/oembed?${params}`, {
      signal: AbortSignal.any([signal, AbortSignal.timeout(12000)]),
      credentials: 'omit', referrerPolicy: 'no-referrer', priority: 'low',
    });
  } catch {
    throw new Error('Не удалось связаться с SoundCloud. Проверьте подключение к сети.');
  }
  if (response.status === 429) throw new Error('SoundCloud временно ограничил запросы. Попробуйте позже.');
  if (!response.ok) throw new Error('SoundCloud не нашёл трек или запретил встраивание. Проверьте ссылку.');
  if (!response.headers.get('content-type')?.includes('application/json')) {
    throw new Error('SoundCloud не вернул данные трека. Попробуйте позже.');
  }
  return parseEmbed(url, await response.json());
}

export type SearchHit = { url: string; title: string; handle: string; artist?: string };

let sequence = 0;
export async function searchTracks(query: string, signal: AbortSignal) {
  const requestId = ++sequence;
  const cancel = () => { void invoke('cancel_search', { requestId }).catch(() => {}); };
  signal.throwIfAborted();
  signal.addEventListener('abort', cancel, { once: true });
  try {
    return await invoke<SearchHit[]>('search', { query, requestId });
  } finally {
    signal.removeEventListener('abort', cancel);
  }
}

export class ResultMetadata {
  private readonly controller = new AbortController();
  private readonly pending = new Map<string, Promise<CloudTrack>>();
  private readonly resolve: typeof resolveTrack;

  constructor(resolve = resolveTrack) { this.resolve = resolve; }

  get signal() { return this.controller.signal; }

  get(url: string) {
    const existing = this.pending.get(url);
    if (existing) return existing;
    const request = this.resolve(url, this.controller.signal).catch(error => {
      this.pending.delete(url);
      throw error;
    });
    this.pending.set(url, request);
    return request;
  }

  async populate(hits: SearchHit[], update: (track: CloudTrack) => void) {
    const jobs = hits.values();
    const load = async () => {
      for (const hit of jobs) {
        if (this.controller.signal.aborted) break;
        let track: CloudTrack;
        try { track = await this.get(hit.url); }
        catch { continue; }
        if (!this.controller.signal.aborted) update(track);
      }
    };
    await Promise.all(Array.from({ length: Math.min(3, hits.length) }, load));
  }

  cancel() { this.controller.abort(); }
}

