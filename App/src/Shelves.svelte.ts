import { invoke } from '@tauri-apps/api/core';
import type { Song } from './Session.svelte';
import { metadata, type CloudTrack } from './SoundCloud';
import { emptyFilters } from './TrackFilters';
import { automaticTitle, playlistName } from './AutoPlaylist';
import { automaticCover } from './PlaylistCover';
import { albumKey } from './AlbumRef';
import type { ImportGroup } from './Player';

type Entry={local:string}|{track:CloudTrack;rss:boolean};
export type Personal={key:string;title:string;tracks:Entry[];albumPage?:string;albumCover?:string};
export type AddedPlaylist={key:string;created:boolean};
export type Sort='manual'|'recent'|'abc'|'count';
export type Details={description:string;tags:string[];cover?:string};
type Saved={personal:Personal[];pins:string[];queueUnpinned?:boolean;mine:string[];details:Record<string,Details>};
type Editor={key?:string;songs:Song[];title:string;pick?:boolean;artwork?:string};
export const entryId=(entry:Entry)=>'local' in entry?'local:'+entry.local:entry.track.url;
const pinLimit=2;
const pinLimitHint=`Можно закрепить только ${pinLimit} плейлиста. Сначала открепите один из них.`;

function snapshot(song:Song):Entry {
  if(song.local!==undefined)return {local:song.id.slice(6)};
  const t=song.cloud;
  if(!t||t.fromLikes)throw new Error('Сначала найдите доступную запись для «'+song.title+'».');
  return {track:{...metadata(t),widgetId:t.catalog||t.access==='rss'?undefined:t.widgetId},rss:t.access==='rss'};
}

export class PlaylistDraft {
  readonly key?:string;
  readonly artwork?:string;
  readonly pick:boolean;
  title=$state('');
  description=$state('');
  cover=$state<string>();
  tags=$state.raw<string[]>([]);
  input=$state('');
  filters=$state(emptyFilters());
  selected=$state.raw<Song[]>([]);
  reading=$state(false);
  error=$state('');
  limit=$state(50);
  constructor(editor:Editor,info?:Details){
    this.key=editor.key;this.artwork=editor.artwork;this.pick=!!editor.pick;
    this.title=editor.title;this.description=info?.description??'';
    this.cover=info?.cover;this.tags=info?.tags??[];
    this.add(editor.songs);
  }
  add(songs:Song[]){
    const all=new Map(this.selected.map(t=>[t.id,t]));
    for(const t of songs)if(t&&!t.cloud?.fromLikes&&!all.has(t.id))all.set(t.id,t);
    this.selected=[...all.values()];
  }
  get dirty(){return !!(this.title||this.description||this.tags.length||this.input||this.cover||this.selected.length||this.reading);}
}

export class Shelves {
  data=$state.raw<Saved>({personal:[],pins:[],mine:[],details:{}});
  sort=$state<Sort>('manual');
  view=$state<'grid'|'list'>('grid');
  scroll=$state(0);
  ready=$state(false);
  saving=$state(false);
  error=$state('');
  pins=$derived(new Set(this.data.pins));
  albums=$derived(new Map(this.data.personal.flatMap(list=>list.albumPage?[[albumKey(list.albumPage),list] as const]:[])));
  editor=$state.raw<Editor>();
  draft=$state.raw<PlaylistDraft>();
  begin(songs:Song[]=[],title=''){
    if(!this.draft)this.draft=new PlaylistDraft({songs,title});
    else if(songs.length){
      this.draft.add(songs);
      this.draft.filters=emptyFilters();
      this.draft.limit=50;
      if(!this.draft.title)this.draft.title=title;
    }
  }
  customize(key:string,title:string,artwork?:string){
    this.editor={key,title,artwork,songs:[]};
  }

  async load(imported:Promise<string[]|undefined>){
    try{
      const [value,urls]=await Promise.all([invoke<Saved|null>('playlist_shelves'),imported]);
      if(value){
        const {personal=[],mine=[],pins=[],queueUnpinned,details={}}=value;
        const available=new Set(['system:favorites','system:tracks','system:queue',...personal.map(p=>p.key),...(urls??[])]);
        // Preserve imported pins if the playlist file could not be read this time.
        const restored=[...new Set(pins)].filter(key=>available.has(key)||(!urls&&key.startsWith('https://')));
        this.data={personal,mine,pins:restored.slice(0,pinLimit),queueUnpinned,
          details:Object.fromEntries(Object.entries(details).filter(([key])=>!key.startsWith('mix:')))};
      }
      this.ready=true;
    }catch(e){this.error=String(e);}
  }

  private async commit(value:Saved){
    if(!this.ready||this.saving)return false;
    this.saving=true;this.error='';
    try{
      await invoke('playlist_shelves',{value});
      this.data=value;
      return true;
    }catch(e){this.error=String(e);return false;}
    finally{this.saving=false;}
  }

  private withDetails(key:string,info?:Details){
    const details={...this.data.details};
    if(info&&(info.cover||info.tags.length||info.description))details[key]=info;
    else delete details[key];
    return details;
  }

  describe(key:string,info:Details){
    return this.commit({...this.data,details:this.withDetails(key,info)});
  }

