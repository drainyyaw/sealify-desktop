import { invoke } from '@tauri-apps/api/core';
import { catalogPage, musicPage, musicService, normalize } from './Catalog.ts';
import { MemoryCache } from './MemoryCache.ts';
import { searchText, songSearch } from './SearchText.ts';
import type { ArtistChoice } from './AlbumSearch';
import type { Listing } from './Artists';
import type { CloudTrack } from './SoundCloud';

export type Sample=Pick<CloudTrack,'title'|'durationMs'|'artwork'|'albumTitle'|'isrc'|'upc'> & {id?:string;artist?:string;url?:string;page?:string};
export type Candidate=ArtistChoice & {songs:Sample[]};
export type Directory='apple'|'yandex';
export type Candidates=Partial<Record<Directory,Candidate[]>>;
const directories=['apple','yandex'] as const;
const samples=new MemoryCache<Sample[]>(72,300_000);

function songKey(name:string,title:string) {
  let text=normalize(title);
  const prefix=text.match(/^(.+?)\s+[-–—:]\s+/u);
  if (prefix && searchText(prefix[1])===searchText(name)) text=text.slice(prefix[0].length);
  text=text.replace(/\s+(?:[([]\s*)?(?:prod(?:uced)?\.?|feat\.?|ft\.?)\s+.+$/iu,'');
  return searchText(text).replaceAll(' ','');
}

export function matchArtist(name:string,known:Sample[],choices:Candidate[],origin?:string) {
  const times=new Map<string,number[]>();
  for (const song of known) {
    if (!song.durationMs) continue;
    const key=songKey(name,song.title);
    if (key.length<3) continue;
    const lengths=times.get(key) ?? [];
    lengths.push(song.durationMs);
    times.set(key,lengths);
  }
  const scores=choices.map(choice=>{
    const titles=new Set<string>();
    let direct=false;
    for (const song of choice.songs) {
      if (origin && (song.url===origin || song.page===origin)) direct=true;
      const key=songKey(name,song.title);
      const ms=song.durationMs;
      if (ms && times.get(key)?.some(t=>Math.abs(t-ms)<=1800)) titles.add(key);
    }
    return {choice,direct,score:titles.size};
  }).sort((a,b)=>b.score-a.score);
  const direct=scores.filter(item=>item.direct);
  if (direct.length===1) return direct[0].choice;
  if (scores[0]?.score>=2 && scores[0].score>(scores[1]?.score ?? 0)) return scores[0].choice;
}

export async function artistCandidates(source:Directory,choices:ArtistChoice[],signal:AbortSignal) {
  const key=(id:string)=>`${source}:${id}`;
  const candidates=choices.map(item=>({...item,songs:samples.get(key(item.id)) ?? []}));
  const missing=candidates.slice(0,source==='apple'?6:4).filter(item=>!item.songs.length);
  if (!missing.length || signal.aborted) return candidates;
  if (source==='apple') {
    const result=await invoke<Record<string,Sample[]>>('artist_samples',{ids:missing.map(c=>c.id)}).catch(()=>undefined);
    for (const item of missing) {
      const rows=result?.[item.id];
      if (Array.isArray(rows)) item.songs=rows;
    }
  } else {
    const jobs=missing.values();
    const worker=async()=>{
      for (const item of jobs) {
        if (signal.aborted) break;
        const data=await musicPage(`https://music.yandex.ru/artist/${item.id}`).catch(()=>undefined);
        if (data?.provider==='yandex' && Array.isArray(data.tracks)) item.songs=data.tracks;
      }
    };
    await Promise.all([worker(),worker()]);
  }
  for (const item of missing) if (item.songs.length) samples.set(key(item.id),item.songs);
  return candidates;
}

export async function loadOtherSongs(choices:Candidates,signal:AbortSignal,publish:(source:Directory,rows:Candidate[])=>void) {
  for (const source of directories) {
    const missing=choices[source]?.filter(c=>!c.songs.length) ?? [];
    const size=source==='apple'?6:4;
    for (let offset=0;offset<missing.length && !signal.aborted;offset+=size) {
      const batch=missing.slice(offset,offset+size);
      const rows=await artistCandidates(source,batch,signal);
      if (signal.aborted) return;
      publish(source,rows);
      if (source==='apple' && batch.length>1) {
        for (const row of rows) {
          if (signal.aborted) return;
          if (row.songs.length) continue;
          const single=await artistCandidates(source,[row],signal);
          if (!signal.aborted) publish(source,single);
        }
      }
    }
  }
}

function trackKey(source:Directory,url:string) {
  const id=source==='apple'?url.match(/\?i=(\d+)$/)?.[1] ?? url.match(/\/song\/[^/]+\/(\d+)$/)?.[1]:url.match(/\/track\/(\d+)$/)?.[1];
  return id && `${source}:${id}`;
}

export function otherArtistTracks(choices:Candidates,selected:Partial<Record<Directory,string>>,main:Listing[],filter:string) {
  const query=songSearch(filter);
  const seen=new Set<string>();
  for (const {track,credit} of main) {
    for (const url of [track?.url,credit.page,credit.url]) {
      if (!url) continue;
      const source=musicService(url);
      if (source==='apple' || source==='yandex') seen.add(trackKey(source,url) ?? url);
    }
  }
  return directories.flatMap(source=>(choices[source] ?? []).flatMap(candidate=>{
    if (candidate.id===selected[source]) return [];
    const rows:(Listing & {artwork?:string})[]=[];
    for (const song of candidate.songs) {
      const artist=song.artist?.trim() || candidate.name;
      if (!song.title?.trim() || !query.inLibrary({title:song.title,artist},song.albumTitle)) continue;
      const url=catalogPage(song.url || song.page || '');
      const key=url && musicService(url)===source ? trackKey(source,url) : undefined;
      const id=key || `${source}:${song.id || `${candidate.id}:${song.title}:${song.durationMs}`}`;
      if (seen.has(id)) continue;
      seen.add(id);
      const {title,durationMs,artwork,albumTitle,isrc,upc}=song;
      const track:CloudTrack|undefined=key && url ? {title,artist,url,durationMs,artwork,albumTitle,isrc,upc,catalog:{provider:source,downloadable:false}} : undefined;
      rows.push({credit:{title,artist,durationMs,id,disc:1,number:rows.length+1},track,artwork});
    }
    return rows.length ? [{key:`${source}:${candidate.id}`,source,name:candidate.name,genre:candidate.genre,rows,
      tracks:rows.flatMap(row=>row.track ?? [])}] : [];
  }));
}
