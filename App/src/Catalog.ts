import { invoke } from '@tauri-apps/api/core';
import type { CloudTrack } from './SoundCloud';

export const services = {
  all: 'Все источники', soundcloud: 'SoundCloud', hearthis: 'HearThis', archive: 'Internet Archive',
  ccmixter: 'ccMixter', openverse: 'Openverse', audius: 'Audius', jamendo: 'Jamendo',
  audiomack: 'Audiomack', apple: 'Apple Music', spotify: 'Spotify', deezer: 'Deezer', youtube: 'YouTube',
  vk:'VK Музыка', yandex:'Яндекс Музыка', ytmusic:'YouTube Music',
};
export type Service = keyof typeof services;
export type Provider = Exclude<Service, 'all' | 'soundcloud'>;
export type CatalogInfo = { provider: Provider; downloadable: boolean; license?: string | null; playlist?:string };
export const directProviders = ['hearthis','archive','ccmixter','openverse','audius','jamendo'] as const;
export const musicServices=['vk','yandex','ytmusic','deezer','apple'] as const;
export type MusicService=typeof musicServices[number] | 'youtube' | 'spotify' | 'audiomack';
export const profileServices = ['yandex'] as const;
export type ProfileService = typeof profileServices[number];
export const playbackProviders = ['all','soundcloud',...musicServices,...directProviders] as const;
export const providers = ['all','soundcloud',...musicServices,...directProviders] as const;
export type DefaultSource=typeof playbackProviders[number];
export type SearchSource=typeof providers[number];
export const defaultSource=(source?:string):DefaultSource=>playbackProviders.find(p=>p===source) ?? 'all';
export const defaultSearch=(source?:string):SearchSource=>providers.find(p=>p===source) ?? 'all';
export const sourceOf=(track:CloudTrack)=>track.catalog?.provider ?? 'soundcloud';
export const inBrowser = ['jamendo','audius','openverse','spotify',...musicServices] as const;
export const musicService=(page:string):MusicService|undefined=>page.startsWith('https://music.yandex.ru/') ? 'yandex' :
  page.startsWith('https://music.youtube.com/') ? 'ytmusic' : page.startsWith('https://vk.ru/') ? 'vk' :
  page.startsWith('https://www.youtube.com/') ? 'youtube' : page.startsWith('https://open.spotify.com/') ? 'spotify' :
  page.startsWith('https://www.deezer.com/') ? 'deezer' : page.startsWith('https://music.apple.com/') ? 'apple' :
  page.startsWith('https://audiomack.com/') ? 'audiomack' : undefined;
export type MusicPage={provider:MusicService;title:string;artist?:string;artwork?:string;date?:string;total?:number;collection:boolean;tracks:CloudTrack[];widgetPage?:string};
export const musicPage=(page:string)=>invoke<MusicPage>('music_link',{url:libraryUrl(page)});
let searchSequence=0;
export const nextSearchId=()=>++searchSequence;
const nativeProviders = new Set<Provider>(directProviders);
export const reference = (track: CloudTrack) => !!track.catalog && !nativeProviders.has(track.catalog.provider);
export const publicMark='https://creativecommons.org/publicdomain/mark/1.0/';
export const native = (track?: CloudTrack) => !!track && (track.catalog ? track.catalog.license!==publicMark && nativeProviders.has(track.catalog.provider) : track.access === 'rss');
export const playableSource = (track: CloudTrack) => native(track) ||
  (!track.catalog && track.access === 'widget' && !!track.widgetId);
export const sourceName = (track: CloudTrack) => services[sourceOf(track)];

export function yandexTrack(track:CloudTrack) {
  return track.catalog?.provider==='yandex' && !track.fromLikes &&
    /^https:\/\/music\.yandex\.ru\/(?:album\/[1-9]\d{0,19}\/)?track\/[1-9]\d{0,19}$/.test(track.url);
}

export function credit(track: CloudTrack) {
  const license = track.catalog?.license;
  if (!license) return '';
  if (license===publicMark) return 'PDM 1.0';
  const parts = license.split('/');
  return parts[4] === 'zero' ? 'CC0' : `CC ${parts[4]?.toUpperCase()} ${parts[5]}`;
}

