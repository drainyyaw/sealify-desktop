import {art,type Session} from './Session.svelte';
import type {Mix} from './Mixes';
import type {MixFeed} from './MixFeed.svelte';
import {formatTime} from './Player';

export type PlaylistTab={key:string;title:string;cover?:string};
export type PlaylistCard=PlaylistTab & {count:number;duration:string;listen:()=>void};

function duration(items:{durationMs?:number}[]){
  if(!items.length||items.some(s=>!s.durationMs))return '';
  return ' · '+formatTime(items.reduce((sum,s)=>sum+(s.durationMs??0),0));
}

export function playlistCards(player:Session,feeds:Map<Mix,MixFeed>,open:(key:string)=>void){
  const {lists,shelves,mixes}=player.playlists;
  const details=shelves.data.details;
  const mine:PlaylistCard[]=shelves.data.personal.map(list=>{
    const songs=player.personalSongs(list);
    const {key,title}=list;
    return {key,title,count:list.tracks.length,cover:details[key]?.cover??songs[0]?.artwork,duration:songs.length===list.tracks.length?duration(songs):'',
      listen:()=>player.startSongs(songs,{kind:'playlist',key,title})};
  });
  for(const {url,title,tracks} of lists){
    mine.push({key:url,title,count:tracks.length,cover:details[url]?.cover??tracks[0]?.artwork,duration:duration(tracks),
      listen:()=>tracks.some(t=>player.canPlay(t))?player.startCollection(tracks,{kind:'playlist',key:url,title}):open(url)});
  }
  const builtin=mixes.map(mix=>{
    const feed=feeds.get(mix);
    const tracks=feed?.tracks??mix.tracks;
    const key='mix:'+mix.cover;
    return {key,title:mix.title,count:tracks.length,cover:details[key]?.cover??art(mix.cover),duration:duration(tracks),
      listen:()=>player.startCollection(tracks,feed?.source??{kind:'mix',key,title:mix.title})};
  });
  return {mine:shelves.ordered('mine',mine),builtin:shelves.ordered('builtin',builtin)};
}
