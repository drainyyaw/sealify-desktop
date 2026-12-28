import { invoke } from '@tauri-apps/api/core';
import { type Credit, type Listing, type Release, releaseName, artistDiscography, exactArtist, findArtists } from './Artists.ts';
import { catalogPage, identity, mainArtist, musicService, native, normalize, publicMark, type MusicPage, type Service } from './Catalog.ts';
import { openAlbum, searchAlbums, type AlbumCard } from './AlbumSearch.ts';
import { findAlternatives, maskedTitle, sameRelease } from './ReleaseSources.ts';
import type { CloudTrack } from './SoundCloud';
import { MemoryCache } from './MemoryCache.ts';

export type Source='deezer'|'audiomack'|'archive'|'yandex'|'ytmusic'|'apple';
export type AlbumTab=Service|'search';
export type Edition={provider:Source; artist:string; title:string; page:string; date:string; artwork?:string; tracks:CloudTrack[];
  creditIds?:(string|undefined)[]};
export type Copies=Map<string,CloudTrack[]>;
export type TabInfo={source:AlbumTab;count?:number};
const cache=new MemoryCache<Edition>(48,300_000);
const pending=new Map<string,Promise<Edition>>();
const remembered=new MemoryCache<CloudTrack[]>(512,150_000);
export const knownCopies=(track:CloudTrack)=>track.copies ?? remembered.get(track.url) ?? [];
export const marked=(track:CloudTrack)=>track.catalog?.provider==='archive' && track.catalog.license===publicMark;
export const archiveItem=(track:CloudTrack)=>marked(track) ? track.url.split('/').slice(0,5).join('/') : undefined;

async function appleEdition(artist:string,release:Release,refresh:boolean) {
  const title=releaseName(release);
  const matches=(items:AlbumCard[])=>items.filter(item=>sameRelease(item.title,title) && normalize(item.artist)===normalize(artist));
  let options=matches(await searchAlbums('apple',`${artist} ${title}`));
  if (!options.length) {
    const owner=exactArtist(artist,await findArtists(artist));
    if (owner?.id) {
      const disc=await artistDiscography(owner.id);
      options=matches(disc.releases.flatMap(item=>!item.guest && item.page ? [{...item,provider:'apple' as const,artist,page:item.page}] : []));
    }
  }
  if (options.length>1) options=options.filter(item=>item.count===release.count && datesAgree(item.date,release.date));
  if (options.length!==1) throw Error('Не удалось определить издание Apple Music.');
  return openAlbum(options[0],refresh);
}

async function edition(source:Source,artist:string,release:Release,upc?:string,refresh=false) {
  if (source==='apple') return appleEdition(artist,release,refresh);
  const card=source==='yandex' || source==='deezer' ? release[source] : undefined;
  if (card) {
    const result=await openAlbum(card,refresh).catch(()=>undefined);
    if (result) return result;
  }
  const album=releaseName(release);
  const hint=source==='yandex' ? {count:release.count,date:release.date} : undefined;
  const key=JSON.stringify([source,normalize(artist),normalize(album),upc,hint]);
  const hit=refresh ? undefined : cache.get(key);
  if (hit) return hit;
  let job=pending.get(key);
  if (!job) {
    job=invoke<Edition>('release_edition',{source,artist,album,upc:upc ?? null,hint}).then(data=>{
      if (data?.provider!==source || !Array.isArray(data.tracks) || !data.tracks.length || catalogPage(data.page)!==data.page ||
          data.tracks.some(row=>row.catalog?.provider!==source)) throw Error();
      cache.set(key,data);
      return data;
    }).finally(()=>pending.delete(key));
    pending.set(key,job);
  }
  return job;
}

function datesAgree(a:string,b:string) {
  if (!a || !b) return false;
  return Math.abs(Date.parse(a.slice(0,10))-Date.parse(b.slice(0,10)))<=86400000;
}

