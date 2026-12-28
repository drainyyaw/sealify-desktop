import { invoke } from '@tauri-apps/api/core';
import { directProviders, identity, mainArtist, matchRecording, native, normalize, playableSource, uniqueTracks } from './Catalog.ts';
import { MemoryCache } from './MemoryCache.ts';
import type { CloudTrack } from './SoundCloud';
import { artistDiscography, artistFeed, exactArtist, findArtists, releaseName, type Credit, type Feed } from './Artists.ts';
import { artistSounds } from './ArtistSounds.ts';
import { searchTracks } from './SoundCloud.ts';
import { checkSongs } from './SongDiscovery.ts';

type Wanted = Pick<Credit,'title'|'artist'|'durationMs'|'isrc'|'upc'>;
const pages = new MemoryCache<CloudTrack[]>(64,150_000);
const verified = new MemoryCache<boolean>(160,150_000);
const pendingPages = new Map<string,Promise<CloudTrack[]>>();
const probes = new Map<string,Promise<boolean>>();
type Direct=(typeof directProviders)[number];

export function recordingKey(track:CloudTrack) {
  return identity({title:track.title,artist:track.credits || track.artist});
}

export function sameRelease(left:string, right:string) {
  const title = (s:string) => normalize(s).replace(/ - (?:ep|single)$/,'');
  return title(left)===title(right);
}

export function maskedTitle(left:string,right:string) {
  if (!left.includes('*') || left.length!==right.length || left.replaceAll('*','').length<10) return false;
  if (left.replace(/(?<=[a-z])\*{1,4}(?=[a-z])/g,'').includes('*')) return false;
  for (let i=0;i<left.length;i++) {
    if (left[i]==='*' ? !/[a-z]/.test(right[i]) : left[i]!==right[i]) return false;
  }
  return true;
}

export function releaseMatch(wanted:Wanted, album:string, candidates:CloudTrack[]) {
  return matchingCredit(wanted,album,candidates.filter(playableSource));
}

export function matchingCredit(wanted:Wanted, album:string, candidates:CloudTrack[]) {
  const key=identity(wanted);
  const [title,...artists]=key.split('\n');
  const exact:CloudTrack[]=[];
  const close:CloudTrack[]=[];
  const loose:CloudTrack[]=[];
  for (const candidate of candidates) {
    if (candidate.fromLikes) continue;
    if (wanted.isrc && candidate.isrc && wanted.isrc!==candidate.isrc) continue;
    if (wanted.upc && candidate.upc && wanted.upc!==candidate.upc) continue;
    if (album && candidate.albumTitle && !sameRelease(candidate.albumTitle,album)) continue;
    const diff=wanted.durationMs && candidate.durationMs ? Math.abs(candidate.durationMs-wanted.durationMs) : undefined;
    if (wanted.durationMs && diff===undefined) continue;
    const other=recordingKey(candidate);
    if (key===other) {
      if (diff!==undefined && diff<=1500) exact.push(candidate);
      else if (diff===undefined || diff<=4000) loose.push(candidate);
      continue;
    }
    if (diff===undefined || diff>1500) continue;
    const [name,...credits]=other.split('\n');
    if (wanted.isrc && candidate.isrc===wanted.isrc && name===title && artists[0]===credits[0] &&
        (artists.length===1 || credits.length===1)) {exact.push(candidate);continue;}
    if (!album || !candidate.albumTitle || diff>120 || credits.join('\n')!==artists.join('\n')) continue;
    if (maskedTitle(title,name)) close.push(candidate);
  }
  const pick=(rows:CloudTrack[])=>rows.length===1 ? rows[0] : undefined;
  const codes=wanted.isrc ? exact.filter(t=>t.isrc===wanted.isrc) : [];
  return pick(codes) ?? pick(exact) ?? pick(close) ?? pick(loose);
}

export async function findAlternatives(artist:string, album:string, wanted:Credit[], signal:AbortSignal,
  accept:(credit:Credit, track:CloudTrack)=>void, mode:'auto'|'track'|'album'|'preload'|'download'|'copies'='auto',
  sources:readonly Direct[]=directProviders, refresh=false) {
  if (signal.aborted || !wanted.length) return;
  const copies=mode==='preload' || mode==='download' || mode==='copies';
  const reuse=!refresh && (mode==='auto' || mode==='preload' || mode==='copies');
  const remaining = new Map(wanted.map(credit=>[credit.id,credit]));
  const check = (url:string) => {
    const known=reuse ? verified.get(url) : undefined;
    if (known!==undefined) return Promise.resolve(known);
    const pending=probes.get(url);
    if (pending) return pending;
    const job=invoke<boolean>('verify_recording',{url}).then(ok=>{
      if (ok===true) verified.set(url,true);
      return ok===true;
    }).catch(()=>false).finally(()=>probes.delete(url));
    probes.set(url,job);
    return job;
  };
  const query=(mode==='track' || mode==='download') && wanted.length===1 ? wanted[0].title : album;
  const requests=sources.map(async source=>{
    if (copies && !['archive','hearthis','ccmixter'].includes(source)) return;
    const term=source==='archive' ? album || query : query;
    const key=JSON.stringify([source,artist,term]);
    const cached=reuse ? pages.get(key) : undefined;
    let job=pendingPages.get(key);
    if (!cached && !job) {
      job=invoke<CloudTrack[]>('release_candidates',{artist,album:term,source}).finally(()=>pendingPages.delete(key));
      pendingPages.set(key,job);
    }
    const rows=cached ?? await job;
    if (signal.aborted || !Array.isArray(rows)) return;
    if (!cached) pages.set(key,rows);
    const candidates=rows.filter(row=>row.catalog?.provider===source && native(row) && (!copies || row.catalog.downloadable));
    const entries=remaining.entries();
    const worker=async()=>{
      for (const [id,credit] of entries) {
        if (signal.aborted) return;
        const track=releaseMatch(credit,album,candidates);
        if (!track || !await check(track.url) || signal.aborted || (mode!=='copies' && !remaining.delete(id))) continue;
        accept(credit,track);
      }
    };
    await Promise.all(mode==='copies' ? [worker(),worker()] : [worker()]);
  });
  await Promise.allSettled(requests);
}

