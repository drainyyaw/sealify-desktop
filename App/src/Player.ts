import { Channel, invoke } from '@tauri-apps/api/core';
import type { Transition } from './Flow';

export const downloadsTitle='скачэные';

export type LocalTrack = { id:string; index:number; title:string; fileTitle?:string; format:string; durationMs?:number; liked:boolean; likedAt?:number; added:number; bytes?:number; artist?:string; album?:string; coverExt?:string };
export type ImportSource = 'files' | 'folder' | 'zip' | 'drop';
export type ImportProgress = { added:number; checked:number };
export type Hit = [ms:number, kick:number, snap:number, direction:number];
export type ImportGroup = { title?:string|null; ids:string[]; cover?:string; names?:Record<string,string> };
export type ImportReport = { tracks:LocalTrack[]; groups?:ImportGroup[]; duplicates:number; skipped:number; limited:boolean; cancelled:boolean; error?:string };
export type Playback = {
  index: number | null;
  playing: boolean;
  ended: boolean;
  positionMs: number;
  durationMs: number | null;
  levels?: [number, number][];
  rhythm?: Hit[];
  overlapMs?: number;
  keylock?: boolean;
  fadeInMs?: number;
  volume: number;
};

export type Action =
  | { type: 'play'; value: number }
  | { type: 'mix'; value: {index:number;cue_ms:number;plan:Transition} }
  | { type: 'toggle' | 'next' | 'previous' | 'status' | 'stop' }
  | { type: 'volume' | 'seek'; value: number };

export function pickTracks(source:ImportSource, update:(state:ImportProgress)=>void,ticket?:string) {
  const progress=new Channel<ImportProgress>(update);
  return invoke<ImportReport|null>('pick_tracks',{source,progress,ticket});
}

export const cancelImport = () => invoke<void>('cancel_import');
export const importedTracks = () => invoke<LocalTrack[]>('imported_tracks');
export const importFavorite = (id:string,liked:boolean) => invoke<void>('import_favorite',{id,liked});
export const removeImport = (id:string) => invoke<void>('remove_import',{id});
export const importCover = (id:string) => invoke<string|null>('import_cover',{id});

export function control(action: Action) {
  return invoke<Playback>('control', { action });
}

export type ArchiveCopy = {page:string; durationMs:number};
export const warmAudio = (url: string, cacheMore=false, alternate?:ArchiveCopy) => invoke<void>('warm_audio', {url,cacheMore,alternate});
export const loadAudio = (url: string, offsetMs: number, alternate?:ArchiveCopy) => invoke<number>('load_audio', {url,offsetMs,alternate});
export const startAudio = (ticket: number, paused: boolean, transition?:Transition) => invoke<Playback>('start_audio', { ticket, paused,transition });

export function prepareLocal(upcoming: [number | null, number | null], replay: number[]) {
  return invoke<number[]>('prepare_local', { upcoming, replay });
}

export function formatTime(ms: number) {
  const seconds = Math.max(0, Math.floor(ms / 1000));
  const hours = Math.floor(seconds / 3600);
  const minutes = String(Math.floor(seconds / 60) % 60);
  return `${hours ? `${hours}:${minutes.padStart(2, '0')}` : minutes}:${String(seconds % 60).padStart(2, '0')}`;
}
