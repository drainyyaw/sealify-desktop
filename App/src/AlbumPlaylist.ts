import { invoke } from '@tauri-apps/api/core';
import { openAlbum } from './AlbumSearch.ts';
import { albumProvider, type AlbumRef } from './AlbumRef.ts';
import { catalogPage, musicService, resolvePage } from './Catalog.ts';
import { soundCloudSet } from './SoundCloudSet.ts';
import type { SoundCloudAlbum } from './SoundCloudAlbums';
import type { CloudTrack } from './SoundCloud';
import type { Credit, Listing, Recordings } from './Artists';

export const playlistNavigation=Symbol('playlistNavigation');
export type AlbumSelection={tracks?:CloudTrack[];rows?:Listing[];set?:SoundCloudAlbum};

function appleTrack(credit:Credit):CloudTrack|undefined {
  const page=credit.page;
  if(!page||musicService(page)!=='apple'||catalogPage(page)!==page||(!page.includes('?i=')&&!page.includes('/song/')))return;
  return {url:page,title:credit.title,artist:credit.artist,durationMs:credit.durationMs,catalog:{provider:'apple',downloadable:false}};
}

// Use the complete release in its original order, independently of the current filter or sort.
export async function albumTracks(item:AlbumRef,{tracks,rows,set}:AlbumSelection={}) {
  const {page}=item;
  const provider=albumProvider(page);
  let title=item.title,artwork=item.artwork,total=item.count||0;
  let list:CloudTrack[]=[];
  if(tracks?.length)list=tracks;
  else if(rows?.length && rows.length>=total && rows.every(r=>r.track) &&
    (provider==='apple'||provider==='archive'||rows.every(r=>r.release?.id===page))) {
    list=rows.map(r=>r.track!);
  }else if(provider==='soundcloud'){
    const data=await soundCloudSet(page,AbortSignal.timeout(60000),()=>{},set?.page===page&&set.ids.length?set:undefined);
    list=data.tracks;total=data.total;
  }else if(provider==='archive'){
    const data=await invoke<Recordings>('artist_recordings',{url:page,page:1});
    list=data.tracks;
  }else if(page.startsWith('apple:')){
    const id=page.slice(6);
    const credits=await invoke<Record<string,Credit[]>>('release_tracks',{ids:[id]});
    const available=new Map(rows?.map(r=>[r.credit.id,r.track]));
    const entries=credits[id]??[];
    total=Math.max(total,entries.length);
    list=entries.flatMap(c=>available.get(c.id)??appleTrack(c)??[]);
  }else if(provider==='audiomack'){
    list=await resolvePage(page);
  }else if(provider==='apple'||provider==='yandex'||provider==='deezer'||provider==='ytmusic'){
    const data=await openAlbum({...item,provider,artist:item.artist||'Неизвестный исполнитель'});
    title=data.title||title;artwork=data.artwork||artwork;list=data.tracks;
  }
  const unique=new Map<string,CloudTrack>();
  for(const track of list){
    if(!track?.url||!track.title?.trim()||track.fromLikes||unique.has(track.url))continue;
    unique.set(track.url,{...track,albumTitle:track.albumTitle||title});
  }
  if(!unique.size)throw new Error('Не удалось получить треки альбома. Попробуйте другое издание.');
  return {title,cover:artwork||list[0]?.artwork,tracks:[...unique.values()],total:Math.max(total,list.length)};
}