export function catalogPage(input: string): string | undefined {
  let url: URL;
  const raw=input.trim().replace(/^(?=(?:music\.(?:yandex\.(?:ru|by|kz|com|uz)|youtube\.com|apple\.com)|(?:m\.|www\.)?vk\.(?:ru|com)|open\.spotify\.com|(?:www\.)?deezer\.com|youtu\.be|(?:(?:www|m)\.)?youtube\.com|audiomack\.com)\/)/i,'https://');
  if (raw.length>2048 || raw.includes('\\')) return;
  try { url = new URL(raw); } catch { return; }
  if (url.protocol !== 'https:' || url.port || url.username || url.password) return;
  const path = url.pathname.replace(/\/$/, '');
  const page = url.origin + path;
  switch (url.hostname) {
    case 'music.yandex.ru': case 'music.yandex.by': case 'music.yandex.kz': case 'music.yandex.com': case 'music.yandex.uz': {
      if (/^\/(?:album\/\d{1,20}(?:\/track\/\d{1,20})?|track\/\d{1,20}|artist\/\d{1,20}|users\/[\w.~-]{1,128}\/playlists\/\d{1,20}|playlists\/(?:ps\.)?[a-f\d]{8}(?:-[a-f\d]{4}){3}-[a-f\d]{12})$/i.test(path)) return `https://music.yandex.ru${path}`;
      return;
    }
    case 'vk.ru': case 'vk.com': case 'm.vk.ru': case 'm.vk.com': case 'www.vk.ru': case 'www.vk.com': {
      const list=path.match(/^\/(?:music\/(?:playlist|album)\/|audio_playlist)(-?\d{1,20}_\d{1,20})(?:_[\w-]+)?$/)?.[1]
        ?? (path==='/audio' ? url.searchParams.get('act')?.match(/^audio_playlist(-?\d{1,20}_\d{1,20})(?:_[\w-]+)?$/)?.[1] : undefined)
        ?? (/^\/(?:music|audios-?\d+|audio)$/.test(path) ? url.searchParams.get('z')?.match(/^audio_playlist(-?\d{1,20}_\d{1,20})(?:_[\w-]+)?(?:\/.*)?$/)?.[1] : undefined);
      if (list) return `https://vk.ru/music/playlist/${list}`;
      const audio=path.match(/^\/music\/track\/(-?\d{1,20}_\d{1,20})$/)?.[1];
      if (audio) return `https://vk.ru/audio${audio}`;
      if (/^\/(?:audio-?\d{1,20}_\d{1,20}|music\/song\/[\w-]{6,160})$/.test(path)) return `https://vk.ru${path}`;
      return;
    }
    case 'music.youtube.com': {
      const v=url.searchParams.get('v'), list=url.searchParams.get('list');
      if (path==='/watch' && v && /^[\w-]{11}$/.test(v)) return `https://music.youtube.com/watch?v=${v}`;
      if (path==='/playlist' && list && /^[\w-]{10,100}$/.test(list)) return `https://music.youtube.com/playlist?list=${list}`;
      return;
    }
    case 'hearthis.at': case 'audius.co': return /^\/[\w.~-]+\/[\w.~-]+$/.test(path) ? page : undefined;
    case 'archive.org': return /^\/details\/[\w.~-]+(?:\/[^/]+\.mp3)?$/i.test(path) && !/%(?:2f|5c)/i.test(path) ? page : undefined;
    case 'ccmixter.org': return /^\/files\/[\w.~-]+\/\d+$/.test(path) ? page : undefined;
    case 'openverse.org': return /^\/audio\/[\da-f]{8}(?:-[\da-f]{4}){3}-[\da-f]{12}$/i.test(path) ? page : undefined;
    case 'jamendo.com': case 'www.jamendo.com': {
      const id = path.match(/^\/(?:[a-z]{2}\/)?track\/(\d+)(?:\/[^/]+)?$/)?.[1];
      return id ? `https://www.jamendo.com/track/${id}` : undefined;
    }
    case 'audiomack.com': return /^\/[\w.~-]+\/(song|album|playlist)\/[\w.~-]+$/.test(path) ? page : undefined;
    case 'music.apple.com': {
      const id = url.searchParams.get('i');
      if (/^\/[a-z]{2}\/(album|song)\/[^/]+\/\d+$/.test(path)) return page + (id && /^\d+$/.test(id) ? `?i=${id}` : '');
      return;
    }
    case 'open.spotify.com': {
      const id = path.match(/^\/(?:intl-[a-z]{2}\/)?(track|album|playlist)\/([a-zA-Z0-9]{22})$/);
      return id ? `${url.origin}/${id[1]}/${id[2]}` : undefined;
    }
    case 'deezer.com': case 'www.deezer.com': {
      const id = path.match(/^\/(?:[a-z]{2}\/)?(track|album|playlist)\/(\d+)$/);
      return id ? `https://www.deezer.com/${id[1]}/${id[2]}` : undefined;
    }
    case 'youtu.be': case 'www.youtube.com': case 'm.youtube.com': case 'youtube.com': {
      const list=url.searchParams.get('list');
      if (url.hostname!=='youtu.be' && path==='/playlist' && list && /^[\w-]{10,100}$/.test(list)) return `https://music.youtube.com/playlist?list=${list}`;
      const id = url.hostname === 'youtu.be' ? path.slice(1) : path === '/watch' ? url.searchParams.get('v') : path.match(/^\/shorts\/([\w-]+)$/)?.[1];
      return id && /^[\w-]{11}$/.test(id) ? `https://www.youtube.com/watch?v=${id}` : undefined;
    }
  }
}

