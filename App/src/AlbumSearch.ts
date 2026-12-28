import { invoke } from '@tauri-apps/api/core';
import { catalogPage, musicPage, musicService, normalize, resolvePage } from './Catalog.ts';
import { releaseName, releaseType, type Credit, type Release } from './Artists.ts';
import type { Edition } from './Editions.ts';
import type { SoundCloudAlbum } from './SoundCloudAlbums';
import { MemoryCache } from './MemoryCache.ts';
import { searchText, songSearch } from './SearchText.ts';

export const albumSources=['yandex','deezer','ytmusic','apple'] as const;
export type AlbumSource=typeof albumSources[number];
export type AlbumCard={provider:AlbumSource;page:string;artist:string;title:string;date:string;count?:number;artwork?:string;single?:boolean};

const cards=new MemoryCache<AlbumCard[]>(64,300_000);
const requests=new Map<string,Promise<AlbumCard[]>>();
const albums=new MemoryCache<Edition>(36,300_000);
const pending=new Map<string,Promise<Edition>>();

function validCard(item:AlbumCard,source:AlbumSource) {
  if (!item?.artist?.trim() || !item.title?.trim() || item.provider!==source || !item.page ||
      catalogPage(item.page)!==item.page || musicService(item.page)!==source) return false;
  if (source==='ytmusic') return item.page.includes('/playlist?list=OLAK5uy_');
  if (source==='apple') return /\/album\/[^/]+\/\d+$/.test(item.page);
  return /\/album\/\d+$/.test(item.page);
}

async function list(source:AlbumSource,query:string) {
  const key=JSON.stringify([source,normalize(query)]);
  const cached=cards.get(key);
  if (cached) return cached;
  const loading=requests.get(key);
  if (loading) return loading;
  const job=invoke<AlbumCard[]>('album_search',{source,query})
    .then(result=>{
      if (!Array.isArray(result)) return [];
      const items=result.filter(item=>validCard(item,source));
      if (items.length) cards.set(key,items);
      return items;
    }).finally(()=>requests.delete(key));
  requests.set(key,job);
  return job;
}

export type ArtistChoice={id:string;name:string;genre?:string;count?:number};
export type ArtistAlbums={id?:string;choices:ArtistChoice[];releases:AlbumCard[];next?:number};
const artistPages=new MemoryCache<ArtistAlbums>(64,300_000);
const pendingPages=new Map<string,Promise<ArtistAlbums>>();

export const yandexDiscography=(artist:string,id?:string,page=0)=>discography('yandex',artist,id,page);
export const deezerDiscography=(artist:string,id?:string,page=0)=>discography('deezer',artist,id,page);

async function discography(source:'yandex'|'deezer',artist:string,id:string|undefined,page:number) {
  const key=JSON.stringify([source,normalize(artist),id,page]);
  const cached=artistPages.get(key);
  if (cached) return cached;
  const loading=pendingPages.get(key);
  if (loading) return loading;
  const job=invoke<ArtistAlbums>(`${source}_releases`,{artist,id:id ?? null,page}).then(result=>{
    if (!Array.isArray(result?.releases) || !Array.isArray(result.choices) || id && result.id!==id) throw Error('Нет дискографии.');
    const data:ArtistAlbums={id:result.id,choices:result.choices.filter(c=>/^[1-9]\d{0,19}$/.test(c.id)),
      releases:result.releases.filter(card=>validCard(card,source)),next:result.next===page+1 ? result.next : undefined};
    if (data.releases.length || data.choices.length) artistPages.set(key,data);
    return data;
  }).finally(()=>pendingPages.delete(key));
  pendingPages.set(key,job);
  return job;
}

export function appendAlbums(current:AlbumCard[],added:AlbumCard[]) {
  return [...new Map([...current,...added].map(item=>[item.page,item])).values()];
}
export const searchAlbums=(source:AlbumSource,query:string)=>list(source,query.trim());

export function rankedAlbums(query:string,items:AlbumCard[]) {
  const search=songSearch(query);
  const unique=new Map(items.map(item=>[item.page,item]));
  const matches=[...unique.values()].filter(item=>search.score(item)>=70);
  return search.rank(matches.sort((a,b)=>albumSources.indexOf(a.provider)-albumSources.indexOf(b.provider)));
}

export function cardRelease(card:AlbumCard):Release {
  return {id:card.page,page:card.page,card,title:card.title,artwork:card.artwork,date:card.date || '',count:card.count ?? 0,guest:false,tracks:[]};
}

export type DiscSource='soundcloud'|'yandex'|'apple'|'deezer';
export const discSources:DiscSource[]=['soundcloud','yandex','apple','deezer'];
export function releaseSources(item:Release) {
  return discSources.filter(s=>s==='apple' ? /^\d+$/.test(item.id) || item.card?.provider===s : !!item[s] || item.card?.provider===s);
}

