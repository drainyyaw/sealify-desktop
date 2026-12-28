import { invoke } from '@tauri-apps/api/core';
import { nextSearchId, sourceOf } from './Catalog.ts';
import { fileOrigin, type FileInfo } from './FileMetadata.ts';
import { searchText } from './SearchText.ts';
import { soundCloudDetails } from './TrackInfo.ts';
import type { CloudTrack } from './SoundCloud';

export type Reference=Pick<CloudTrack,'url'|'title'|'artist'|'albumTitle'|'isrc'|'artwork'> & {durationMs:number};
export type CachedLinks={modified:number;bytes:number;checked:number;disabled:boolean;tracks:Reference[];artistOnly?:boolean;cover?:string};
export type FileMatch={tracks:CloudTrack[];profile?:CloudTrack;cover?:string};
const sources=['apple','deezer','ytmusic','yandex','soundcloud'] as const;
const stripPromo=(s:string)=>s.replace(/\s*[[(](?:official (?:music )?(?:video|audio)|lyrics? video|official visualizer)[\])]\s*$/iu,'').trim();
const key=(s:string)=>searchText(stripPromo(s));
const albumKey=(s:string)=>searchText(s.replace(/\s+[-–—]\s+(?:EP|Single)$/i,''));
const baseTitle=(s:string)=>stripPromo(s).replace(/\s*\((?:instrumental|karaoke|(?:\d{4} )?remaster(?:ed)?|инструментал|караоке)\)$/iu,'').trim();
const safe=(s:string)=>s.length<=140 && /\p{L}/u.test(s) && !/[\\/:@<>\x00-\x1f]|www\.|\.(?:mp3|wav|ogg|flac|m4a|aac)\b|\b[a-f\d]{48,}\b/iu.test(s);
const code=(s?:string|null)=>s?.replace(/-/g,'').toUpperCase();

export function matchRequest(file:FileInfo,ms?:number){
  if(!file.tagged || !ms || !Number.isSafeInteger(ms) || ms<10000 || ms>86400000 || !safe(file.title))return;
  const artist=file.channelOnly || file.inferred && !file.confirmed ? undefined : file.artist;
  const by=artist || file.soundtrack;
  if(!by || !safe(by) || /^(?:unknown(?: artist)?|various artists|неизвестный исполнитель)$/iu.test(by))return;
  const title=stripPromo(file.title);
  const query=`${by} ${baseTitle(title)}`;
  if(!safe(title) || !baseTitle(title) || `${by} ${title}`.length>200)return;
  return {artist,title,query,ms,album:file.album,work:file.soundtrack,isrc:code(file.tags.isrc)};
}
export type MatchRequest=NonNullable<ReturnType<typeof matchRequest>>;

