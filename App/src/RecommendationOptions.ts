export const weights={sound:90,mood:80,genre:90,artist:40,guests:70,text:50,novelty:80,popularity:20,experiment:40};
export const filters={excludePlayed:false,excludeSaved:false,originals:false,excludeReuploads:false,underground:false,newOnly:false};
export const modules={enabled:true,learning:false,neural:true,harmony:true,lyrics:false,onlineLyrics:false,custom:true};
export type Controls=typeof modules;
export type Tuning=typeof weights & typeof filters;
export type AnalysisQuality='fast'|'balanced'|'maximum';
export function cleanQuality(raw:unknown):AnalysisQuality {
  return raw==='balanced'||raw==='maximum'?raw:'fast';
}
export type Profile=Controls & Tuning & {quality:AnalysisQuality};
export const defaults:Profile={...modules,...weights,...filters,quality:'fast'};
export const baseTuning:Tuning={...weights,...filters};
export type Feedback=Map<string,number>;
export type Reaction='like'|'unlike'|'add'|'repeat'|'half'|'complete'|'early'|'skip'|'reject';
export const points:Record<Reaction,number>={like:8,unlike:-8,add:10,repeat:6,half:2,complete:2,early:-4,skip:-2,reject:-10};
export function effective(flags:Controls,base:Tuning,override?:Partial<Tuning>,quality=defaults.quality):Profile {
  return {...(flags.custom?{...base,...override}:baseTuning),...flags,quality};
}
export function cleanTuning(raw:unknown){
  const result:Partial<Tuning>={};
  if(raw && typeof raw==='object')for(const [id,value] of Object.entries(raw)){
    if(Object.hasOwn(weights,id)&&Number.isInteger(value)&&value>=0&&value<=100)result[id as keyof typeof weights]=value;
    if(Object.hasOwn(filters,id)&&typeof value==='boolean')result[id as keyof typeof filters]=value;
  }
  return result;
}

export function rejectedKey(scope:string,id:string){return `no:${scope}\n${id}`;}
export function learn(memory:Feedback,id:string,artist:string,scope:string,event:Reaction){
  const change=(key:string,delta:number)=>{
    const value=Math.max(-40,Math.min(40,(memory.get(key)??0)+delta));
    memory.delete(key);
    if(value)memory.set(key,value);
  };
  if(event==='reject')change(rejectedKey(scope,id),points.reject);
  else {
    change('song:'+id,points[event]);
    if(artist)change('artist:'+artist.slice(0,128),points[event]*.25);
    if(event==='add'||event==='like')memory.delete(rejectedKey(scope,id));
  }
  while(memory.size>2048)memory.delete(memory.keys().next().value!);
}

export class ListeningProgress {
  private elapsed=0;
  private half=false;
  private last=0;
  constructor(position=0){this.last=position;}
  seek(position:number){this.last=position;}
  tick(position:number,duration:number):Reaction|undefined {
    const delta=position-this.last;
    this.last=position;
    if(delta>0 && delta<=4000)this.elapsed+=delta;
    if(!this.half && duration>0 && this.elapsed>=duration*.5){this.half=true;return 'half';}
  }
  end(duration:number,manual:boolean):Reaction|undefined {
    if(duration>0 && this.elapsed>=duration*.9)return 'complete';
    if(!manual || this.half)return;
    if(this.elapsed<5000)return 'early';
    if(this.elapsed<=20000)return 'skip';
  }
}
