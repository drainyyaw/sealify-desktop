import { invoke } from '@tauri-apps/api/core';
import { SvelteMap } from 'svelte/reactivity';
import { describeFile, type FileInfo, type FileScan } from './FileMetadata';
import type { Song } from './Session.svelte';
import { FileLinks } from './FileLinks.svelte';

export class FileIndex {
  readonly links=new FileLinks();
  private pending=new Map<string,boolean>();
  private readonly active=new Map<string,Song>();
  private running?:Promise<void>;
  private readonly rows=new SvelteMap<string,FileInfo>();
  private readonly covers=new SvelteMap<string,string>();
  private readonly lookup:(id:string)=>Song|undefined;
  busy=$state(false);
  error=$state('');
  constructor(lookup:(id:string)=>Song|undefined){this.lookup=lookup;}
  get(id:string){return this.rows.get(id);}
  artwork(id:string){return this.covers.get(id);}
  forget(id:string){this.active.delete(id);this.pending.delete(id);this.rows.delete(id);this.covers.delete(id);this.links.forget(id);}
  scan(ids:Iterable<string>,refresh=false){
    if(refresh)this.error='';
    for(const id of ids){
      this.active.delete(id);
      this.pending.set(id,refresh || !!this.pending.get(id));
    }
    if(!this.running && this.pending.size)this.running=this.run();
  }
  async ready(){await this.running;}
  private async run(){
    this.busy=true;
    try {
      while(this.pending.size){
        await new Promise(resolve=>setTimeout(resolve,12));
        const batch=this.active;
        batch.clear();
        const refresh=this.pending.values().next().value;
        for(const [id,force] of this.pending){
          if(batch.size===24 || force!==refresh)break;
          this.pending.delete(id);
          const song=this.lookup(id);
          if(song)batch.set(id,song);
        }
        if(!batch.size)continue;
        const results=await invoke<[string,FileScan][]>('file_tags',{ids:[...batch.keys()],refresh}).catch(()=>null);
        if(!results){this.error='Не удалось обновить теги файлов.';continue;}
        if(!Array.isArray(results))continue;
        if(refresh && results.length<batch.size)this.error='Часть файлов не удалось прочитать.';
        for(const [id,scan] of results){
          const song=batch.get(id);
          if(!song || this.lookup(id)!==song || !scan?.tags)continue;
          const info=describeFile(scan,song.fileTitle || song.title);
          this.rows.set(id,info);
          if(song.local!==undefined)this.links.register(id,info,song.durationMs,scan,!!refresh);
          if(!info.hasCover){this.covers.delete(id);continue;}
          if(!(song.local!==undefined?song.embeddedArtwork:song.artwork) || refresh){
            const image=await invoke<string|null>('embedded_cover',{id}).catch(()=>null);
            if(image && batch.has(id) && this.lookup(id)===song && this.rows.get(id)===info)this.covers.set(id,image);
          }
        }
      }
    } catch {this.error='Не удалось обновить теги файлов.';}
    finally {this.active.clear();this.running=undefined;this.busy=false;}
  }
}
