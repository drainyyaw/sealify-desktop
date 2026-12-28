import {invoke} from '@tauri-apps/api/core';
import {cachedLyrics,lyricsQuery,onLyricsSaved,parseSheet,type Sheet} from './Lyrics.ts';
import {MemoryCache} from './MemoryCache.ts';
import type {CloudTrack} from './SoundCloud';

const themes:Record<string,RegExp>={
  'одиночество':/^(одинок|одиноч|пустот|покинут|брошен|lonel|alone$|empty$|isolat|solitude$)/,
  'отношения':/^(любл|любов|поцелу|обним|сердц|kiss|heart|love|darling|романтик)/,
  'ностальгия':/^(прошл|вспомин|детств|вчера|помню|памят|nostalgi|memori|remember|yesterday)/,
  'агрессия':/^(злост|ярост|ненави|драк|враг|войн|fight|rage|hate|angry|anger|enemy|battle)/,
  'самоутверждение':/^(побед|успех|лучши|вершин|докаж|корол|champion|winner|stronger|king$|fame$|success)/,
  'ночная жизнь':/^(ноч[ьи]|ночн|клуб|полноч|танц|неон|night|club|party|dance|midnight|neon)/,
  'меланхолия':/^(слез|печал|боль|тоска|груст|плач|разбит|broken|tears|cry|pain|sad|sorrow|hurt)/,
};
export function lyricThemes(text:string){
  const counts=new Map<string,number>();
  const lines=new Set(text.slice(0,48000).toLowerCase().replaceAll('ё','е').replace(/\[[^\]\n]*\]|<[^>\n]*>/g,'').split('\n').map(s=>s.trim()));
  for(const line of lines){
    const words=line.match(/[\p{L}]+/gu)??[];
    for(const [theme,pattern] of Object.entries(themes)){
      if(words.some(w=>pattern.test(w)))counts.set(theme,(counts.get(theme)??0)+1);
    }
  }
  return [...counts].filter(([,n])=>n>=2).sort((a,b)=>b[1]-a[1]).slice(0,3).map(([name])=>name);
}

const saved=new MemoryCache<string[]>(192,600_000);
const remote=new MemoryCache<string[]>(128,600_000);
const missed=new MemoryCache<boolean>(128,180_000);
onLyricsSaved(id=>{saved.delete(id);remote.delete(id);missed.delete(id);});
async function topics(sheet:Sheet){
  const page=await parseSheet(sheet);
  return lyricThemes(page.plain || page.lines.map(row=>row.content).join('\n'));
}
export function knownThemes(id:string,online:boolean){return saved.get(id)??(online?remote.get(id):undefined);}

export async function analyseThemes(seeds:CloudTrack[],candidates:CloudTrack[],online:boolean,signal:AbortSignal){
  const rows=[...seeds.slice(0,5),...candidates.slice(0,12)].filter(t=>!t.fromLikes && !knownThemes(t.url,online));
  const local=async()=>{
    while(rows.length && !signal.aborted){
      const t=rows.shift()!;
      const sheet=await cachedLyrics(t.url).catch(()=>null);
      if(sheet && !signal.aborted)saved.set(t.url,await topics(sheet).catch(()=>[]));
    }
  };
  await Promise.all([local(),local()]);
  if(!online || signal.aborted)return;
  const lookup=async(t:CloudTrack)=>{
    if(signal.aborted || knownThemes(t.url,true) || missed.get(t.url))return;
    const query=lyricsQuery({...t,id:t.url,cloud:t});
    if(!query)return;
    const sheet=await invoke<Sheet|null>('recommendation_lyrics',{query}).catch(()=>null);
    if(signal.aborted)return;
    if(sheet)remote.set(t.url,await topics(sheet).catch(()=>[]));
    else missed.set(t.url,true);
  };
  const missing=(tracks:CloudTrack[])=>tracks.filter(t=>!t.fromLikes && !t.url.startsWith('local:') && !knownThemes(t.url,true) && !missed.get(t.url));
  if(!seeds.some(t=>knownThemes(t.url,true)?.length))await Promise.all(missing(seeds).slice(0,2).map(lookup));
  if(seeds.some(t=>knownThemes(t.url,true)?.length))await Promise.all(missing(candidates).slice(0,2).map(lookup));
}
