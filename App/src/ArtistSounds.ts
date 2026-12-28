import { widgetOrigin } from './Widget.ts';
import { waveformUrl } from './Waveform.ts';
import { trackUrl, type CloudTrack, type SearchHit } from './SoundCloud.ts';
import { MemoryCache } from './MemoryCache.ts';

export type Account = {userId:string; handle:string; name:string; avatar?:string};
const cache = new MemoryCache<CloudTrack[]>(20,180_000);
const singles = new MemoryCache<CloudTrack|null>(64,180_000);
const validHandle = /^[\w-]{1,128}$/;
const image = (url:unknown) => typeof url==='string' && /^https:\/\/i1\.sndcdn\.com\/[\w.-]+$/.test(url) ? url : undefined;

function widgetOwner(sounds:unknown[], handle:string):Account|undefined {
  if (!validHandle.test(handle)) return;
  for (const sound of sounds) {
    const row = sound as {user_id?:unknown; user?:{id:number; permalink:string; permalink_url:string; username:string; avatar_url?:string}};
    const user=row?.user;
    if (!user || user.permalink!==handle || user.permalink_url!==`https://soundcloud.com/${handle}` ||
        !Number.isSafeInteger(user.id) || user.id<=0 || row.user_id!==user.id ||
        typeof user.username!=='string' || !user.username.trim()) continue;
    return {handle,userId:String(user.id),name:user.username.trim().slice(0,200),avatar:image(user.avatar_url)};
  }
}

export function publicSounds(value:unknown, profile:Account|string): CloudTrack[] {
  if (!Array.isArray(value)) return [];
  const sounds=value.slice(0,200);
  const account=typeof profile==='string' ? widgetOwner(sounds,profile) : profile;
  if (!account) return [];
  const tracks:CloudTrack[]=[];
  const seen=new Set<string>();
  for (const sound of sounds) {
    if (!sound || !Number.isSafeInteger(sound.id) || sound.id<=0 || sound.public!==true ||
        sound.sharing!=='public' || sound.state!=='finished' || sound.playable!==true ||
        sound.streamable!==true || sound.policy!=='ALLOW' || sound.embeddable_by!=='all' ||
        String(sound.user_id)!==account.userId || sound.user?.permalink!==account.handle ||
        (sound.user.id!=null && String(sound.user.id)!==account.userId) ||
        typeof sound.title!=='string' || !sound.title.trim() || typeof sound.permalink_url!=='string') continue;
    const durationMs=sound.full_duration ?? sound.duration;
    if (!Number.isSafeInteger(durationMs) || durationMs<=0 || durationMs>86400000 ||
        !Number.isSafeInteger(sound.duration) || Math.abs(sound.duration-durationMs)>1500) continue;
    let url:string;
    try { url=trackUrl(sound.permalink_url); } catch { continue; }
    if (url!==sound.permalink_url || !url.startsWith(`https://soundcloud.com/${account.handle}/`) || seen.has(url)) continue;
    seen.add(url);
    const publisher=sound.publisher_metadata;
    const isrc=typeof publisher?.isrc==='string' ? publisher.isrc.toUpperCase().replaceAll('-','') : '';
    const upc=String(publisher?.upc_or_ean ?? '');
    const artwork=image(sound.artwork_url);
    const waveform=waveformUrl(sound.waveform_url);
    const bpm=Number(sound.bpm);
    const released=Date.parse(sound.release_date || sound.created_at);
    tracks.push({url,title:sound.title.trim().slice(0,500),artist:account.name,artistAvatar:account.avatar,artwork,
      durationMs,widgetId:String(sound.id),access:'widget',
      ...(waveform && {waveform}),
      ...(bpm>=40 && bpm<=240 && {bpm}),
      ...(Number.isSafeInteger(sound.playback_count) && sound.playback_count>=0 && {plays:sound.playback_count}),
      ...(Number.isFinite(released) && released>0 && {released}),
      ...(typeof sound.genre==='string' && {genre:sound.genre.trim().slice(0,100)}),
      ...(typeof sound.tag_list==='string' && {tags:sound.tag_list.slice(0,512)}),
      officialDownload:sound.downloadable===true && sound.has_downloads_left!==false,
      isrc:/^[A-Z]{2}[A-Z0-9]{3}\d{7}$/.test(isrc) ? isrc : undefined,
      upc:/^\d{12,14}$/.test(upc) ? upc : undefined,
      credits:typeof publisher?.artist==='string' ? publisher.artist.slice(0,200) : undefined,
      albumTitle:typeof publisher?.album_title==='string' ? publisher.album_title.slice(0,250) : undefined});
  }
  return tracks;
}

