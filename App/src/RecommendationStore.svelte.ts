import { invoke } from '@tauri-apps/api/core';
import { baseTuning, cleanQuality, cleanTuning, defaults, effective, learn, modules, rejectedKey, type Controls, type Tuning, type Reaction } from './RecommendationOptions';
import { primary } from './Affinity';
import type { Song } from './Session.svelte';

export class RecommendationStore {
  flags=$state.raw<Controls>({...modules});
  quality=$state(defaults.quality);
  base=$state.raw<Tuning>({...baseTuning});
  lists=$state.raw<Record<string,Partial<Tuning>>>({});
  ready=$state(false);
  error=$state('');
  revision=$state(0);
  feedbackRevision=$state(0);
  readonly memory=new Map<string,number>();
  epoch=0;
  private version=0;
  profile(scope:string){return effective(this.flags,this.base,this.lists[scope],this.quality);}
  get enabled(){return this.ready && this.flags.enabled;}
  get learning(){return this.enabled && this.flags.learning;}
  async load(){
    try{
      const data=await invoke<string|null>('recommendation_state');
      if(typeof data!=='string')return;
      const raw=JSON.parse(data);
      if(raw?.version!==1)return;
      const flags={...modules};
      for(const key of Object.keys(flags) as (keyof Controls)[])if(typeof raw[key]==='boolean')flags[key]=raw[key];
      this.flags=flags;
      this.quality=cleanQuality(raw.quality);
      this.base={...baseTuning,...cleanTuning(raw.base)};
      this.lists=Object.fromEntries(Object.entries(raw.lists??{}).slice(0,4096).map(([k,v])=>[k,cleanTuning(v)]));
      for(const [key,value] of (raw.feedback??[]).slice(-2048)){
        if(typeof key==='string' && Number.isFinite(value) && Math.abs(value)<=40)this.memory.set(key,value);
      }
      this.feedbackRevision++;
    }catch{this.error='Не удалось прочитать настройки рекомендаций.';}
    finally{this.ready=true;}
  }
  private save(){
    if(!this.ready)return;
    const version=++this.version;
    const data=JSON.stringify({version:1,...this.flags,quality:this.quality,base:this.base,lists:this.lists,feedback:[...this.memory]});
    void invoke('recommendation_state',{data}).then(()=>{if(version===this.version)this.error='';})
      .catch(()=>{if(version===this.version)this.error='Не удалось сохранить настройки рекомендаций.';});
  }
  setQuality(value:string){
    const quality=cleanQuality(value);
    if(quality===this.quality)return;
    this.quality=quality;
    this.revision++;
    this.save();
  }
  toggle(key:keyof Controls){
    this.flags={...this.flags,[key]:!this.flags[key]};
    if(key==='enabled' || key==='learning')this.epoch++;
    this.revision++;
    this.save();
  }
  tune(scope:string,patch:Partial<Tuning>){
    if(!scope)this.base={...this.base,...cleanTuning(patch)};
    else this.lists={...this.lists,[scope]:{...this.lists[scope],...cleanTuning(patch)}};
    this.revision++;
    this.save();
  }
  reset(scope:string){
    if(!scope)this.base={...baseTuning};
    else {const lists={...this.lists};delete lists[scope];this.lists=lists;}
    this.revision++;
    this.save();
  }
  clear(){this.memory.clear();this.epoch++;this.feedbackRevision++;this.revision++;this.save();}
  hidden(scope:string,id:string){
    this.feedbackRevision;
    return this.learning && this.memory.has(rejectedKey(scope,id));
  }
  react(song:Song,scope:string,event:Reaction){
    if(!this.learning || song.cloud?.fromLikes)return;
    const artist=primary(song.cloud??{url:song.id,title:song.title,artist:song.artist});
    learn(this.memory,song.id,artist,scope,event);
    this.feedbackRevision++;
    this.save();
  }
}
