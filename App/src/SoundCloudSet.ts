import { invoke } from '@tauri-apps/api/core';
import { setTracks, widgetSounds } from './ArtistSounds.ts';
import { MemoryCache } from './MemoryCache.ts';
import { trackUrl, type CloudTrack } from './SoundCloud.ts';

const limit=2000;
export const likesLimit=10_000;
const recent=new MemoryCache<CloudTrack|null>(limit,180_000);
export type SetIssue={position:number;title?:string;reason:'restricted'|'incomplete'|'network'};
export type SetProgress={received:number;total:number;found:number;individual:boolean};
export type SetIndex={title:string;ids:(number|null)[];total:number;tracks:CloudTrack[];restricted:number[]};
type LikesIndex=Omit<SetIndex,'title'> & {userId:string};
type Sound={id?:number;kind?:string;title?:string;public?:boolean;sharing?:string;state?:string;
  playable?:boolean;streamable?:boolean;policy?:string;embeddable_by?:string;duration?:number;full_duration?:number};

function idOf(value:unknown) {
  const row=value as Sound|null;
  return row?.id && Number.isSafeInteger(row.id) && row.id>0 && (!row.kind || row.kind==='track') ? row.id : undefined;
}

function restricted(row:Sound) {
  return row.public===false || row.playable===false || row.streamable===false ||
    (row.policy!=null && row.policy!=='ALLOW') || (row.sharing!=null && row.sharing!=='public') ||
    (row.state!=null && row.state!=='finished') || (row.embeddable_by!=null && row.embeddable_by!=='all') ||
    (row.duration!=null && row.full_duration!=null && Math.abs(row.full_duration-row.duration)>1500);
}

async function setInfo(url:string,signal:AbortSignal) {
  const params=new URLSearchParams({format:'json',url});
  const response=await fetch(`https://soundcloud.com/oembed?${params}`,{
    credentials:'omit',referrerPolicy:'no-referrer',signal:AbortSignal.any([signal,AbortSignal.timeout(5000)])
  });
  if (!response.ok || !response.headers.get('content-type')?.includes('application/json')) return;
  const data=await response.json();
  if (typeof data?.title!=='string') return;
  const suffix=' by '+data.author_name;
  return data.title.endsWith(suffix) ? data.title.slice(0,-suffix.length) : data.title;
}

export async function soundCloudSet(url:string,signal:AbortSignal,progress:(p:SetProgress)=>void,album?:SetIndex) {
  if (!/^https:\/\/soundcloud\.com\/[\w-]{1,128}\/sets\/[\w-]{1,256}$/.test(url)) throw new Error('Неверная ссылка SoundCloud.');
  return collectSounds(url,signal,progress,album);
}

export async function publicLikes(handle:string,signal:AbortSignal,progress:(p:SetProgress)=>void) {
  signal.throwIfAborted();
  const index=await invoke<LikesIndex>('soundcloud_public_likes',{handle});
  signal.throwIfAborted();
  if (!/^[1-9]\d{0,19}$/.test(index?.userId)) throw new Error('Не удалось определить профиль SoundCloud.');
  return collectSounds(`https://api.soundcloud.com/users/${index.userId}/favorites`,signal,progress,undefined,index);
}