function editionDate(album:Release,other:Edition,entries:Listing[]) {
  if (!album.date || !other.date || datesAgree(album.date,other.date)) return true;
  return other.provider==='yandex' && entries.length>=5 &&
    Math.abs(Date.parse(album.date.slice(0,10))-Date.parse(other.date.slice(0,10)))<=7*86400000 &&
    entries.every(({credit},i)=>Math.abs((credit.durationMs ?? 0)-(other.tracks[i]?.durationMs ?? 0))<=350);
}

export function sameEdition(artist:string, album:Release, entries:Listing[], other:Edition) {
  if (!sameRelease(album.title,other.title) || normalize(artist)!==normalize(other.artist) ||
      entries.length!==album.count || other.tracks.length!==entries.length || !entries.length ||
      !editionDate(album,other,entries)) return false;
  const oneFade=other.provider==='yandex' && entries.length>=5 &&
    entries.filter(({credit},i)=>Math.abs((credit.durationMs ?? 0)-(other.tracks[i].durationMs ?? 0))>350).length===1;
  return entries.every(({credit,track},i)=>{
    const row=other.tracks[i];
    const code=track?.isrc || credit.isrc;
    const upc=track?.upc || credit.upc;
    if (code && row.isrc && code!==row.isrc || upc && row.upc && upc!==row.upc) return false;
    if (!credit.durationMs || !row.durationMs || Math.abs(credit.durationMs-row.durationMs)>(oneFade ? 1800 : 1500)) return false;
    const [title,...credits]=identity(credit).split('\n');
    const [name,...by]=identity(row).split('\n');
    if (name!==title && !maskedTitle(title,name)) return false;
    return credits.join('\n')===by.join('\n') || (by.length===1 && credits[0]===by[0] &&
      (other.provider==='deezer' || (other.provider==='ytmusic' && entries.length>=3) || !!code && code===row.isrc));
  });
}

function songKey(key:string) {
  const [title,lead]=key.split('\n',2);
  return [title.replace(/\s*[(\[]prod(?:uced)?\.?\s+(?:by\s+)?[^()[\]]+[)\]]$/iu,''),lead].join('\n');
}

function independentEdition(artist:string,album:Release,entries:Listing[],data:Edition):Edition|undefined {
  const owner=normalize(artist);
  const known=album.yandex?.page===data.page || album.deezer?.page===data.page || album.card?.page===data.page;
  const performers=normalize(data.artist);
  if ((!known && !sameRelease(album.title,data.title)) || (performers!==owner && !performers.split(/,\s+|\s+&\s+/).includes(owner))) return;
  const dated=datesAgree(album.date,data.date);
  if (!known && album.date && data.date && !dated && !editionDate(album,data,entries)) return;
  const size=Math.max(album.count,data.tracks.length);
  if (size>200 || entries.length>album.count || musicService(data.page)!==data.provider ||
      data.tracks.some(item=>musicService(item.url)!==data.provider || catalogPage(item.url)!==item.url ||
        data.provider==='yandex' && !item.url.startsWith(`${data.page}/track/`))) return;
  const keys=entries.map(({credit})=>identity(credit));
  const bySong=new Map<string,number[]>();
  keys.forEach((key,i)=>{
    const song=songKey(key);
    const indices=bySong.get(song) ?? [];
    indices.push(i);
    bySong.set(song,indices);
  });
  const used=new Set<number>();
  const repeated=new Set<number>();
  const creditIds=data.tracks.map(item=>{
    const duration=item.durationMs;
    if (!duration) return;
    const key=identity(item);
    const candidates=bySong.get(songKey(key))?.filter(i=>{
      const {credit,track}=entries[i];
      if (!credit.durationMs || Math.abs(credit.durationMs-duration)>1500) return false;
      const code=credit.isrc || track?.isrc, upc=credit.upc || track?.upc;
      return (!code || !item.isrc || code===item.isrc) && (!upc || !item.upc || upc===item.upc);
    });
    if (candidates?.length!==1) return;
    const i=candidates[0];
    if (used.has(i)) repeated.add(i);
    used.add(i);
    return keys[i]===key ? i : undefined;
  });
  const matching=used.size-repeated.size;
  const incomplete=entries.length<album.count && data.tracks.length===album.count && dated;
  const enough=incomplete ? matching*3>=entries.length*2 : size<3 ? matching===size : matching*3>=size*2;
  if (!known && !enough) return;
  return {...data,creditIds:creditIds.map(i=>i!==undefined && !repeated.has(i) ? entries[i].credit.id : undefined)};
}

