import { invoke } from '@tauri-apps/api/core';
import { catalogPage, directProviders, musicServices, native, playableSource, resolvePage, sourceOf } from './Catalog.ts';
import { knownCopies } from './Editions.ts';
import { knownStreams, preferredStream } from './PlaybackSources.ts';
import { matchingCredit } from './ReleaseSources.ts';
import { playerMatch, queuePlayer } from './ServicePlayers.ts';
import { resolveTrack, trackUrl, type CloudTrack } from './SoundCloud.ts';
import { soundCloudDetails, type TrackInfo } from './TrackInfo.ts';
import { lookupArtist } from './UploadCredit.ts';

type SavedSource={track:CloudTrack;rss:boolean};

export function cleanSource(id:string, row:CloudTrack):CloudTrack|undefined {
  if(!row || row.fromLikes || !row.title?.trim() || !row.artist?.trim() || !row.durationMs ||
    !Number.isSafeInteger(row.durationMs) || row.durationMs<1 || row.durationMs>86_400_000 || row.url===id) return;
  const {url,title,artist,durationMs,catalog}=row;
  if(catalog) {
    if(catalogPage(url)!==url || (!native(row) && !queuePlayer(row))) return;
    if(catalog.provider==='vk' && !catalog.playlist) return;
    return {url,title,artist,durationMs,catalog:{provider:catalog.provider,downloadable:false,
      ...(catalog.license && {license:catalog.license}),...(catalog.provider==='vk' && {playlist:catalog.playlist})}};
  }
  try {if(trackUrl(url)!==url) return;} catch {return;}
  if(!playableSource(row)) return;
  if(row.access==='rss') return {url,title,artist,durationMs,access:'rss'};
  if(/^[1-9]\d{0,19}$/.test(row.widgetId??'')) return {url,title,artist,durationMs,access:'widget',widgetId:row.widgetId};
}

export async function loadSources() {
  const saved=await invoke<Record<string,SavedSource>>('audio_sources');
  const entries=new Map<string,CloudTrack>();
  for(const [id,value] of Object.entries(saved??{})) {
    if(!value?.track) continue;
    const row=cleanSource(id,{...value.track,access:value.rss?'rss':'widget'});
    if(row) entries.set(id,row);
  }
  return entries;
}

export async function saveSource(id:string,row?:CloudTrack) {
  const clean=row && cleanSource(id,row);
  if(row && !clean) throw Error('Эта запись недоступна для воспроизведения.');
  const source=clean ? {track:{...clean,access:undefined},rss:clean.access==='rss'} : null;
  await invoke('audio_sources',{id,source});
  return clean;
}

export function sourceReference(item:TrackInfo) {
  if(!item.cloud || item.local!==undefined || item.cloud.fromLikes || item.cloud.url!==item.id) return;
  const artist=lookupArtist(item);
  return {...item.cloud,title:item.title,artist,credits:artist,durationMs:item.durationMs || item.cloud.durationMs};
}

export async function audioChoices(item:TrackInfo,library:CloudTrack[],signal:AbortSignal,offer:(track:CloudTrack)=>void) {
  const wanted=sourceReference(item);
  if(!wanted?.durationMs || signal.aborted) return;
  const pool=[...knownCopies(wanted),...library];
  const seen=new Set([wanted.url]);
  function add(row?:CloudTrack) {
    if(!row || signal.aborted || seen.has(row.url)) return;
    const clean=cleanSource(item.id,row);
    if(clean){seen.add(row.url);offer(clean);}
  }
  const streams=knownStreams(wanted,pool);
  for(const row of streams) add(row);
  for(const source of [...musicServices,'youtube'] as const) {
    const options=pool.filter(t=>sourceOf(t)===source && !!queuePlayer(t));
    add(matchingCredit(wanted,wanted.albumTitle??'',[...new Map(options.map(t=>[t.url,t])).values()]));
  }
  await Promise.allSettled([
    ...musicServices.filter(s=>s!==sourceOf(wanted)).map(s=>playerMatch(wanted,s,signal).then(add)),
    ...(['soundcloud',...directProviders] as const).filter(s=>s!==sourceOf(wanted) && !streams.some(t=>sourceOf(t)===s))
      .map(s=>preferredStream(wanted,s,signal).then(add)),
  ]);
}

export async function sourceFromLink(item:TrackInfo,input:string,signal:AbortSignal) {
  const wanted=sourceReference(item);
  if(!wanted || signal.aborted) return;
  const page=catalogPage(input);
  let row:CloudTrack|undefined;
  if(page) {
    if(page===item.id || page.includes('/playlist') || page.includes('/artist/')) return;
    const rows=await resolvePage(page);
    row=rows?.find(track=>track.url===page);
    if(!row && /^https:\/\/music\.yandex\.ru\/track\/\d+$/.test(page)) {
      const suffix=new URL(page).pathname;
      row=rows?.find(t=>t.catalog?.provider==='yandex' && t.url.endsWith(suffix));
    }
  } else {
    const url=trackUrl(input);
    if(url===item.id) return;
    const [track,info]=await Promise.all([resolveTrack(url,signal),soundCloudDetails({kind:'track',url,id:undefined})]);
    if(info?.url===url) row={...track,durationMs:info.durationMs,access:'widget'};
  }
  return !signal.aborted && row ? cleanSource(item.id,row) : undefined;
}