function titleKey(item:Release) {
  let title=releaseName(item);
  if (item.id===item.soundcloud?.page) {
    const prefix=title.match(/^(.+?)\s+[-–—:]\s+(.+)$/u);
    if (prefix && normalize(prefix[1]).split(/\s+&\s+|,\s+/).includes(normalize(item.soundcloud.artist))) {
      title=prefix[2].replace(/\s+hosted by [\p{L}\p{N}_ .-]+$/iu,'');
    }
  }
  return searchText(title) || normalize(title);
}

export function mergeReleases(base:Release[],other:AlbumCard[],namesake=false,sound:SoundCloudAlbum[]=[]) {
  if (!other.length && !sound.length) return base;
  const result=base.slice();
  const byTitle=new Map<string,number[]>();
  const indexTitle=(item:Release,i:number)=>{
    if (item.guest) return;
    const key=titleKey(item);
    const indices=byTitle.get(key) ?? [];
    indices.push(i);
    byTitle.set(key,indices);
  };
  base.forEach(indexTitle);
  const seen=new Set(base.map(r=>r.page));
  function add(release:Release,source:'yandex'|'deezer'|'soundcloud') {
    if (seen.has(release.page)) return;
    seen.add(release.page);
    const sameTitle=(byTitle.get(titleKey(release)) ?? []).filter(i=>
      !result[i][source] && result[i].card?.provider!==source &&
      (releaseType(result[i])==='Сингл')===(releaseType(release)==='Сингл'));
    const matches=sameTitle.filter(i=>{
      const item=result[i];
      if (sameTitle.length===1 && item.count>=3 && release.count>=3 &&
          (item.count===release.count || item.date && item.date.slice(0,4)===release.date.slice(0,4))) return true;
      if (!item.date || !release.date) return item.count>0 && item.count===release.count;
      const tolerance=(source==='soundcloud' || item.soundcloud) && sameTitle.length===1 ? 14 : 7;
      return Math.abs(Date.parse(item.date)-Date.parse(release.date))<=tolerance*86400000;
    });
    const exact=matches.filter(i=>result[i].count===release.count);
    const index=exact.length===1 ? exact[0] : matches.length===1 ? matches[0] : undefined;
    if (index===undefined) {
      indexTitle(release,result.length);
      result.push(release);
    } else {
      const prior=result[index];
      result[index]={...prior,[source]:release.soundcloud ?? release.card,artwork:prior.artwork || release.artwork,
        date:prior.date || release.date,count:prior.count || release.count};
    }
  }
  for (const card of other) if (card.provider==='yandex') add(cardRelease(card),'yandex');
  for (const album of sound) {
    add({id:album.page,page:album.page,title:album.title,artwork:album.artwork,date:album.date || '',
      count:album.total,guest:false,tracks:[],soundcloud:album},'soundcloud');
  }
  for (const card of other) if (card.provider==='deezer') add(cardRelease(card),'deezer');
  if (namesake) {
    const shared=result.filter(item=>item.yandex && item.count>=3 && item.date);
    if (shared.length>=3) {
      const first=Math.min(...base.filter(item=>!item.guest && item.date).map(item=>Number(item.date.slice(0,4))));
      for (const item of result) {
        if (!item.soundcloud && item.card?.provider==='yandex' && item.card.artist.includes(', ') && item.date && Number(item.date.slice(0,4))<=first-5) item.unconfirmed=true;
      }
    }
  }
  return result.sort((a,b)=>b.date.localeCompare(a.date));
}

export async function openAlbum(card:AlbumCard,refresh=false):Promise<Edition> {
  const {provider,page}=card;
  if (!validCard(card,provider)) throw Error('Некорректная ссылка на релиз.');
  const hit=!refresh && albums.get(page);
  if (hit) return hit;
  const loading=pending.get(page);
  if (loading) return loading;
  const job=(async()=>{
    const data=provider==='yandex' || provider==='ytmusic' ? await musicPage(page) : undefined;
    if (data && (data.provider!==provider || !data.collection)) throw Error('Ожидался альбом.');
    const tracks=data?.tracks ?? await resolvePage(page);
    if (!tracks?.length || tracks.length>200 || tracks.some(t=>t.catalog?.provider!==provider || musicService(t.url)!==provider ||
        catalogPage(t.url)!==t.url || provider==='yandex' && !t.url.startsWith(`${page}/track/`) ||
        provider==='deezer' && !t.url.includes('/track/') || provider==='ytmusic' && !t.url.includes('/watch?v=') ||
        provider==='apple' && !t.url.includes('?i=') && !t.url.includes('/song/'))) throw Error('Нет треклиста.');
    const result:Edition={provider,page,tracks,artist:data?.artist || card.artist,title:data?.title || card.title,
      artwork:data?.artwork || card.artwork,date:data?.date || card.date || ''};
    albums.set(page,result);
    return result;
  })().finally(()=>pending.delete(page));
  pending.set(page,job);
  return job;
}

export function albumCredits(data:Edition):Credit[] {
  return data.tracks.map((t,i)=>{
    const [disc,number]=t.albumPosition ?? [1,i+1];
    return {id:`${data.page}:${i}`,page:t.url,title:t.title,artist:t.artist,durationMs:t.durationMs,disc,number,isrc:t.isrc,upc:t.upc};
  });
}