export async function albumReferences(data:MusicPage,page:string,signal:AbortSignal) {
  const {artist,tracks,provider,title}=data;
  if (signal.aborted || !artist || !data.collection || (provider!=='yandex' && provider!=='ytmusic') || tracks.length<3 ||
      (data.total && data.total!==tracks.length) ||
      !tracks.every(row=>row.albumTitle && sameRelease(row.albumTitle,title))) return tracks;
  const owner=exactArtist(artist,await findArtists(artist));
  if (!owner?.id || signal.aborted) return tracks;
  const catalog=await artistDiscography(owner.id);
  if (signal.aborted) return tracks;
  const edition={provider,artist,tracks,title,page,date:data.date ?? ''};
  const albums=catalog.releases.filter(item=>!item.guest && sameEdition(artist,item,item.tracks.map(credit=>({credit})),edition));
  if (albums.length!==1) return tracks;
  return tracks.map((row,i)=>({...row,artist:albums[0].tracks[i].artist,durationMs:albums[0].tracks[i].durationMs}));
}

function alias(artist:string,title:string,other:Edition) {
  if (sameRelease(title,other.title)) return true;
  const words=normalize(title).split(/[^\p{L}\p{N}]+/u).filter(Boolean);
  if (words.length<3 || words.length>8) return false;
  const short=words.map(w=>w[0]).join('');
  const slug=(s:string)=>normalize(s).replace(/[^a-z0-9]+/g,'-').replace(/^-|-$/g,'');
  const id=other.page.split('/').at(-1)!;
  return [short,`${normalize(artist)} ${short}`].includes(normalize(other.title)) &&
    slug(id)===slug(`${artist} ${title}`);
}