export function findCopy(track:CloudTrack, signal:AbortSignal, manual=false, archiveOnly=false):Promise<CloudTrack|undefined> {
  if (track.catalog || (!track.widgetId && track.access!=='rss') || !track.durationMs || (!manual && !track.albumTitle) || signal.aborted) {
    return Promise.resolve(undefined);
  }
  const credit={id:track.url,artist:track.credits || track.artist,title:track.title,durationMs:track.durationMs,isrc:track.isrc,upc:track.upc,disc:1,number:1};
  return new Promise(resolve=>{
    void findAlternatives(track.artist,track.albumTitle ?? '',[credit],signal,(_,copy)=>resolve(copy),
      manual ? 'download' : 'preload',archiveOnly ? ['archive'] : undefined).then(()=>resolve(undefined),()=>resolve(undefined));
  });
}

export async function completeReference(row:CloudTrack, signal:AbortSignal) {
  if (row.durationMs || row.fromLikes || signal.aborted || !row.title || !row.artist) return row;
  const name=mainArtist(row);
  const artist=exactArtist(name,await findArtists(name));
  if (!artist?.id || signal.aborted) return row;
  const disc=await artistDiscography(artist.id);
  const key=identity(row);
  const matches=disc.releases.filter(release=>!row.albumTitle || sameRelease(row.albumTitle,releaseName(release))).flatMap(release=>release.tracks.filter(credit=>identity(credit)===key)
    .map(credit=>({...row,albumTitle:releaseName(release),durationMs:credit.durationMs})));
  return matches.length===1 ? matches[0] : row;
}

export async function findSongUpload(wanted:Wanted,album:string,signal:AbortSignal,refresh=false) {
  if (signal.aborted || !wanted.durationMs) return;
  const term=`${wanted.artist} ${wanted.title}`;
  const hits=await searchTracks(term,signal).catch(()=>[]);
  if (signal.aborted || !hits.length) return;
  const title=identity(wanted).split('\n')[0];
  const matching=hits.filter(hit=>identity({title:hit.title,artist:''}).split('\n')[0]===title).slice(0,4);
  const handles=[...new Set(matching.map(hit=>hit.handle))].slice(0,2);
  const feeds=await Promise.all(handles.map(handle=>artistFeed({name:handle,handle},refresh).catch(()=>undefined)));
  if (signal.aborted) return;
  const rows=feeds.flatMap(feed=>feed?.tracks ?? []);
  const rss=releaseMatch(wanted,album,rows);
  if (rss) return rss;
  const verified:CloudTrack[]=[];
  await checkSongs(matching,signal,new Set(),tracks=>verified.push(...tracks),refresh);
  if (!signal.aborted) return releaseMatch(wanted,album,verified);
}

export function withAlbum(track:CloudTrack, reference:CloudTrack) {
  if (!reference.albumTitle || track.albumTitle) return track;
  return {...track,albumTitle:reference.albumTitle.replace(/ - (?:EP|Single)$/i,'')};
}

export async function resolveReferences(rows:CloudTrack[], local:CloudTrack[], feeds:Feed[], signal:AbortSignal, link:boolean,
    matchedRow?:(reference:CloudTrack,track:CloudTrack)=>void, refresh=false) {
  if (signal.aborted || !rows.length) return [];
  const pool=uniqueTracks([...local,...feeds.flatMap(feed=>feed.tracks)]);
  const found=rows.map(row=>matchRecording(row,pool));
  const matched=()=>uniqueTracks(found.flatMap((track,i)=>{
    if (!track) return [];
    const result=withAlbum(track,rows[i]);
    matchedRow?.(rows[i],result);
    return [result];
  }));
  if (found.every(Boolean)) return matched();
  if (link && rows.length===1) rows=[await completeReference(rows[0],signal).catch(()=>rows[0])];
  if (signal.aborted) return [];
  const artist=mainArtist(rows[0]);
  const accounts=feeds.filter(feed=>normalize(feed.name)===normalize(artist));
  if (accounts.length===1 && rows.some((row,i)=>!found[i] && row.durationMs)) {
    const sounds=await artistSounds(accounts[0],signal,refresh).catch(()=>[]);
    if (signal.aborted) return [];
    rows.forEach((row,i)=>{found[i] ??= releaseMatch(row,row.albumTitle ?? '',sounds);});
  }
  const album=rows[0].albumTitle ?? '';
  if (link && ((album && rows.every(row=>row.albumTitle===album)) || rows.length===1)) {
    const missing=rows.flatMap((row,i)=>found[i] || !row.durationMs ? [] : [{...row,id:String(i),number:i+1,disc:1}]);
    if (missing.length && rows.length===1) {
      const track=await new Promise<CloudTrack|undefined>(resolve=>{
        void findAlternatives(artist,album,missing,signal,(_,track)=>resolve(track),'track').then(()=>resolve(undefined),()=>resolve(undefined));
      });
      if (track) found[0]=track;
    } else if (missing.length) {
      await findAlternatives(artist,album,missing,signal,(credit,track)=>{found[Number(credit.id)]=track;},'auto');
    }
  }
  return signal.aborted ? [] : matched();
}
