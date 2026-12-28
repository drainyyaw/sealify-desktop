import { invoke } from '@tauri-apps/api/core';
import type { Credit, Listing, Release } from './Artists';
import { MemoryCache } from './MemoryCache.ts';
import type { Song } from './Session.svelte';
import { trackUrl, type CloudTrack } from './SoundCloud.ts';
import { uploadCredit } from './UploadCredit.ts';

export type TrackInfo = Song & {
  credit?:Credit; release?:Release; source?:string;
};

export function trackInfo(track:CloudTrack, display?:Credit, cover?:string, row?:Listing):TrackInfo {
  const label=display && (display.title!==track.title || display.artist!==track.artist) ? display : uploadCredit(track) ?? track;
  return {id:track.url,cloud:track,title:label.title || track.title,artist:label.artist || track.artist,
    durationMs:display?.durationMs || track.durationMs,artwork:cover || track.artwork || row?.release?.artwork,
    credit:display ?? row?.credit,release:row?.release};
}

export type SoundCloudDetails = {
  url:string; title:string; artist:string; artwork?:string; published?:string; genre?:string; description?:string; descriptionPreview?:boolean;
  license?:string; durationMs?:number; plays?:number; likes?:number; downloads?:number; commentCount?:number;
  comments:{author:string;body:string;date?:string}[];
};

export function soundCloudRequest(info:TrackInfo) {
  if (info.local!==undefined) return;
  const track=info.cloud;
  if (track && !track.catalog) {
    try {
      if (trackUrl(track.url)===track.url) return {kind:'track',url:track.url,id:track.widgetId};
    } catch {}
    return;
  }
  const {artist,title,durationMs}=info;
  if (!artist.trim() || !title.trim() || !durationMs || !Number.isSafeInteger(durationMs) ||
      durationMs<=0 || durationMs>86400000 || Array.from(`${artist} ${title}`).length>200) return;
  return {kind:'search',artist,title,durationMs};
}

type Request=NonNullable<ReturnType<typeof soundCloudRequest>>;
const cache=new MemoryCache<SoundCloudDetails|null>(32,120_000);
const pending=new Map<string,Promise<SoundCloudDetails|null>>();

export async function soundCloudDetails(request:Request) {
  const key=JSON.stringify(request);
  const cached=cache.get(key);
  if (cached!==undefined) return cached;
  const current=pending.get(key);
  if (current) return current;
  const task=invoke<SoundCloudDetails|null>('soundcloud_details',{request}).then(data=>{
    if (data && (trackUrl(data.url)!==data.url || (request.kind==='track' && data.url!==request.url) ||
        !Array.isArray(data.comments))) throw new Error('Некорректный ответ SoundCloud.');
    cache.set(key,data);
    return data;
  }).finally(()=>pending.delete(key));
  pending.set(key,task);
  return task;
}