export function archiveOrder(artist:string,album:Release,other:Edition):CloudTrack[]|undefined {
  const name=normalize(artist);
  if (other.provider!=='archive' || !datesAgree(album.date,other.date) || name!==normalize(other.artist) ||
      album.guest || album.count<3 || album.count!==album.tracks.length || album.count!==other.tracks.length ||
      !alias(artist,releaseName(album),other)) return;
  const suffixes=new Map<string,number>();
  for (const file of other.tracks) {
    if (!marked(file) || archiveItem(file)!==other.page || catalogPage(file.url)!==file.url || !file.durationMs ||
        normalize(file.artist)!==name || (file.albumTitle && !sameRelease(file.albumTitle,other.title))) return;
    const suffix=normalize(file.title).split(' - ').at(-1)!;
    if (file.fromFilename && /^[\p{L}\d_]{3,30}$/u.test(suffix) && !/remix|live|edit|version|mix|slowed|sped|demo|clean|cover|instrumental|acoustic|reverb|remaster|radio/i.test(suffix)) {
      suffixes.set(suffix,(suffixes.get(suffix) ?? 0)+1);
    }
  }
  const matched:CloudTrack[]=[];
  const used=new Set<string>();
  for (const credit of album.tracks) {
    if (!credit.durationMs || normalize(mainArtist({...credit,url:''}))!==name) return;
    const title=identity(credit).split('\n')[0];
    const options=other.tracks.filter(file=>{
      if (Math.abs(file.durationMs!-credit.durationMs!)>350) return false;
      let text=normalize(file.title);
      if (text===title) return true;
      if (!file.fromFilename) return false;
      const n=String(credit.number).padStart(2,'0');
      const suffix=text.split(' - ').at(-1)!;
      if (text.endsWith(` - ${suffix}`) && (suffix===name || (suffixes.get(suffix) ?? 0)>album.count/2)) text=text.slice(0,-suffix.length-3);
      text=text.replace(new RegExp(`^${n}[. -]+`),'');
      if (text.startsWith(`${name} - `)) text=text.slice(name.length+3);
      if (text===title) return true;
      if (text.replace(` ${n} `,' ')===title && title.length>=20) return true;
      return title.length>=15 && title.length===text.length+1 &&
        [...title.matchAll(/(?<=[#@!_*])[@#!_*](?=[#@!_*])/g)].some(m=>title.slice(0,m.index)+title.slice(m.index+1)===text);
    });
    if (options.length!==1 || used.has(options[0].url)) return;
    used.add(options[0].url);
    matched.push(options[0]);
  }
  return matched;
}

export function editionRows(source:Service, rows:Listing[], copies:Copies, data?:Edition):Listing[] {
  if (source==='all') return rows;
  if (source==='apple' && !data) return rows.map(row=>({...row,display:row.credit}));
  if (source==='soundcloud') return rows.filter(row=>row.track && !row.track.catalog);
  if (source==='apple' || source==='deezer' || source==='audiomack' || source==='yandex' || source==='ytmusic') {
    if (!data || data.provider!==source) return [];
    if (source==='yandex' || data.creditIds) {
      const ids=data.creditIds;
      const byId=ids && new Map(rows.map(row=>[row.credit.id,row]));
      return data.tracks.map((item,i)=>{
        const row=ids ? byId?.get(ids[i] ?? '') : rows[i];
        const [disc,number]=item.albumPosition ?? (ids ? [1,i+1] : [row?.credit.disc ?? 1,row?.credit.number ?? i+1]);
        const display:Credit={id:row?.credit.id ?? `${source}:${i}:${item.url}`,disc,number,page:item.url,
          title:item.title,artist:item.artist,durationMs:item.durationMs,isrc:item.isrc,upc:item.upc};
        return row ? {...row,display} : {credit:{...display,editionOnly:true},display,release:rows[0]?.release};
      });
    }
    return rows.map((row,i)=>{
      const item=data.tracks[i];
      const artist=(source==='deezer' || source==='ytmusic') && identity(row.credit).split('\n').length>2 ? row.credit.artist : item.artist;
      return {...row,display:{...row.credit,page:item.url,title:item.title,artist,durationMs:item.durationMs}};
    });
  }
  const result:Listing[]=[];
  for (const row of rows) {
    const file=row.track?.catalog?.provider===source ? row.track :
      copies.get(row.credit.id)?.find(item=>item.catalog?.provider===source);
    if (!file) continue;
    const display={...row.credit,title:file.fromFilename ? row.credit.title : file.title,
      artist:file.fromFilename ? row.credit.artist : file.artist,durationMs:file.durationMs};
    let track=row.track;
    if (native(file)) {
      if (!track) track=file;
      else if (!track.catalog && file.catalog?.downloadable) track={...track,editionFile:file,copies:[file]};
    }
    result.push({...row,display,track});
  }
  return result;
}

export function addCopy(copies:Copies,credit:Credit,copy:CloudTrack,track?:CloudTrack) {
  const items=copies.get(credit.id) ?? [];
  if (items.some(row=>row.url===copy.url)) return;
  const next=[...items,copy].sort((a,b)=>Number(marked(a))-Number(marked(b)));
  copies.set(credit.id,next);
  if (track && !track.catalog) remembered.set(track.url,next);
}

export async function loadEdition(source:Source,artist:string,album:Release,entries:Listing[],signal:AbortSignal,refresh=false):Promise<Edition|undefined> {
  if (signal.aborted || album.guest || source==='archive' && (!entries.length || entries.length!==album.count)) return;
  const upcs=new Set(entries.map(row=>row.track?.upc ?? row.credit.upc).filter(Boolean));
  const upc=upcs.size===1 ? [...upcs][0] : undefined;
  const data=await edition(source,artist,album,source==='deezer' ? upc : undefined,refresh);
  if (signal.aborted) return;
  if (source!=='archive') {
    if (sameEdition(artist,album,entries,data)) return data;
    return independentEdition(artist,album,entries,data);
  }
  const ordered=archiveOrder(artist,album,data);
  return ordered ? {...data,tracks:ordered} : undefined;
}

export function corroborated(entries:Listing[],am?:Edition,dz?:Edition) {
  return entries.length>0 && entries.every(({track},i)=>{
    const codes=[track?.isrc,am?.creditIds ? undefined : am?.tracks[i]?.isrc,dz?.creditIds ? undefined : dz?.tracks[i]?.isrc].filter(Boolean);
    return codes.length>=2 && new Set(codes).size===1;
  });
}

export async function checkedArchive(artist:string,album:Release,rows:Listing[],signal:AbortSignal,
    known:Partial<Record<Source,Edition>>={}, refresh=false) {
  if (album.count<3 || signal.aborted) return;
  const archive=await loadEdition('archive',artist,album,rows,signal,refresh);
  if (!archive || signal.aborted) return;
  let {audiomack,deezer}=known;
  if (!corroborated(rows,audiomack,deezer)) {
    const lookup=(s:Source)=>loadEdition(s,artist,album,rows,signal).catch(()=>undefined);
    if (!deezer) deezer=await lookup('deezer');
    if (!audiomack && !corroborated(rows,audiomack,deezer)) audiomack=await lookup('audiomack');
  }
  if (!signal.aborted && corroborated(rows,audiomack,deezer)) return archive;
}

export async function matchEditions(artist:string,album:Release,entries:Listing[],signal:AbortSignal,update:(data:{copies:Copies})=>void,archiveOnly=false) {
  if (signal.aborted || !entries.length || album.guest || entries.length!==album.count) return;
  const copies:Copies=new Map();
  const normal=findAlternatives(artist,releaseName(album),album.tracks,signal,(credit,track)=>{
    addCopy(copies,credit,track,entries.find(row=>row.credit.id===credit.id)?.track);
  },'copies',archiveOnly ? ['archive'] : undefined);
  const archive=await checkedArchive(artist,album,entries,signal).catch(()=>undefined);
  await normal;
  if (signal.aborted) return;
  archive?.tracks.forEach((file,i)=>addCopy(copies,entries[i].credit,file,entries[i].track));
  update({copies});
}

export async function albumCopies(track:CloudTrack,signal:AbortSignal,archiveOnly=false) {
  const known=knownCopies(track);
  if (known.length || !track.albumTitle || !track.durationMs || signal.aborted) return known;
  const artist=exactArtist(track.artist,await findArtists(track.artist));
  if (!artist?.id || signal.aborted) return [];
  const data=await artistDiscography(artist.id);
  const albums=data.releases.filter(a=>!a.guest && sameRelease(a.title,track.albumTitle!) && a.count===a.tracks.length);
  if (albums.length!==1 || signal.aborted) return [];
  const album=albums[0];
  const hits=album.tracks.filter(c=>identity(c)===identity({artist:track.credits || track.artist,title:track.title}) && c.durationMs && Math.abs(c.durationMs-track.durationMs!)<=1500);
  if (hits.length!==1) return [];
  let found:CloudTrack[]=[];
  await matchEditions(track.artist,album,album.tracks.map(credit=>({credit,track:credit===hits[0]?track:undefined})),signal,
    data=>{found=data.copies.get(hits[0].id) ?? [];},archiveOnly);
  return found;
}
