import { primary } from './Affinity.ts';
import type { Options } from './Recommendations.ts';
import type { Session, Song } from './Session.svelte';
import type { CloudTrack } from './SoundCloud';

export function recording(song:Song):CloudTrack {
  const match=song.fileMatch?.tracks[0];
  const row=song.cloud ?? {url:song.id,title:song.title,artist:song.fileInfo?.channelOnly&&!match?'':song.artist,durationMs:song.durationMs};
  const info=song.fileInfo;
  if(!info)return row;
  return {...row,genre:row.genre || info.genre,albumTitle:row.albumTitle || info.album,
    isrc:row.isrc || info.tags.isrc || match?.isrc,bpm:row.bpm || Number(info.tags.bpm) || undefined,
    tags:[row.tags,info.soundtrack,info.version,...info.hashtags].filter(Boolean).join(' '),
    credits:row.credits || [row.artist,info.composer!==row.artist && info.composer].filter(Boolean).join(', ')};
}

export function discoveryContext(player:Session,seeds:CloudTrack[],tags:string,includeLibrary:boolean,scope=''):Options {
  const settings=player.discoverySettings;
  const profile=settings?.profile(scope);
  const originals=new Set(seeds.map(t=>t.url));
  const together=new Map<string,number>();
  const library=new Map<string,CloudTrack>();
  const localOnly=seeds.every(t=>t.url.startsWith('local:') || t.fromLikes);
  function add(t:CloudTrack){
    if(originals.has(t.url) || t.fromLikes || library.size>=160 || library.has(t.url))return;
    if(localOnly && !player.offline.has(t.url))return;
    if(player.offline.has(t.url) || player.canPlay(t))library.set(t.url,t);
  }
  function overlap(tracks:CloudTrack[]){
    if(!tracks.length)return;
    const shared=tracks.reduce((n,t)=>n+Number(originals.has(t.url)),0);
    if(!shared)return;
    const weight=Math.min(2,4*shared/Math.sqrt(tracks.length*originals.size));
    for(const track of tracks)if(!originals.has(track.url)){
      together.set(track.url,(together.get(track.url)??0)+weight);
      if(includeLibrary)add(track);
    }
  }
  const {lists,shelves}=player.playlists;
  for(const list of shelves.data.personal.slice(0,32)){
    const tracks=list.tracks.slice(0,512).flatMap(e=>{
      if('track' in e)return [e.track];
      const song=player.songById('local:'+e.local);
      return song?[recording(song)]:[];
    });
    overlap(tracks);
  }
  for(const list of lists.slice(0,32))overlap(list.tracks.slice(0,512));
  const likedTrackArtists=new Set<string>();
  for(const id of [...player.liked].slice(-256)){
    const song=player.songById(id);
    if(!song || song.cloud?.fromLikes)continue;
    const artist=primary(recording(song));
    if(artist)likedTrackArtists.add(artist);
  }
  if(includeLibrary){
    const rows=player.songs;
    const step=Math.max(1,Math.ceil(rows.length/640));
    const artists=new Set(seeds.slice(0,128).map(primary).filter(Boolean));
    const rest:CloudTrack[]=[];
    for(let i=rows.length-1;i>=0;i-=step){
      const t=recording(rows[i]);
      if(artists.has(primary(t)))add(t);
      else rest.push(t);
    }
    for(const t of rest)add(t);
  }
  const saved=new Set<string>();
  if(profile?.excludeSaved){
    for(const t of player.songs)saved.add(t.id);
    for(const list of lists)for(const t of list.tracks)saved.add(t.url);
  }
  return {mode:player.discovery,tags,liked:player.liked,recent:new Set(player.recent),scope,profile,saved,
    memory:settings?.learning?new Map(settings.memory):undefined,
    offline:player.offline,likedTrackArtists,together,library:[...library.values()]};
}
