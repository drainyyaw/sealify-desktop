import { invoke } from '@tauri-apps/api/core';
import { catalogPage, services, sourceOf } from './Catalog.ts';
import { soundCloudSet, type SetIssue } from './SoundCloudSet.ts';
import { playerMatch, queuePlayer } from './ServicePlayers.ts';
import { matchingCredit } from './ReleaseSources.ts';
import type { CloudTrack } from './SoundCloud.ts';

export type Playlist = {url:string; title:string; tracks:CloudTrack[]};
export type TransferService = 'yandex' | 'spotify' | 'soundcloud';
type Link = {url:string; service:TransferService};
type Page = {title?:string; total?:number; next?:number; tracks:CloudTrack[]; issues?:SetIssue[]};
export type Preview = {
  playlist:Playlist; total:number; duplicates:number; missing:CloudTrack[]; failures:number;
  unchecked:number; guestSpotify:boolean; issues:SetIssue[];
};
export type Progress = {received:number; checked?:number; found?:number; total?:number; individual?:boolean; title?:string};

export function playlistLink(input:string):Link|undefined {
  const raw=input.trim();
  if (!raw || raw.length>2048 || /[\\\u0000-\u001f]/.test(raw)) return;
  const page=catalogPage(raw.replace(/^spotify:playlist:([a-zA-Z0-9]{22})$/, 'https://open.spotify.com/playlist/$1'));
  if (page?.startsWith('https://music.yandex.ru/') && page.includes('/playlists/')) {
    const url=page.replace(/^https:\/\/music\.yandex\.ru\/playlists\/(?:ps\.)?/,'https://music.yandex.ru/playlists/ps.');
    return {url,service:'yandex'};
  }
  if (page?.startsWith('https://open.spotify.com/playlist/')) return {url:page,service:'spotify'};
  const match=raw.match(/^(?:https:\/\/)?(?:(?:m|www)\.)?soundcloud\.com(\/[\w-]{1,128}\/sets\/[\w-]{1,256})\/?(?:[?#].*)?$/i);
  if (match && !/^\/(?:you|discover|search|stations|settings)\//i.test(match[1])) return {url:`https://soundcloud.com${match[1]}`,service:'soundcloud'};
}

function supported(t:CloudTrack) {
  if (t.fromLikes || !t.durationMs || !t.title.trim() || !t.artist.trim()) return false;
  if (!t.catalog) return t.access==='widget' && !!t.widgetId;
  return ['yandex','deezer','ytmusic','youtube'].includes(t.catalog.provider) && !!queuePlayer(t);
}

async function spotifyMatch(track:CloudTrack,known:CloudTrack[],signal:AbortSignal) {
  if (track.fromLikes) return;
  const local=matchingCredit(track,track.albumTitle ?? '',known);
  if (local) return local;
  let failures=0;
  for (const service of ['yandex','deezer','ytmusic'] as const) {
    signal.throwIfAborted();
    try {
      const row=await playerMatch(track,service,signal,true);
      if (row && supported(row)) return row;
    } catch { failures++; }
  }
  if (failures===3) throw new Error('Каталоги не ответили. Повторите поиск.');
}

export async function checkPlaylist(link:Link, connected:boolean, known:CloudTrack[], signal:AbortSignal,
  progress:(value:Progress)=>void):Promise<Preview> {
  const {service,url}=link;
  const guestSpotify=service==='spotify' && !connected;
  const rows:CloudTrack[]=[];
  const issues:SetIssue[]=[];
  let title='', total=0;
  for (let page=0;page<20;page++) {
    signal.throwIfAborted();
    const data:Page=service==='soundcloud' ? await soundCloudSet(url,signal,progress) :
      await invoke<Page>('playlist_page',{url,page,connected});
    signal.throwIfAborted();
    if (!Array.isArray(data?.tracks) || data.tracks.some(t=>sourceOf(t)!==service || t.fromLikes)) throw new Error('Не удалось прочитать треклист.');
    title ||= data.title?.trim().slice(0,200) ?? '';
    rows.push(...data.tracks);
    if (data.issues) issues.push(...data.issues);
    total=Math.max(total, data.total ?? 0, rows.length);
    progress({received:rows.length,total,title});
    if (data.next==null) break;
    if (data.next!==page+1) throw new Error('Сервис вернул неверный номер страницы.');
  }

  const unique=new Map(rows.map(row=>[row.url,row]));
  const jobs=unique.values();
  const matches=new Map<string,CloudTrack>();
  const candidates=service==='spotify' ? [...new Map(known.filter(supported).map(t=>[t.url,t])).values()] : [];
  const found=new Set<string>();
  let checked=0, failures=0;
  async function worker() {
    for (const row of jobs) {
      signal.throwIfAborted();
      try {
        const track=service==='spotify' ? await spotifyMatch(row,candidates,signal) : row;
        if (track && supported(track)) {
          matches.set(row.url,track);
          found.add(track.url);
        }
      } catch { failures++; }
      signal.throwIfAborted();
      checked++;
      if (service==='spotify') progress({received:unique.size,checked,found:found.size,total,title});
    }
  }
  await Promise.all([worker(),worker()]);
  signal.throwIfAborted();
  const tracks=new Map<string,CloudTrack>();
  const missing:CloudTrack[]=[];
  for (const row of unique.values()) {
    const track=matches.get(row.url);
    if (!track) missing.push(row);
    else if (!tracks.has(track.url)) tracks.set(track.url,track);
  }
  const playlist={url,title:title || `Плейлист · ${services[service]}`,tracks:[...tracks.values()]};
  const unchecked=Math.max(0,total-(guestSpotify ? 100 : 2000));
  return {playlist,total,duplicates:rows.length-tracks.size-missing.length,missing,failures,unchecked,guestSpotify,issues};
}
