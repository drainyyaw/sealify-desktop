import { identity,sourceOf } from './Catalog.ts';
import type { Listing } from './Artists';
import type { CloudTrack } from './SoundCloud';
import type { Track } from './TrackFilters';

export const chartSources=['soundcloud','apple','yandex','deezer'] as const;
export type ChartSource=typeof chartSources[number];
export const popularitySources=[...chartSources,'youtube','spotify','audius','hearthis'] as const;
export type PopularitySource=typeof popularitySources[number];
export type TopTrack={url:string;position:number;title:string;durationMs?:number;isrc?:string;plays?:number};
export type Charts=Partial<Record<ChartSource,TopTrack[]>>;
export type Metric={source:PopularitySource;kind:'top'|'plays'|'views'|'index';value:number;plays?:number};
export type PopularityRow={metrics:Metric[];score?:number};
export type PopularityView={sources:PopularitySource[];byId:Map<string,PopularityRow>;count:number;selected?:PopularitySource};
export const popularityContext=Symbol('track popularity');
export type PopularityContext={readonly view?:PopularityView};

function songId(source:ChartSource,url?:string){
  if(!url)return;
  switch(source){
    case 'soundcloud':return url.startsWith('https://soundcloud.com/') ? url : undefined;
    case 'apple':return url.startsWith('https://music.apple.com/') ? /(?:\?i=|\/song\/[^/]+\/)(\d+)$/.exec(url)?.[1] : undefined;
    case 'yandex':return url.startsWith('https://music.yandex.ru/') ? /\/track\/(\d+)$/.exec(url)?.[1] : undefined;
    case 'deezer':return /^https:\/\/www\.deezer\.com\/track\/(\d+)$/.exec(url)?.[1];
  }
}

const titleKey=(title:string)=>identity({title,artist:''}).split('\n')[0];

// Only run inside one resolved artist profile. Alternate namesakes get separate lists.
export function chartMetrics(rows:Listing[],charts:Charts){
  const result=new Map<Listing,Metric[]>();
  for(const source of chartSources){
    const chart=charts[source];
    if(!chart?.length)continue;
    const titles=new Map<string,Listing[]>();
    const ids=new Map<string,Listing[]>();
    const codes=new Map<string,Listing[]>();
    function add(map:Map<string,Listing[]>,key:string|undefined,row:Listing){
      if(!key)return;
      const group=map.get(key);
      if(!group)map.set(key,[row]);else if(group.at(-1)!==row)group.push(row);
    }
    for(const row of rows){
      for(const credit of [row.credit,row.display,row.track]){
        if(!credit)continue;
        add(ids,songId(source,credit.url),row);
        if('page' in credit)add(ids,songId(source,credit.page),row);
        add(codes,credit.isrc,row);
        add(titles,titleKey(credit.title),row);
      }
    }
    for(const top of chart){
      if(!Number.isSafeInteger(top.position)||top.position<1||!top.title)continue;
      let hits=ids.get(songId(source,top.url) ?? '') ?? codes.get(top.isrc ?? '');
      if(!hits && top.durationMs){
        const nearby=titles.get(titleKey(top.title))?.filter(({credit,display,track})=>{
          const ms=display?.durationMs ?? credit.durationMs ?? track?.durationMs;
          const code=display?.isrc ?? credit.isrc ?? track?.isrc;
          return ms && Math.abs(ms-top.durationMs!)<=1800 && (!code || !top.isrc || code===top.isrc);
        });
        if(nearby?.length===1)hits=nearby;
      }
      for(const row of hits ?? []){
        const metrics=result.get(row) ?? [];
        if(!metrics.some(m=>m.source===source))metrics.push({source,kind:'top',value:top.position,
          ...(source==='soundcloud' && top.plays!=null && Number.isSafeInteger(top.plays) && top.plays>=0 && {plays:top.plays})});
        result.set(row,metrics);
      }
    }
  }
  return result;
}

function reading(track:CloudTrack):Metric|undefined {
  const provider=sourceOf(track);
  const source=provider==='ytmusic' ? 'youtube' : provider;
  if(source==='deezer'||source==='spotify'){
    const value=track.popularity;
    if(value!=null && Number.isSafeInteger(value) && value>=0 && (source!=='spotify'||value<=100))return {source,kind:'index',value};
  }
  if(source==='soundcloud'||source==='audius'||source==='hearthis'||source==='youtube'){
    const value=track.plays;
    if(value!=null && Number.isSafeInteger(value) && value>=0)return {source,kind:source==='youtube'?'views':'plays',value};
  }
}

export function metricsFor(item:Track){
  const song='url' in item ? undefined : item;
  const cloud='url' in item ? item : item.cloud;
  const metrics=song?.chart?.slice() ?? [];
  function add(t?:CloudTrack){
    if(!t)return;
    const metric=reading(t);
    if(metric && !metrics.some(m=>m.source===metric.source))metrics.push(metric);
  }
  add(song?.publication);
  add(cloud);
  add(cloud?.editionFile);
  cloud?.copies?.forEach(add);
  song?.fileMatch?.tracks.forEach(add);
  return metrics;
}

// Each platform contributes once. Combine positions, never raw plays with chart numbers.
export function rankPopularity(byId:Map<string,PopularityRow>,selected?:PopularitySource):PopularityView {
  const sources:PopularitySource[]=[];
  for(const source of popularitySources){
    const values:{row:PopularityRow;metric:Metric}[]=[];
    for(const row of byId.values()){
      const metric=row.metrics.find(m=>m.source===source);
      if(metric)values.push({row,metric});
    }
    if(!values.length)continue;
    sources.push(source);
    if(selected && selected!==source)continue;
    const counters=values.filter(v=>v.metric.kind!=='top').sort((a,b)=>b.metric.value-a.metric.value);
    const lastTop=values.reduce((last,{metric})=>metric.kind==='top'?Math.max(last,metric.value):last,0);
    let rank=0;
    counters.forEach(({row,metric},i)=>{
      if(metric.value!==counters[i-1]?.metric.value)rank=i+1;
      row.score=(row.score ?? 0)+(metric.value===0 ? 0 : 1/(10+lastTop+rank));
    });
    for(const {row,metric} of values){
      if(metric.kind==='top')row.score=(row.score ?? 0)+1/(10+metric.value);
    }
  }
  let count=0;
  for(const row of byId.values())if(row.score!=null)count++;
  return {sources,byId,count,selected};
}