async function collectSounds(url:string,signal:AbortSignal,progress:(p:SetProgress)=>void,album?:SetIndex,likes?:LikesIndex) {
  signal.throwIfAborted();
  const name=likes ? 'Лайки SoundCloud' : album?.title || setInfo(url,signal).catch(()=>undefined);
  const capacity=likes ? likesLimit : limit;
  const tracks=new Map<number,CloudTrack>();
  const denied=new Set<number>();
  const failed=new Set<number>();
  const checked=new Set<number>();
  const labels=new Map<number,string>();
  let order:(number|undefined)[]=[];
  let ids=new Set<number>();
  let total=0;
  let pageTitle='';

  function deny(id:number) {
    denied.add(id);
    tracks.delete(id);
    recent.set(String(id),null);
  }

  function acceptPublic(track:CloudTrack,expected?:number) {
    const id=Number(track.widgetId);
    if (!ids.has(id) || (expected!=null && id!==expected) || denied.has(id) || tracks.has(id) ||
        track.catalog || track.fromLikes || String(id)!==track.widgetId || !track.durationMs) return;
    if (trackUrl(track.url)===track.url) tracks.set(id,{...track,access:'widget'});
  }

  function collect(rows:unknown[],expected?:number) {
    for (const value of rows.slice(0,capacity)) {
      const id=idOf(value);
      if (!id || !ids.has(id) || (expected!=null && id!==expected) || denied.has(id)) continue;
      const row=value as Sound;
      if (row.public===true && row.sharing==='public' && typeof row.title==='string') labels.set(id,row.title.slice(0,500));
      if (restricted(row)) {
        deny(id);
        continue;
      }
      if (tracks.has(id)) continue;
      const [track]=setTracks([value]);
      if (track) tracks.set(id,track);
    }
  }

  function update(individual:boolean) {
    const received=order.filter(id=>!id || denied.has(id) || tracks.has(id) || checked.has(id)).length;
    progress({received,total,found:tracks.size,individual});
  }

  function snapshot(next:(number|undefined)[],count:number) {
    if (likes) {
      for (const id of next) {
        if (ids.size>=capacity) break;
        if (id && !ids.has(id)) {ids.add(id);order.push(id);}
      }
      total=Math.max(total,likes.total,order.length,count);
      return;
    }
    if (album && order.length) return;
    if (!order.length || next.length>=order.length && order.every((id,i)=>!id || next[i]===id)) {
      order=next;
      ids=new Set(order.filter((id):id is number=>id!==undefined));
      total=count;
    }
  }
  const complete=()=> (likes ? order.length>=Math.min(total,capacity) : !!order.length) && !order.includes(undefined) && tracks.size+denied.size===ids.size;
  const initial=likes ?? album;
  if (initial) {
    snapshot(initial.ids.map(id=>id ?? undefined),initial.total);
    for (const id of initial.restricted) if (ids.has(id)) deny(id);
    for (const track of initial.tracks) acceptPublic(track);
    update(false);
  }
  let silent=false;
  let stable=0;
  if (!complete()) try {
    await widgetSounds(url,signal,false,rows=>{
      const before=ids.size+tracks.size+denied.size;
      snapshot(rows.slice(0,capacity).map(idOf),rows.length);
      collect(rows);
      update(false);
      stable=before===ids.size+tracks.size+denied.size ? stable+1 : 0;
      return complete() || (!!likes && stable>=7);
    });
  } catch {
    signal.throwIfAborted();
    silent=true;
  }
  signal.throwIfAborted();
  if (!likes && !complete()) {
    const page=await invoke<SetIndex>('soundcloud_set_index',{url}).catch(error=>{
      if (!order.length) throw error;
    });
    signal.throwIfAborted();
    if (page) {
      pageTitle=page.title;
      snapshot(page.ids.map(id=>id ?? undefined),page.total);
      for (const id of page.restricted) if (ids.has(id)) deny(id);
      for (const track of page.tracks) acceptPublic(track);
      update(false);
    }
  }

  const pending=[...ids].filter(id=>!denied.has(id) && !tracks.has(id));
  const jobs=pending.values();
  let consecutiveErrors=0;
  async function worker() {
    for (const id of jobs) {
      signal.throwIfAborted();
      const cached=recent.get(String(id));
      if (cached) tracks.set(id,cached);
      else if (consecutiveErrors>=6) failed.add(id);
      else {
        if (!silent) {
          try {
            const rows=await widgetSounds(`https://api.soundcloud.com/tracks/${id}`,signal,true);
            signal.throwIfAborted();
            collect(rows,id);
          } catch { signal.throwIfAborted(); }
        }
        try {
          if (!tracks.has(id) && !denied.has(id)) {
            const track=await invoke<CloudTrack|null>('soundcloud_set_track',{id});
            signal.throwIfAborted();
            if (track) acceptPublic(track,id);
          }
          consecutiveErrors=0;
        } catch {
          signal.throwIfAborted();
          failed.add(id);
          consecutiveErrors++;
        }
      }
      checked.add(id);
      update(true);
    }
  }
  if (pending.length) {
    update(true);
    await Promise.all(Array.from({length:Math.min(3,pending.length)},worker));
  }
  const title=pageTitle || await name || url.split('/').at(-1)!.replaceAll('-',' ');
  signal.throwIfAborted();
  for (const [id,track] of tracks) recent.set(String(id),track);
  const issues:SetIssue[]=[];
  const ordered=order.flatMap((id,i)=>{
    const track=id && tracks.get(id);
    if (track) return [track];
    issues.push({position:i+1,title:id ? labels.get(id) : undefined,
      reason:id && denied.has(id) ? 'restricted' : id && failed.has(id) ? 'network' : 'incomplete'});
    return [];
  });
  return {title,total,tracks:ordered,issues,received:order.length};
}
