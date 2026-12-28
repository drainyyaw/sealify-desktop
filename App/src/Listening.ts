import { invoke } from '@tauri-apps/api/core';
import { metadata, type CloudTrack } from './SoundCloud.ts';
import type { Song } from './Session.svelte';

type Entry = {local:string} | {track:CloudTrack;rss:boolean};
type Listening = {volume:number;resumeVolume:number;recentLimit?:number;recent:Entry[]};
type Change = {volume:number} | {recentLimit:number} | {played:Entry} | {forget:string};

export const defaultRecentLimit=12;
export const maxRecentLimit=500;
export function validRecentLimit(n:unknown):n is number {
  return typeof n==='number' && Number.isInteger(n) && n>=1 && n<=maxRecentLimit;
}

export function afterPlay(recent:string[],id:string,limit:number) {
  if (recent[0]===id) return recent;
  return [id,...recent.filter(other=>other!==id)].slice(0,limit);
}

export const listeningState=()=>invoke<Listening>('listening_state');
export const updateListening=(change:Change)=>invoke<void>('listening_state',{change});

export async function rememberPlay(song:Song) {
  if(song.local!==undefined) return updateListening({played:{local:song.id.slice(6)}});
  const track=song.cloud;
  if(!track || track.fromLikes) return;
  const saved={...metadata(track),durationMs:track.durationMs || song.durationMs,
    widgetId:!track.catalog && track.access!=='rss' ? track.widgetId : undefined};
  return updateListening({played:{track:saved,rss:track.access==='rss'}});
}
