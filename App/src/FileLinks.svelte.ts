import { invoke } from '@tauri-apps/api/core';
import { SvelteMap } from 'svelte/reactivity';
import { compactReference,lookupMatches,matchRequest,restoredMatch,type CachedLinks,type FileMatch,type MatchRequest } from './FileMatching';
import { coverSources } from './Artwork';
import { playlistCover } from './PlaylistCover';
import type { FileInfo,FileScan } from './FileMetadata';

type Job={request:MatchRequest;modified:number;bytes:number;checked:number;disabled:boolean};
type Status='waiting'|'searching'|'done'|'failed'|'disabled';
const day=86400000;

async function thumbnail(result:FileMatch,signal:AbortSignal){
  const url=result.tracks[0]?.artwork;
  if(!url)return;
  for(const src of coverSources(url,'card')){
    signal.throwIfAborted();
    try {
      const bytes=await invoke<ArrayBuffer>('cover_thumbnail',{url:src});
      if(!(bytes instanceof ArrayBuffer) || !bytes.byteLength || bytes.byteLength>1048576)continue;
      const head=new Uint8Array(bytes)[0];
      const type=head===0x89?'image/png':head===0x52?'image/webp':'image/jpeg';
      return await playlistCover(new File([bytes],'cover',{type}),128*1024);
    } catch {}
  }
}

export class FileLinks {
  private jobs=new Map<string,Job>();
  private queue=new Set<string>();
  private active=new Map<string,AbortController>();
  private writes=Promise.resolve();
  private matches=new SvelteMap<string,FileMatch>();
  private states=new SvelteMap<string,Status>();
  private online=false;
  private workers=0;
  busy=$state(false);
  error=$state('');
  get(id:string){return this.matches.get(id);}
  status(id:string){return this.states.get(id);}
  enable(value:boolean){
    if(this.online===value)return;
    this.online=value;
    if(value){
      for(const [id,job] of this.jobs)if(!job.disabled && !this.fresh(id,job))this.enqueue(id);
    }else{
      for(const id of [...this.queue,...this.active.keys()])this.cancel(id);
    }
  }
  private cancel(id:string){
    this.queue.delete(id);
    this.active.get(id)?.abort();this.active.delete(id);
    this.states.delete(id);
  }
  forget(id:string){this.cancel(id);this.jobs.delete(id);this.matches.delete(id);}
  private fresh(id:string,job:Job){
    const age=Date.now()-job.checked;
    return age>=0 && age<(this.matches.get(id)?.tracks.length ? day*30 : day);
  }
  register(id:string,info:FileInfo,ms:number|undefined,scan:FileScan,refresh:boolean){
    this.forget(id);
    const request=matchRequest(info,ms);
    if(!request || !scan.modified)return;
    const cached=scan.links;
    const job={request,modified:scan.modified,bytes:scan.bytes,checked:cached?.checked??0,disabled:!!cached?.disabled};
    this.jobs.set(id,job);
    if(job.disabled){this.states.set(id,'disabled');return;}
    if(cached){
      this.matches.set(id,restoredMatch(request,cached));
      this.states.set(id,'done');
    }
    if(this.online && (refresh || !this.fresh(id,job)))this.enqueue(id);
  }
  reset(id:string){
    const job=this.jobs.get(id);
    if(!job)return;
    this.cancel(id);this.matches.delete(id);
    job.disabled=true;job.checked=0;
    this.states.set(id,'disabled');this.persist(id,job,{tracks:[]});
  }
  retry(id:string){
    const job=this.jobs.get(id);
    if(!job)return;
    this.cancel(id);job.disabled=false;this.enqueue(id,true);
  }
  private persist(id:string,job:Job,match:FileMatch){
    const {modified,bytes,disabled,checked}=job;
    const artistOnly=!match.tracks.length && !!match.profile;
    const links:CachedLinks={modified,bytes,disabled,checked,artistOnly,cover:match.cover,
      tracks:(artistOnly?[match.profile!]:match.tracks).map(compactReference)};
    this.writes=this.writes.then(async()=>{
      if(this.jobs.get(id)!==job)return;
      try{await invoke('save_file_links',{id,links});}
      catch{if(this.jobs.get(id)===job)this.error='Не удалось сохранить оформление на диске.';}
    });
  }
  private enqueue(id:string,first=false){
    if(first)this.queue=new Set([id,...this.queue]);else this.queue.add(id);
    this.states.set(id,'waiting');
    if(this.workers<2)void this.work();
  }
  private async work(){
    this.workers++;this.busy=true;
    try{
      while(this.queue.size){
        const id=this.queue.values().next().value!;
        this.queue.delete(id);
        const job=this.jobs.get(id);
        if(!job || job.disabled)continue;
        const task=new AbortController();this.active.set(id,task);
        const {signal}=task;
        const current=()=>!signal.aborted && this.jobs.get(id)===job && this.active.get(id)===task;
        this.states.set(id,'searching');
        const previous=this.matches.get(id);
        try {
          const result=await lookupMatches(job.request,signal,partial=>{
            if(current() && partial.profile && !previous?.profile)this.matches.set(id,partial);
          });
          if(!current())continue;
          if(previous?.tracks.length && !result.tracks.length){this.states.set(id,'done');continue;}
          if(result.tracks.length){
            result.cover=await thumbnail(result,signal);
            if(!result.cover && previous?.tracks[0]?.url===result.tracks[0].url)result.cover=previous.cover;
          }
          if(!current())continue;
          job.checked=Date.now();
          this.matches.set(id,{...result});
          this.persist(id,job,result);this.states.set(id,'done');
        }catch{if(current())this.states.set(id,'failed');}
        finally{if(this.active.get(id)===task)this.active.delete(id);}
        if(this.queue.size)await new Promise(resolve=>setTimeout(resolve,400));
      }
    }finally{this.workers--;this.busy=this.workers>0;}
  }
}