  async append(key:string,song:Song){
    const list=this.data.personal.find(p=>p.key===key);
    if(!list || list.tracks.some(entry=>entryId(entry)===song.id))return false;
    try{
      const updated={...list,tracks:[...list.tracks,snapshot(song)]};
      return await this.commit({...this.data,personal:this.data.personal.map(p=>p===list?updated:p)});
    }catch(e){this.error=String(e);return false;}
  }

  async importGroups(groups:(ImportGroup & {songs:Song[]})[],stopped:()=>boolean) {
    if(!this.ready || this.saving)throw new Error(this.error || 'Плейлисты ещё загружаются. Повторите сохранение.');
    const result:AddedPlaylist[]=[];
    const prepared:{ids:string[];base:string;cover?:string}[]=[];
    const budget=Math.min(96*1024,Math.floor(8*1024*1024/Math.max(1,groups.length)));
    for(const group of groups){
      if(stopped())return [];
      const songs=[...new Map(group.songs.map(t=>[t.id,t])).values()];
      if(!songs.length)continue;
      const ids=songs.map(s=>s.id.slice(6));
      const base=automaticTitle(songs,group.title,group.names);
      const cover=await automaticCover(base,songs,group.cover,budget).catch(()=>undefined);
      prepared.push({ids,base,cover});
    }
    if(stopped())return [];
    const added:Personal[]=[];
    const details={...this.data.details};
    for(const {base,ids,cover} of prepared){
      const {title,existing}=playlistName(base,ids,[...this.data.personal,...added]);
      if(existing){
        if(!result.some(r=>r.key===existing.key))result.push({key:existing.key,created:false});
        continue;
      }
      const list={key:'personal:'+crypto.randomUUID(),title,tracks:ids.map(local=>({local}))};
      added.push(list);
      if(cover)details[list.key]={description:'',tags:[],cover};
      result.push({key:list.key,created:true});
    }
    if(added.length){
      const ok=await this.commit({...this.data,personal:[...added,...this.data.personal],details});
      if(!ok)throw new Error(this.error || 'Идёт сохранение другого плейлиста. Повторите сохранение.');
      this.scroll=0;
    }
    return result;
  }

  async save(title:string,songs:Song[],key:string='personal:'+crypto.randomUUID(),unavailable:Entry[]=[],info?:Details,album?:Pick<Personal,'albumPage'|'albumCover'>){
    if(!title.trim())return;
    try{
      const selected=new Map(songs.map(song=>[song.id,song]));
      const entries=new Map([...selected.values()].map(snapshot).map(t=>[entryId(t),t]));
      const tracks:Entry[]=[];
      const previous=this.data.personal.find(p=>p.key===key);
      if(previous&&unavailable.length){
        const missing=new Set(unavailable.map(entryId));
        for(const old of previous.tracks){
          const id=entryId(old),entry=entries.get(id);
          if(entry){tracks.push(entry);entries.delete(id);}
          else if(missing.has(id))tracks.push(old);
        }
      }
      tracks.push(...entries.values());
      const item={...previous,...album,key,title:title.trim(),tracks};
      const personal=[item,...this.data.personal.filter(p=>p.key!==key)];
      const details=info?this.withDetails(key,info):this.data.details;
      if(await this.commit({...this.data,personal,details}))return item;
    }catch(e){this.error=String(e);}
  }

  remove(key:string){
    const {personal,pins,mine}=this.data;
    return this.commit({...this.data,details:this.withDetails(key),personal:personal.filter(p=>p.key!==key),pins:pins.filter(k=>k!==key),mine:mine.filter(k=>k!==key)});
  }

  pinControl(key:string,busy=false){
    const pinned=this.pins.has(key);
    const full=!pinned&&this.pins.size>=pinLimit;
    return {
      'aria-pressed':pinned,
      'aria-description':full?pinLimitHint:undefined,
      title:pinned?'Открепить':full?pinLimitHint:'Закрепить в верхней панели',
      disabled:full||busy||!this.ready||this.saving,
      onclick:()=>this.pin(key),
    };
  }

  private pin(key:string){
    const pins=new Set(this.data.pins);
    if(!pins.delete(key)){
      if(pins.size>=pinLimit)return;
      pins.add(key);
    }
    return this.commit({...this.data,pins:[...pins]});
  }

  async movePin(key:string,target:string){
    const pins=this.data.pins.slice();
    const from=pins.indexOf(key),to=pins.indexOf(target);
    if(from<0||to<0||from===to)return false;
    pins.splice(from,1);
    pins.splice(to,0,key);
    return this.commit({...this.data,pins});
  }

  ordered<T extends {key:string;title:string;count:number}>(items:T[]){
    const result=[...items],sort=this.sort;
    if(sort==='manual'){
      const rank=new Map(this.data.mine.map((key,i)=>[key,i]));
      result.sort((a,b)=>(rank.get(a.key)??-1)-(rank.get(b.key)??-1));
    }else if(sort==='abc')result.sort((a,b)=>a.title.localeCompare(b.title,'ru'));
    else if(sort==='count')result.sort((a,b)=>b.count-a.count);
    return result;
  }

  async move(keys:string[],from:number,to:number){
    if(from===to||!keys[from]||!keys[to])return false;
    const ordered=keys.slice();
    ordered.splice(to,0,...ordered.splice(from,1));
    if(!await this.commit({...this.data,mine:ordered}))return false;
    this.sort='manual';
    return true;
  }
}
