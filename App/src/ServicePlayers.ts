import { invoke } from '@tauri-apps/api/core';
import { catalogPage, musicPage, musicService, musicServices, nextSearchId, type MusicService } from './Catalog.ts';
import { MemoryCache } from './MemoryCache.ts';
import { matchingCredit } from './ReleaseSources.ts';
import { songSearch } from './SearchText.ts';
import type { CloudTrack } from './SoundCloud';

export type ServicePlayer={service:MusicService;page:string;src:string};

const vkRows=new Map<string,{row:CloudTrack;playlist?:string}>();
const loadedLists=new MemoryCache<boolean>(32,300_000);
const pendingLists=new Map<string,Promise<void>>();
let pinned:string[]=[];
export function configureVK(links:string[]) {
  const next=links.filter(page=>page.startsWith('https://vk.ru/music/playlist/') && catalogPage(page)===page).slice(0,12);
  for (const [key,item] of vkRows) {
    if (item.playlist && pinned.includes(item.playlist) && !next.includes(item.playlist)) vkRows.delete(key);
  }
  pinned=next;
}
export async function loadVK(signal:AbortSignal) {
  const jobs=pinned.filter(page=>!loadedLists.get(page) || ![...vkRows.values()].some(item=>item.playlist===page)).values();
  const worker=async()=>{
    for (const page of jobs) {
      if (signal.aborted) return;
      if (!pinned.includes(page)) continue;
      let job=pendingLists.get(page);
      if (!job) {
        job=musicPage(page).then(data=>{
          if (pinned.includes(page) && data?.provider==='vk' && data.tracks?.length) indexVK(page,data.tracks);
        }).catch(()=>{}).finally(()=>pendingLists.delete(page));
        pendingLists.set(page,job);
      }
      await job;
    }
  };
  if (pinned.length) await Promise.all([worker(),worker()]);
}
export const vkTrack=(page:string)=>vkRows.get(page)?.row;
export function indexVK(page:string,tracks:CloudTrack[]) {
  const list=catalogPage(page);
  if (list?.startsWith('https://vk.ru/music/playlist/')) {
    loadedLists.set(list,true);
    for (const [key,item] of vkRows) if (item.playlist===list) vkRows.delete(key);
  }
  for (const row of tracks) {
    if (row.catalog?.provider!=='vk' || row.fromLikes || catalogPage(row.url)!==row.url || musicService(row.url)!=='vk') continue;
    const playlist=list?.startsWith('https://vk.ru/music/playlist/') ? list : vkRows.get(row.url)?.playlist;
    vkRows.delete(row.url);
    vkRows.set(row.url,{row:playlist ? {...row,catalog:{...row.catalog,playlist}} : row,playlist});
    if (vkRows.size>500) vkRows.delete(vkRows.keys().next().value!);
  }
}
export function searchVK(term:string) {
  const search=songSearch(term);
  return search.rank([...vkRows.values()].map(item=>item.row).filter(row=>search.inLibrary(row))).slice(0,50);
}

export function servicePlayer(input?:string):ServicePlayer|undefined {
  const page=input && catalogPage(input);
  if (!page) return;
  const service=musicService(page);
  if (!service) return;
  const url=new URL(page);
  const path=url.pathname;
  const parts=path.slice(1).split('/');
  let src:string;
  switch (service) {
    case 'vk': {
      const list=parts[1]==='playlist' ? page : vkRows.get(page)?.playlist;
      if (!list) return;
      const [oid,pid]=list.split('/').at(-1)!.split('_');
      return {service,page:list,src:`https://vk.ru/widget_playlist.php?oid=${oid}&pid=${pid}`};
    }
    case 'yandex': {
      if (parts[0]==='playlists') return;
      const resource=parts[0]==='users' ? `/playlist/${parts[1]}/${parts[3]}` : path;
      src=`https://music.yandex.ru/iframe${resource}`;
      break;
    }
    case 'youtube': case 'ytmusic':
      src=`https://www.youtube.com/embed/${parts[0]==='playlist' ? `videoseries${url.search}` : url.searchParams.get('v')}`;
      break;
    case 'deezer':src=`https://widget.deezer.com/widget/dark${path}`;break;
    case 'audiomack':src=`https://audiomack.com/embed${path}`;break;
    case 'spotify':src=`https://open.spotify.com/embed${path}`;break;
    case 'apple':src=`https://embed.music.apple.com${path}${url.search}`;break;
  }
  return {service,page,src};
}

export type SongCredit=Pick<CloudTrack,'artist'|'title'|'durationMs'|'isrc'|'upc'|'albumTitle'|'fromLikes'>;

export function queuePlayer(track:CloudTrack):ServicePlayer|undefined {
  if (track.fromLikes || !track.catalog || !track.durationMs || !Number.isSafeInteger(track.durationMs) ||
      track.durationMs<=0 || track.durationMs>86400000 || catalogPage(track.url)!==track.url || musicService(track.url)!==track.catalog.provider) return;
  const page=track.url;
  switch (track.catalog.provider) {
    case 'vk': {
      if (!/^https:\/\/vk\.ru\/audio-?\d+_\d+$/.test(page)) return;
      const list=track.catalog.playlist;
      if (list && (!list.startsWith('https://vk.ru/music/playlist/') || catalogPage(list)!==list)) return;
      return servicePlayer(list || page);
    }
    case 'yandex': case 'deezer': if (!page.includes('/track/')) return; break;
    case 'ytmusic': case 'youtube': if (!page.includes('/watch?v=')) return; break;
    case 'apple': if (!page.includes('?i=') && !page.includes('/song/')) return; break;
    default: return;
  }
  return servicePlayer(page);
}

const references=new MemoryCache<CloudTrack[]>(100,180_000);
type SearchService=typeof musicServices[number];
export function rememberCatalog(source:SearchService,query:string,rows:CloudTrack[]) {
  if (source!=='vk' && rows.length) references.set(`${source}:${query.trim().toLowerCase()}`,rows);
}

export async function playerMatch(wanted:SongCredit,source:SearchService,signal:AbortSignal,allowMissingDuration=false) {
  if (wanted.fromLikes || (!wanted.durationMs && !allowMissingDuration) || signal.aborted) return;
  const query=`${wanted.artist} ${wanted.title}`;
  const requestId=nextSearchId();
  const cancel=()=>void invoke('cancel_catalog',{requestId}).catch(()=>{});
  signal.addEventListener('abort',cancel,{once:true});
  try {
    if (source==='vk') await loadVK(signal);
    const cached=source==='vk' ? searchVK(query) : references.get(`${source}:${query.trim().toLowerCase()}`);
    const rows=cached ?? await invoke<CloudTrack[]>('catalog_search',{source,query,requestId});
    if (signal.aborted || !Array.isArray(rows)) return;
    if (!cached) rememberCatalog(source,query,rows);
    return matchingCredit(wanted,wanted.albumTitle ?? '',rows.filter(t=>t.catalog?.provider===source && musicService(t.url)===source));
  } finally {signal.removeEventListener('abort',cancel);}
}

export async function otherPlayers(wanted:SongCredit, signal:AbortSignal,offer:(player:ServicePlayer)=>void) {
  if (wanted.fromLikes || !wanted.durationMs || signal.aborted) return;
  await Promise.allSettled(musicServices.map(async source=>{
    const row=await playerMatch(wanted,source,signal);
    const player=servicePlayer(row?.url);
    if (!signal.aborted && player) offer(player);
  }));
}
