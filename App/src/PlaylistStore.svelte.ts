import { invoke } from '@tauri-apps/api/core';
import type { Playlist } from './Playlists';
import { metadata } from './SoundCloud';
import { Shelves } from './Shelves.svelte';

export class PlaylistStore {
  readonly shelves=new Shelves();
  lists=$state.raw<Playlist[]>([]);
  selected=$state('');
  current=$derived(this.lists.find(list=>list.url===this.selected));
  personal=$derived(this.shelves.data.personal.find(list=>list.key===this.selected));
  busy=$state(false);
  error=$state('');

  async restore() {
    this.busy=true;
    try {
      const lists=await invoke<Playlist[]>('saved_playlists');
      this.lists=(lists ?? []).map(list=>({...list,tracks:list.tracks.map(t=>t.widgetId ? {...t,access:'widget' as const} : t)}));
      return this.lists.map(list=>list.url);
    } catch (e) { this.error=String(e); }
    finally { this.busy=false; }
  }

  async save(playlist:Playlist) {
    if (this.busy || !playlist.tracks.length) return false;
    this.busy=true;
    try {
      const tracks=playlist.tracks.map(t=>({...metadata(t),widgetId:t.widgetId}));
      await invoke('save_playlist',{playlist:{...playlist,tracks}});
      this.lists=[playlist,...this.lists.filter(list=>list.url!==playlist.url)];
      this.shelves.scroll=0;
      this.error='';
      return true;
    } finally { this.busy=false; }
  }

  async remove(url:string) {
    if (this.busy) return;
    this.busy=true;
    try {
      await invoke('remove_playlist',{url});
      this.lists=this.lists.filter(list=>list.url!==url);
      if(this.shelves.pins.has(url)||this.shelves.data.mine.includes(url)||this.shelves.data.details[url])await this.shelves.remove(url);
      if (this.selected===url) this.selected='';
      this.error='';
    } catch (e) { this.error=String(e); }
    finally { this.busy=false; }
  }
}