export const siteOnly = (page: string) => /^https:\/\/open\.spotify\.com\/(album|playlist)\//.test(page)
  || (page.startsWith('https://audiomack.com/') && page.includes('/playlist/'));

export function libraryUrl(input: string) {
  const page = catalogPage(input);
  if (!page) throw new Error('Некорректная ссылка на трек.');
  return page;
}

export const browseSource = (service: Provider, query: string) => invoke<void>('open_catalog_search', {service,query});
export const viewPage = (url: string) => invoke<void>('open_track_page', {url});
export const resolvePage = (url: string) => invoke<CloudTrack[]>('catalog_link', {url:libraryUrl(url)});

export const normalize = (value: string) => value.normalize('NFKC').trim().toLowerCase()
  .replace(/[’‘]/g,"'").replace(/\s+/g,' ');

export function mainArtist(track: CloudTrack) {
  return track.artist.split(/,\s+|\s+(?:&|feat\.?|ft\.?)\s+/i)[0].trim();
}

type Recording = Pick<CloudTrack,'title' | 'artist' | 'durationMs' | 'isrc' | 'upc'>;
export function identity(track: Recording) {
  let title = normalize(track.title);
  const feature = title.match(/\s*(?:[(\[]\s*(?:feat|ft)\.?|\b(?:feat|ft)\.?)\s+([^)\]]+?)\s*(?:[)\]]|$)/i);
  if (feature?.index !== undefined) title = (title.slice(0, feature.index) + title.slice(feature.index + feature[0].length)).trim();
  const credits = normalize(track.artist) + (feature ? `, ${feature[1]}` : '');
  const artists = credits.split(/,\s*(?:&\s*)?|\s+(?:&|feat\.?|ft\.?|with|pres\.?|x)\s+/i)
    .filter(Boolean)
    .map(name => name.replace(/^@+/, ''));
  return [title, ...artists].join('\n');
}

export function matchRecording(wanted: Recording, candidates: CloudTrack[]) {
  const key = identity(wanted);
  const options = candidates.filter(track => !track.fromLikes && native(track) && identity({...track,artist:track.credits || track.artist}) === key &&
    (!wanted.isrc || !track.isrc || wanted.isrc===track.isrc) && (!wanted.upc || !track.upc || wanted.upc===track.upc) &&
    (!wanted.durationMs || (!!track.durationMs && Math.abs(wanted.durationMs - track.durationMs) <= 1500)));
  return options.length === 1 ? options[0] : undefined;
}

export function uniqueTracks(tracks: CloudTrack[]) {
  const seen = new Set<string>();
  const identities = new Map<string, CloudTrack[]>();
  const counters=new Map<string,number>();
  const distinct=tracks.filter(track => {
    // A widget may supply a play count for an earlier RSS entry with the same URL.
    if(track.plays!=null && !track.catalog)counters.set(track.url,track.plays);
    if (seen.has(track.url)) return false;
    seen.add(track.url);
    if (!track.durationMs || reference(track)) return true;
    const key = `${track.artist.trim()}\n${track.title.trim()}`.toLowerCase().normalize('NFC');
    const other = identities.get(key) ?? [];
    if (other.some(item => item.catalog?.provider !== track.catalog?.provider &&
        (!item.isrc || !track.isrc || item.isrc===track.isrc) && Math.abs(item.durationMs! - track.durationMs!) <= 1500)) return false;
    other.push(track);
    identities.set(key, other);
    return true;
  });
  if(counters.size)distinct.forEach((t,i)=>{
    const plays=counters.get(t.url);
    if(plays!=null && t.plays==null)distinct[i]={...t,plays};
  });
  return distinct;
}