export async function trackSound(hit:SearchHit, signal:AbortSignal, refresh=false) {
  if (signal.aborted || !validHandle.test(hit.handle) || !hit.url.startsWith(`https://soundcloud.com/${hit.handle}/`) ||
      trackUrl(hit.url)!==hit.url) return;
  const key=hit.url;
  const known=refresh ? undefined : singles.get(key);
  if (known!==undefined) return known ?? undefined;
  const tracks=publicSounds(await widgetSounds(hit.url,signal,true),hit.handle);
  const track=tracks.find(row=>row.url===hit.url);
  if (!signal.aborted) singles.set(key,track ?? null);
  return track;
}

export function artistSounds(account:Account|string, signal:AbortSignal, refresh=false): Promise<CloudTrack[]> {
  if (signal.aborted) return Promise.resolve([]);
  const handle=typeof account==='string' ? account : account.handle;
  if (!validHandle.test(handle) || (typeof account!=='string' && !/^[1-9]\d{0,19}$/.test(account.userId))) return Promise.resolve([]);
  const key=typeof account==='string' ? handle : `${account.userId}:${handle}`;
  const cached=refresh ? undefined : cache.get(key);
  if (cached) return Promise.resolve(cached);
  const url=typeof account==='string' ? `https://soundcloud.com/${handle}` : `https://api.soundcloud.com/users/${account.userId}`;
  return widgetSounds(url,signal,false).then(sounds=>{
    const tracks=publicSounds(sounds,account);
    if (tracks.length && !signal.aborted) cache.set(key,tracks);
    return tracks;
  });
}

type SetReader=(rows:unknown[])=>boolean;

export function widgetSounds(url:string,signal:AbortSignal,single:boolean,set?:SetReader):Promise<unknown[]> {
  return new Promise((resolve,reject)=>{
    signal.throwIfAborted();
    const frame=document.createElement('iframe');
    frame.style.cssText='position:fixed;left:0;bottom:0;visibility:hidden;pointer-events:none';
    frame.inert=true;
    const likes=!!set && url.endsWith('/favorites');
    const maxMessage=(likes ? 32 : 4)*1024*1024;
    frame.title=single ? 'Проверка трека SoundCloud' : likes ? 'Лайки SoundCloud' : set ? 'Плейлист SoundCloud' : 'Каталог исполнителя SoundCloud';
    frame.sandbox.add('allow-scripts','allow-same-origin');
    frame.referrerPolicy='origin';
    frame.allow="autoplay 'none'";
    const retry=(!single && !set || likes) ? window.setTimeout(()=>{if (frame.isConnected) frame.src=frame.src;},6500) : undefined;
    let timer=window.setTimeout(fail,likes ? 16000 : set ? 7500 : single ? 5500 : 16000);
    let poll:number|undefined;
    let reads=0;
    const read=()=>frame.contentWindow?.postMessage(JSON.stringify({method:'getSounds',value:null}),widgetOrigin);
    function cleanup() {
      clearTimeout(timer);
      clearTimeout(retry);
      clearTimeout(poll);
      signal.removeEventListener('abort',fail);
      window.removeEventListener('message',receive);
      frame.remove();
    }
    function fail() {
      cleanup();
      if (signal.aborted) return reject(signal.reason);
      if (reads) return resolve([]);
      reject(new Error('Не удалось получить список записей SoundCloud.'));
    }
    function receive(event:MessageEvent) {
      if (!frame.contentWindow || event.source!==frame.contentWindow || event.origin!==widgetOrigin ||
          typeof event.data!=='string' || event.data.length>maxMessage) return;
      let message;
      try { message=JSON.parse(event.data); } catch { return; }
      if (message?.method==='ready') {
        clearTimeout(retry);
        read();
      } else if (message?.method==='getSounds' && Array.isArray(message.value)) {
        clearTimeout(poll);
        if (set) {
          reads++;
          if (likes && reads===1) {
            clearTimeout(timer);
            timer=window.setTimeout(fail,90000);
          }
          if (!set(message.value) && reads<(likes ? 80 : 8)) {
            if (!signal.aborted) poll=window.setTimeout(read,Math.min(300*reads,1200));
            return;
          }
        }
        cleanup();
        resolve(set ? [] : message.value);
      } else if (message?.method==='error') fail();
    }
    signal.addEventListener('abort',fail,{once:true});
    window.addEventListener('message',receive);
    frame.src=`${widgetOrigin}/player/?`+new URLSearchParams({url,
      visual:'false',auto_play:'false',show_comments:'false',show_reposts:'false'});
    document.body.append(frame);
  });
}

export function setTracks(sounds:unknown[]) {
  return sounds.slice(0,2000).flatMap(sound=>{
    const handle=(sound as {user?:{permalink?:unknown}})?.user?.permalink;
    return typeof handle==='string' ? publicSounds([sound],handle) : [];
  });
}

