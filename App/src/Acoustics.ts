import { invoke } from '@tauri-apps/api/core';
import { MemoryCache } from './MemoryCache.ts';
import { cachedWaveform, loadWaveform } from './Waveform.ts';
import type { CloudTrack } from './SoundCloud.ts';
import { defaults, type Profile } from './RecommendationOptions.ts';

type Harmony={chroma:number[];bass:number[];intervals:number[];key:number|null};
type Extra={embedding?:number[];harmony?:Harmony};
export type Acoustics=Extra & {
  shape:number[]; density:number; contrast:number; attack:number;
  clip:boolean; bpm?:number; bass?:number; treble?:number;
};
type Excerpt=Extra & {levels:number[];bass:number;treble:number};
const clamp=(x:number)=>Math.max(0,Math.min(1,x));

function pulse(v:number[]) {
  const hits=v.map((x,i)=>Math.max(0,x-(v[i-1]??x)-.035));
  const energy=hits.reduce((s,x)=>s+x*x,0);
  if(energy<.1 || hits.filter(x=>x>.08).length<6) return;
  let best=.33, period=0;
  for(let lag=31;lag<=100 && lag*6<v.length;lag++) {
    let value=0;
    for(let i=lag+1;i<v.length-1;i++) {
      const j=i-lag;
      value+=hits[i]*(hits[j]+.45*(hits[j-1]+hits[j+1]));
    }
    const score=value/energy;
    if(score>best+.015){best=score;period=lag;}
  }
  if(period) return Math.round(6000/period);
}

export function describeWave(levels:ArrayLike<number>,clip=false):Acoustics|undefined {
  if(levels.length<(clip?400:48) || levels.length>16384)return;
  const values=Array.from(levels);
  if(values.some(n=>!Number.isFinite(n)||n<0))return;
  const sorted=values.slice().sort((a,b)=>a-b);
  const q=(p:number)=>sorted[Math.floor(p*sorted.length)];
  const peak=q(.98);
  if(peak<=0 || q(.1)===peak && sorted[0]===peak)return;
  const v=values.map(x=>clamp(x/peak));
  const shape=Array.from({length:12},(_,i)=>{
    const from=Math.floor(i*v.length/12),to=Math.floor((i+1)*v.length/12);
    let total=0;
    for(let j=from;j<to;j++) total+=v[j];
    return total/(to-from);
  });
  const attack=v.reduce((sum,x,i)=>sum+Math.max(0,x-(v[i-1]??x)),0)/v.length;
  return {clip,shape,attack,density:q(.5)/peak,contrast:(q(.9)-q(.1))/peak,bpm:clip?pulse(v):undefined};
}

export function compareWaves(a:Acoustics,b:Acoustics) {
  if(a.clip!==b.clip)return;
  const delta=a.shape.reduce((sum,x,i)=>sum+Math.abs(x-b.shape[i]),0)/a.shape.length;
  const dynamics=clamp(1-1.4*delta-.7*Math.abs(a.density-b.density)-.6*Math.abs(a.contrast-b.contrast)-2*Math.abs(a.attack-b.attack));
  const tone=a.bass!==undefined && b.bass!==undefined && a.treble!==undefined && b.treble!==undefined
    ? clamp(1-1.65*Math.abs(Math.sqrt(a.bass)-Math.sqrt(b.bass))-2.4*Math.abs(Math.sqrt(a.treble)-Math.sqrt(b.treble))) : undefined;
  return {dynamics,tone};
}

export function similarity(a?:number[],b?:number[]){
  if(!a?.length || a.length!==b?.length)return;
  let dot=0,left=0,right=0;
  for(let i=0;i<a.length;i++){dot+=a[i]*b[i];left+=a[i]**2;right+=b[i]**2;}
  const n=Math.sqrt(left*right);
  if(n>0 && Number.isFinite(n))return clamp(dot/n);
}
const wheel=['8B','3B','10B','5B','12B','7B','2B','9B','4B','11B','6B','1B',
  '5A','12A','7A','2A','9A','4A','11A','6A','1A','8A','3A','10A'];
const tones=['C','C♯','D','E♭','E','F','F♯','G','A♭','A','B♭','B'];
export const keyName=(n:number)=>`${tones[n%12]}${n>=12?'m':''} (${wheel[n]})`;
export function harmonicMatch(a:Harmony,b:Harmony){
  const x=a.key===null?undefined:wheel[a.key], y=b.key===null?undefined:wheel[b.key];
  const distance=x&&y?Math.abs(parseInt(x)-parseInt(y)):Infinity;
  const compatible=!!(x && y && (distance===0 || x.at(-1)===y.at(-1) && (distance===1||distance===11)));
  const label=compatible?`${keyName(a.key!)} и ${keyName(b.key!)}`:undefined;
  return {label,chroma:similarity(a.chroma,b.chroma),bass:similarity(a.bass,b.bass),intervals:similarity(a.intervals,b.intervals)};
}

const profiles=new MemoryCache<Acoustics|null>(384,1_800_000);
const copies=new MemoryCache<number>(384,1_800_000);
let nextCopy=0;
const clipKey=(copy:number,p:Profile)=>`clip:${copy}:${p.quality}:${+p.harmony}${+p.neural}`;
export function forgetAudio(id:string){
  copies.delete(id);
}
export function knownAudio(track:CloudTrack,offline:boolean,p=defaults) {
  if(offline){
    const copy=copies.get(track.url);
    return copy===undefined?undefined:profiles.get(clipKey(copy,p));
  }
  const key='wave:'+track.url;
  const profile=profiles.get(key);
  if(profile!==undefined)return profile;
  const wave=cachedWaveform(track.url);
  if(wave){
    const audio=describeWave(wave)??null;
    profiles.set(key,audio);
    return audio;
  }
}

export async function analyseAudio(track:CloudTrack,offline:boolean,signal:AbortSignal,p=defaults) {
  const known=knownAudio(track,offline,p);
  if(known!==undefined)return known;
  signal.throwIfAborted();
  let profile:Acoustics|undefined;
  let key='wave:'+track.url;
  if(offline){
    const copy=copies.get(track.url)??++nextCopy;
    copies.set(track.url,copy);
    key=clipKey(copy,p);
    const data=await invoke<Excerpt|null>('recommendation_audio',{id:track.url,neural:p.neural,harmony:p.harmony,quality:p.quality});
    signal.throwIfAborted();
    if(copies.get(track.url)!==copy)return;
    if(data?.levels && Number.isFinite(data.bass) && Number.isFinite(data.treble)) {
      profile=describeWave(data.levels,true);
      if(profile){
        profile.bass=clamp(data.bass);profile.treble=clamp(data.treble);
        if(p.neural && data.embedding?.length===256)profile.embedding=data.embedding;
        if(p.harmony && data.harmony?.chroma?.length===12)profile.harmony=data.harmony;
      }
    }
  }else if(track.waveform && !track.fromLikes){
    const wave=await loadWaveform(track.url,track.waveform,signal);
    if(wave)profile=describeWave(wave);
  }else return;
  signal.throwIfAborted();
  if(profile || offline)profiles.set(key,profile??null);
  return profile;
}