function reference(row:Reference):CloudTrack|undefined {
  const origin=fileOrigin(row?.url);
  if(!origin || origin.url!==row.url || !sources.some(s=>s===origin.provider) ||
    !Number.isSafeInteger(row.durationMs) || row.durationMs<=0 || row.durationMs>86400000 ||
    typeof row.artist!=='string' || !safe(row.artist) || typeof row.title!=='string' || !safe(row.title))return;
  const artwork=typeof row.artwork==='string' && /^https:\/\/(?:is[1-5]-ssl\.mzstatic\.com\/image\/thumb\/|cdn-images\.dzcdn\.net\/images\/cover\/|avatars\.yandex\.net\/get-music-content\/|i1\.sndcdn\.com\/artworks-|i\.ytimg\.com\/vi\/)[^?#\\\s]+$/i.test(row.artwork) ? row.artwork : undefined;
  return {url:row.url,title:row.title,artist:row.artist,durationMs:row.durationMs,artwork,
    albumTitle:typeof row.albumTitle==='string' && row.albumTitle.length<=300 && !/[\x00-\x1f]/.test(row.albumTitle)?row.albumTitle:undefined,
    isrc:typeof row.isrc==='string' && /^[a-z\d-]{12,16}$/i.test(row.isrc)?row.isrc:undefined,
    catalog:origin.provider==='soundcloud'?undefined:{provider:origin.provider,downloadable:false}};
}

export function compactReference(t:CloudTrack):Reference {
  return {url:t.url,title:t.title,artist:t.artist,durationMs:t.durationMs!,albumTitle:t.albumTitle,isrc:t.isrc,artwork:t.artwork};
}

function releaseScore(req:MatchRequest,t:CloudTrack){
  if(!t.albumTitle)return 0;
  const album=albumKey(t.albumTitle);
  if(req.album && album===albumKey(req.album))return 3;
  if(req.work){
    const name=searchText(req.work.split(/\b(?:OST|soundtrack)\b/i)[0]);
    if(name.length>=4 && ` ${album} `.includes(` ${name} `))return 2;
  }
  return 0;
}

export function chooseMatches(req:MatchRequest,rows:Reference[]):FileMatch {
  const options: {t:CloudTrack;priority:number;recording:boolean}[]=[];
  const seen=new Set<string>();
  for(const row of rows){
    const t=reference(row);
    if(!t || seen.has(t.url))continue;
    seen.add(t.url);
    const service=sourceOf(t);
    const sameArtist=req.artist && searchText(req.artist)===searchText(t.artist);
    if(req.artist && !sameArtist)continue;
    const release=releaseScore(req,t);
    const sameCode=!!(req.isrc && t.isrc && req.isrc===code(t.isrc));
    if(req.isrc && t.isrc && !sameCode)continue;
    if(!sameArtist && (!sameCode && !release || service==='ytmusic' || service==='soundcloud'))continue;
    const exact=key(t.title)===key(req.title);
    const delta=Math.abs(t.durationMs!-req.ms);
    const recording=exact && delta<=1500;
    if(!recording){
      if(!sameArtist || service==='soundcloud' || !req.artist || key(baseTitle(t.title))!==key(baseTitle(req.title)))continue;
      if(delta>Math.max(15000,req.ms*.05))continue;
    }
    const priority=(sameCode?100:0)+release*10;
    options.push({t,priority,recording});
  }
  const ordered=options.sort((a,b)=>b.priority-a.priority);
  const exact=ordered.filter(item=>item.recording);
  if(!req.artist){
    const names=new Set(exact.map(item=>searchText(item.t.artist)));
    if(names.size!==1 || !exact.some(item=>item.priority>=100) && new Set(exact.map(item=>sourceOf(item.t))).size<2)return {tracks:[]};
  }
  const tracks:CloudTrack[]=[];
  for(const provider of sources){
    const matches=exact.filter(item=>sourceOf(item.t)===provider);
    const first=matches[0];
    if(!first || matches[1]?.priority===first.priority)continue;
    if(req.album && !req.work && first.t.albumTitle && !releaseScore(req,first.t) && first.priority<100)continue;
    tracks.push(first.t);
  }
  if(!req.artist && tracks.length<2 && !tracks.some(t=>req.isrc && req.isrc===code(t.isrc)))return {tracks:[]};
  const quality=(t:CloudTrack)=>releaseScore(req,t)*10+(t.artwork?3:0)+(sourceOf(t)==='apple'?2:sourceOf(t)==='deezer'?1:0);
  tracks.sort((a,b)=>quality(b)-quality(a));
  const profile=tracks.find(t=>sourceOf(t)==='soundcloud') ?? tracks[0] ?? ordered.find(x=>sourceOf(x.t)!=='soundcloud')?.t;
  return {tracks,profile};
}

export function restoredMatch(req:MatchRequest,cache:CachedLinks):FileMatch {
  const result=chooseMatches(req,cache.tracks);
  if(cache.artistOnly)return {profile:result.profile,tracks:[]};
  if(result.tracks.length && cache.tracks[0]?.url===result.tracks[0].url && cache.cover?.startsWith('data:image/webp;base64,'))result.cover=cache.cover;
  return result;
}

export async function lookupMatches(req:MatchRequest,signal:AbortSignal,update:(match:FileMatch)=>void){
  const rows:Reference[]=[];
  let answered=0;
  async function search(source:typeof sources[number]){
    signal.throwIfAborted();
    if(source==='soundcloud'){
      if(!req.artist)return;
      const info=await soundCloudDetails({kind:'search',artist:req.artist,title:req.title,durationMs:req.ms});
      if(info?.durationMs && fileOrigin(info.url)?.provider==='soundcloud')rows.push(compactReference(info));
    }else{
      const requestId=nextSearchId();
      const cancel=()=>void invoke('cancel_catalog',{requestId}).catch(()=>{});
      signal.addEventListener('abort',cancel,{once:true});
      try{
        const query=source==='ytmusic' && req.artist?`${req.artist} ${req.title}`:req.query;
        const found=await invoke<CloudTrack[]>('catalog_search',{source,query,requestId});
        if(!Array.isArray(found))return;
        for(const row of found.slice(0,30)){
          if(row?.catalog?.provider===source && row.durationMs && fileOrigin(row.url)?.provider===source)rows.push(compactReference(row));
        }
      }finally{signal.removeEventListener('abort',cancel);}
    }
    signal.throwIfAborted();
    answered++;
    if(req.artist)update(chooseMatches(req,rows));
  }
  await Promise.allSettled([search('apple'),search('deezer')]);
  signal.throwIfAborted();
  await Promise.allSettled([search('ytmusic'),search('soundcloud')]);
  signal.throwIfAborted();
  if(!chooseMatches(req,rows).tracks.length || /[а-яё]/iu.test(req.query))await search('yandex').catch(()=>{});
  signal.throwIfAborted();
  if(!answered)throw new Error('Каталоги не ответили');
  return chooseMatches(req,rows);
}
