import { invoke } from '@tauri-apps/api/core';
import { MemoryCache } from './MemoryCache.ts';
import { trackUrl, type CloudTrack } from './SoundCloud.ts';
import type { Listing, Release } from './Artists';
import type { SetIndex } from './SoundCloudSet';

export type SoundCloudAlbum=SetIndex & {page:string;artist:string;date:string;artwork?:string;ep:boolean;single:boolean};
type Discography={userId:string;artist:string;limited:boolean;releases:SoundCloudAlbum[]};
const cache=new MemoryCache<Discography>(20,180_000);
const pending=new Map<string,Promise<Discography>>();

export async function soundCloudReleases(handle:string,refresh=false) {
  if (!/^[\w-]{1,128}$/.test(handle)) throw Error('Неверный профиль SoundCloud.');
  const cached=!refresh && cache.get(handle);
  if (cached) return cached;
  const loading=pending.get(handle);
  if (loading) return loading;
  const job=invoke<Discography>('soundcloud_releases',{handle}).then(data=>{
    if (!Array.isArray(data?.releases) || !data.artist?.trim() || !/^[1-9]\d{0,19}$/.test(data.userId)) throw Error('Нет дискографии SoundCloud.');
    const prefix=`https://soundcloud.com/${handle}/sets/`;
    const releases=data.releases.filter(a=>a.page?.startsWith(prefix) && /^[\w-]{1,256}$/.test(a.page.slice(prefix.length)) &&
      a.title?.trim() && a.ids?.length>0 && a.ids.length===a.total && a.total<=2000 && Array.isArray(a.tracks) && Array.isArray(a.restricted))
      .map(a=>({...a,artist:data.artist}));
    const result={...data,releases};
    cache.set(handle,result);
    return result;
  }).finally(()=>pending.delete(handle));
  pending.set(handle,job);
  return job;
}

export function soundCloudTracks(album:SoundCloudAlbum,known:CloudTrack[]) {
  const ids=new Set(album.ids);
  const byId=new Map<number,CloudTrack>();
  for (const id of album.restricted) ids.delete(id);
  for (const t of [...album.tracks,...known]) {
    const id=Number(t.widgetId);
    if (!Number.isSafeInteger(id) || id<=0 || String(id)!==t.widgetId || !ids.has(id) || t.catalog || t.fromLikes || !t.durationMs || !t.title) continue;
    try {if (trackUrl(t.url)!==t.url) continue;} catch {continue;}
    byId.set(id,{...t,access:'widget',albumTitle:album.title,artwork:t.artwork || album.artwork});
  }
  return byId;
}

export function soundCloudRows(release:Release,album:SoundCloudAlbum,known:CloudTrack[],rss:CloudTrack[]):Listing[] {
  const byId=soundCloudTracks(album,known);
  const files=new Map(rss.filter(t=>t.access==='rss').map(t=>[t.url,t]));
  return album.ids.map((id,i)=>{
    const sound=id ? byId.get(id) : undefined;
    const file=sound && files.get(sound.url);
    const track=file ? {...sound,...file,albumTitle:album.title} : sound;
    const credit={id:`${album.page}:${i}`,number:i+1,disc:1,page:track?.url,title:track?.title ?? 'Трек недоступен',
      artist:track?.artist ?? album.artist,durationMs:track?.durationMs,editionOnly:true};
    return {credit,track,release};
  });
}
