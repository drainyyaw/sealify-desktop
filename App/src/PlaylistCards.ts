import type {Session} from './Session.svelte';
import {downloadsTitle,formatTime} from './Player';
import {trackImage} from './Artwork';
import {entryId,type Personal} from './Shelves.svelte';
import type {Playlist} from './Playlists';
import favoriteCover from './Assets/Seals/Seal02.webp';
import offlineCover from './Assets/Offline.webp';
import queueCover from './Assets/Seals/Seal07.webp';

export type PlaylistTab={key:string;title:string;cover?:string};
export type PlaylistCard=PlaylistTab & {count:number;duration:string;listen:()=>void};

function duration(items:{durationMs?:number}[]){
  if(!items.length||items.some(s=>!s.durationMs))return '';
  return ' · '+formatTime(items.reduce((sum,s)=>sum+(s.durationMs??0),0));
}

export function systemCover(player:Session,favorite:boolean){
  const song=(favorite?player.favoriteCovers:player.offlineCovers)[0];
  return song?trackImage(song.id,song.artwork,'thumb').src:favorite?favoriteCover:offlineCover;
}

export function pinnedPlaylists(player:Session){
  const {lists,shelves}=player.playlists;
  if(!shelves.data.pins.length)return [];
  const byKey=new Map<string,PlaylistTab>();
  for(const {key,title,tracks,albumCover} of shelves.data.personal){
    if(shelves.pins.has(key))byKey.set(key,{key,title,cover:albumCover??(tracks[0]&&player.songById(entryId(tracks[0]))?.artwork)});
  }
  for(const {url:key,title,tracks} of lists){
    if(shelves.pins.has(key))byKey.set(key,{key,title,cover:tracks[0]?.artwork});
  }
  for(const key of ['system:favorites','system:tracks']){
    if(!shelves.pins.has(key))continue;
    const favorite=key==='system:favorites';
    byKey.set(key,{key,title:favorite?'Любимые':downloadsTitle,cover:systemCover(player,favorite)});
  }
  if(shelves.pins.has('system:queue')){
    const song=player.queueCovers[0];
    byKey.set('system:queue',{key:'system:queue',title:'Очередь',cover:song?trackImage(song.id,song.artwork,'thumb').src:queueCover});
  }
  return shelves.data.pins.flatMap(key=>{
    const card=byKey.get(key);
    return card?[{...card,cover:shelves.data.details[key]?.cover??card.cover}]:[];
  });
}

export function playPlaylist(player:Session,list:Personal|Playlist,open:(key:string)=>void){
  const key='key' in list?list.key:list.url;
  const source={kind:'playlist' as const,key,title:list.title};
  if('key' in list){
    const songs=player.personalSongs(list);
    if(songs.some(song=>!song.cloud||player.canPlay(song.cloud)))return player.startSongs(songs,source);
  }else if(list.tracks.some(track=>player.canPlay(track)))return player.startCollection(list.tracks,source);
  open(key);
}

export function playlistCards(player:Session,open:(key:string)=>void){
  const {lists,shelves}=player.playlists;
  const details=shelves.data.details;
  const mine:PlaylistCard[]=shelves.data.personal.map(list=>{
    const songs=player.personalSongs(list);
    const {key,title}=list;
    return {key,title,count:list.tracks.length,cover:details[key]?.cover??list.albumCover??songs[0]?.artwork,duration:songs.length===list.tracks.length?duration(songs):'',
      listen:()=>playPlaylist(player,list,open)};
  });
  for(const list of lists){
    const {url,title,tracks}=list;
    mine.push({key:url,title,count:tracks.length,cover:details[url]?.cover??tracks[0]?.artwork,duration:duration(tracks),
      listen:()=>playPlaylist(player,list,open)});
  }
  return shelves.ordered(mine);
}
