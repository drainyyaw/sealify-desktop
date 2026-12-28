import {invoke} from '@tauri-apps/api/core';
import {createSubscriber,SvelteMap} from 'svelte/reactivity';
import {rotationWeight,type Plays,type Rotation,type Weight} from './Rotation';

type Rows=Record<string,Plays>;

export class PlayCounts {
  private readonly rows=new SvelteMap<string,Plays>();
  private pending=Promise.resolve();
  ready=$state(false);
  error=$state('');
  resetting=$state(false);
  private readonly subscribeClock=createSubscriber(update=>{
    const timer=setInterval(update,60000);
    return ()=>clearInterval(timer);
  });
  get now(){this.subscribeClock();return Date.now();}
  readonly total=$derived.by(()=>{
    let n=0;
    for(const row of this.rows.values())n+=row.count;
    return n;
  });
  get size(){return this.rows.size;}
  get(id:string){return this.rows.get(id);}
  weight(mode:Rotation,now=Date.now()):Weight|undefined {
    if(mode==='off'||!this.rows.size)return;
    return id=>rotationWeight(this.rows.get(id),mode,now);
  }
  reduced(mode:Rotation,now:number){
    let n=0;
    for(const row of this.rows.values())if(rotationWeight(row,mode,now)<1)n++;
    return n;
  }
  load(){
    this.pending=invoke<Rows>('play_counts').then(rows=>{
      for(const [id,row] of Object.entries(rows??{})){
        if(row&&Number.isSafeInteger(row.count)&&Array.isArray(row.recent))this.rows.set(id,row);
      }
      this.ready=true;
    }).catch(e=>{this.error=String(e);});
    return this.pending;
  }
  record(id:string){
    this.pending=this.pending.then(async()=>{
      if(!this.ready)return;
      const reply=await invoke<Rows>('play_counts',{change:{played:id}});
      if(reply?.[id])this.rows.set(id,reply[id]);
      this.error='';
    }).catch(e=>{this.error=String(e);});
  }
  resetRotation(){
    if(!this.ready||this.resetting)return;
    this.resetting=true;
    this.pending=this.pending.then(async()=>{
      await invoke('play_counts',{change:'resetRotation'});
      for(const [id,row] of this.rows)if(row.recent.length)this.rows.set(id,{...row,recent:[]});
      this.error='';
    }).catch(e=>{this.error=String(e);}).finally(()=>{this.resetting=false;});
    return this.pending;
  }
}
