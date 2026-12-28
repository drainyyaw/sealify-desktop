import { invoke } from '@tauri-apps/api/core';
import { services, sourceOf } from './Catalog.ts';
import type { CloudTrack } from './SoundCloud.ts';
import { likesLimit, publicLikes, type SetIssue } from './SoundCloudSet.ts';
import type { Preview, Progress, TransferService } from './Playlists.ts';

export { likesLimit };
export type LikesSource={service:TransferService; url:string; handle?:string};
export const accounts={yandex:'https://music.yandex.ru/collection/tracks',spotify:'https://open.spotify.com/collection/tracks',soundcloud:'https://soundcloud.com/you/likes'};

export function likesLink(input:string):LikesSource|undefined {
  const value=input.trim();
  if (!value || value.length>2048 || /[\\\u0000-\u001f]/.test(value)) return;
  const raw=value.split(/[?#]/,1)[0].replace(/\/$/,'').replace(/^https:\/\//i,'');
  if (/^music\.yandex\.(?:ru|by|kz|com|uz)\/collection\/tracks$/i.test(raw)) return {service:'yandex',url:accounts.yandex};
  if (/^(?:open\.spotify\.com\/(?:intl-[a-z]{2}\/)?collection\/tracks|spotify:collection:tracks)$/i.test(raw)) return {service:'spotify',url:accounts.spotify};
  if (/^(?:(?:m|www)\.)?soundcloud\.com\/you\/likes$/i.test(raw)) return {service:'soundcloud',url:accounts.soundcloud};
  const handle=raw.match(/^(?:(?:m|www)\.)?soundcloud\.com\/([\w-]{1,128})\/(?:likes|favorites)$/i)?.[1]?.toLowerCase();
  if (!handle || /^(?:you|search|discover|stations|settings|stream|upload|pages|connect)$/.test(handle)) return;
  return {service:'soundcloud',url:`https://soundcloud.com/${handle}/likes`,handle};
}

export function profileLikes(input:string) {
  const handle=input.trim().match(/^(?:@|(?:https:\/\/)?(?:(?:m|www)\.)?soundcloud\.com\/)?([\w-]{1,128})\/?(?:[?#].*)?$/i)?.[1];
  return handle ? likesLink(`https://soundcloud.com/${handle}/likes`) : undefined;
}

type Collection={tracks:CloudTrack[];total:number;received:number;issues?:SetIssue[]};
type Report=(p:Progress)=>void;

export function spotifyLibrary(text:string):Collection {
  let rows:unknown;
  try {rows=JSON.parse(text.replace(/^\uFEFF/,''))?.tracks;} catch {}
  if (!Array.isArray(rows)) throw new Error('Выберите YourLibrary.json из архива данных Spotify.');
  const tracks:CloudTrack[]=[];
  const field=(s:unknown,length:number)=>typeof s==='string' ? s.trim().slice(0,length) : '';
  for (const row of rows.slice(0,likesLimit)) {
    const id=field(row?.uri,128).match(/^(?:spotify:track:|https:\/\/open\.spotify\.com\/track\/)([a-zA-Z0-9]{22})$/)?.[1];
    const title=field(row?.track ?? row?.name,500), artist=field(row?.artist,200);
    if (!id || !title || !artist) continue;
    tracks.push({url:`https://open.spotify.com/track/${id}`,title,artist,albumTitle:field(row.album,240)||undefined,
      durationMs:Number.isSafeInteger(row.duration_ms) && row.duration_ms>0 && row.duration_ms<=86400000 ? row.duration_ms : undefined,
      catalog:{provider:'spotify',downloadable:false}});
  }
  return {tracks,total:rows.length,received:Math.min(rows.length,likesLimit)};
}

async function yandexLikes(signal:AbortSignal,progress:Report):Promise<Collection> {
  const {ids,total}=await invoke<{ids:(string|null)[];total:number}>('yandex_likes');
  const tracks:CloudTrack[]=[];
  for (let i=0;i<ids.length;i+=100) {
    signal.throwIfAborted();
    const batch=ids.slice(i,i+100).filter((id):id is string=>!!id);
    if (batch.length) tracks.push(...await invoke<CloudTrack[]>('yandex_liked_tracks',{ids:batch}));
    signal.throwIfAborted();
    progress({received:Math.min(i+100,ids.length),total,found:tracks.length});
  }
  return {tracks,total,received:ids.length};
}

export function likeTrackKey(url:string) {
  return url.replace(/^https:\/\/music\.yandex\.ru\/album\/\d+\/track\//,'https://music.yandex.ru/track/');
}

export async function checkLikes(source:LikesSource,signal:AbortSignal,progress:Report,file?:File):Promise<Preview> {
  signal.throwIfAborted();
  const {service,handle,url}=source;
  let result:Collection;
  if (service==='spotify') {
    if (!file || file.size>16*1024*1024) throw new Error('Выберите файл YourLibrary.json размером до 16 МБ.');
    const text=await file.text();
    signal.throwIfAborted();
    result=spotifyLibrary(text);
  } else if (service==='soundcloud') {
    if (!handle) throw new Error('Вместо /you/likes вставьте ссылку на свой профиль: soundcloud.com/имя/likes.');
    result=await publicLikes(handle,signal,progress);
  } else result=await yandexLikes(signal,progress);
  signal.throwIfAborted();
  const unique=new Map<string,CloudTrack>();
  let duplicates=0;
  for (const track of result.tracks) {
    if (sourceOf(track)!==service || !track.title.trim() || !track.artist.trim() || (service==='soundcloud' && !track.durationMs)) continue;
    const key=likeTrackKey(track.url);
    if (unique.has(key)) duplicates++;
    else unique.set(key,track);
  }
  const tracks=[...unique.values()];
  const total=Math.max(result.total,tracks.length+duplicates);
  const title=handle ? `Лайки · @${handle}` : `Мои лайки · ${services[service]}`;
  return {playlist:{url,title,tracks},total,duplicates,issues:result.issues ?? [],missing:[],failures:0,
    guestSpotify:false,unchecked:Math.max(0,total-result.received)};
}
