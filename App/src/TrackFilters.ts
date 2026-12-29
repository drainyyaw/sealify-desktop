import { services, sourceOf, type Service } from './Catalog.ts';
import type { Listing } from './Artists';
import { atTitleSearch, searchText, songSearch } from './SearchText.ts';
import { displayCredit,uploadCredit } from './UploadCredit.ts';
import { metricsFor,rankPopularity,type Metric,type PopularityRow,type PopularitySource,type PopularityView } from './Popularity.ts';
import type { PlaybackList, Session, Song } from './Session.svelte';
import type { CloudTrack } from './SoundCloud';

const {all,...sources}=services;
export const platforms={local:'На компьютере',...sources};
type Platform=Exclude<Service,'all'>|'local';
export const formats=['MP3','FLAC','WAV','OGG','M4A'];
export type FilterSong=Song & {platform?:Platform;genre?:string;bpm?:number;chart?:Metric[];publication?:CloudTrack};
export type Track=FilterSong|CloudTrack;
type Player=Pick<Session,'offline'|'liked'|'counts'|'audioOverride'|'copySources'|'current'|'playingSource'|'canPlay'|'songById'|'addedAt'>;

export const sortFields={
  title:'Название',artist:'Исполнитель',album:'Альбом',duration:'Длительность',
  popularity:'Популярность',added:'Дата добавления',plays:'Мои прослушивания',last:'Последнее прослушивание',bpm:'Темп (BPM)',
};
export type SortField=keyof typeof sortFields;
export type TrackOrder={field:SortField;descending:boolean;source?:PopularitySource};
export function initialOrder(field:SortField):TrackOrder{
  return {field,descending:field==='popularity'||field==='plays'||field==='last'||field==='added'};
}

export function emptyFilters(){
  return {query:'',title:'',artist:'',album:'',genre:'',platform:'',audio:'',file:'',format:'',favorite:'',duration:'',availability:'',
    fromTime:'',toTime:'',order:undefined as TrackOrder|undefined,
    minPlays:undefined as number|undefined,maxPlays:undefined as number|undefined};
}
export type Filters=ReturnType<typeof emptyFilters>;

export function filterCount({order,fromTime,toTime,...criteria}:Filters){
  return Object.values(criteria).filter(value=>typeof value==='string'?value.trim():value!=null).length;
}

function seconds(value:string){
  const text=value.trim();
  if(!text)return;
  const parts=/^(\d{1,4})(?::([0-5]\d))?$/.exec(text);
  return parts ? Number(parts[1])*60+Number(parts[2]??0) : NaN;
}

export function invalidDuration({duration,fromTime,toTime}:Filters){
  if(duration!=='range')return false;
  const min=seconds(fromTime),max=seconds(toTime);
  return Number.isNaN(min)||Number.isNaN(max)||(min!=null&&max!=null&&min>max);
}

export function invalidPlays({minPlays,maxPlays}:Filters){
  return [minPlays,maxPlays].some(n=>n!=null&&(!Number.isSafeInteger(n)||n<0)) ||
    minPlays!=null && maxPlays!=null && minPlays>maxPlays;
}

export const trackId=(track:Track)=>'url' in track ? track.url : track.id;

const alphabet=new Intl.Collator('ru',{numeric:true,sensitivity:'base'});
type SortValue=string|number|undefined;
function sortValue(item:Track,field:SortField,player:Player):SortValue {
  const song='url' in item ? undefined : item;
  const cloud='url' in item ? item : item.cloud;
  const id=trackId(item);
  switch(field){
    case 'title':case 'artist':{
      if(field==='artist' && song?.local!==undefined && song.artist===song.format && !song.fileInfo?.artist)return;
      const label='url' in item ? displayCredit(item) : item;
      return label[field]?.trim() || undefined;
    }
    case 'album':return (song?.album || cloud?.albumTitle || song?.fileInfo?.album)?.trim() || undefined;
    case 'duration':{
      const ms=item.durationMs || cloud?.durationMs;
      return ms && Number.isFinite(ms) && ms>0 ? ms : undefined;
    }
    case 'added':return song?.addedMs || player.addedAt(id);
    case 'plays':return player.counts.ready ? player.counts.get(id)?.count ?? 0 : undefined;
    case 'last':{
      const entry=player.counts.ready && player.counts.get(id);
      return entry ? entry.last ?? entry.recent?.at(-1) : undefined;
    }
    case 'bpm':{
      const bpm=song?.bpm || cloud?.bpm || Number((song?.fileInfo ?? player.songById(id)?.fileInfo)?.tags?.bpm);
      return Number.isFinite(bpm)&&bpm>0 ? bpm : undefined;
    }
  }
}

function compare(a:SortValue,b:SortValue,descending:boolean){
  // Missing metadata stays at the bottom in both directions. Ties keep the source order.
  if(a===undefined || b===undefined)return Number(a===undefined)-Number(b===undefined);
  const diff=typeof a==='number' && typeof b==='number' ? a-b : alphabet.compare(String(a),String(b));
  return descending?-diff:diff;
}

type TrackView<T>={items:T[];indices?:number[];filtered:boolean;popularity?:PopularityView};
export function trackView<T>(items:T[],filters:Filters|undefined,player:Player,describe:(item:T)=>Track,scope:'library'|'playlist'='library'):TrackView<T>{
  const match=filters && trackMatcher(filters,player,scope);
  const order=filters?.order;
  if(!match&&!order)return {items,filtered:false};
  const metrics=order?.field==='popularity' ? new Map<string,PopularityRow>() : undefined;
  const rows:{index:number;id?:string;value:SortValue}[]=[];
  for(let i=0;i<items.length;i++){
    const track=describe(items[i]);
    if(match&&!match(track))continue;
    if(metrics){
      const id=trackId(track);
      metrics.set(id,{metrics:metricsFor(track)});
      rows.push({index:i,id,value:undefined});
    }else rows.push({index:i,value:order && sortValue(track,order.field,player)});
  }
  const popularity=metrics && rankPopularity(metrics,order?.source);
  if(popularity)for(const row of rows)row.value=popularity.byId.get(row.id!)?.score;
  if(order)rows.sort((a,b)=>compare(a.value,b.value,order.descending));
  return {items:rows.map(row=>items[row.index]),indices:rows.map(row=>row.index),filtered:!!match,...(popularity && {popularity})};
}

export function orderedTracks<T extends Track>(items:T[],order:TrackOrder|undefined,player:Player){
  return trackView(items,order && {...emptyFilters(),order},player,t=>t);
}

export function sortTracks<T extends Track>(items:T[],order:TrackOrder|undefined,player:Player){
  return orderedTracks(items,order,player).items;
}

export function listingTrack(row:Listing,fallback?:Platform,chart?:Metric[]):FilterSong{
  const {track,release,display}=row;
  const credit=display ?? row.credit;
  const label=track ? displayCredit(track,display) : credit;
  return {id:track?.url ?? credit.page ?? credit.id,title:label.title,artist:label.artist,cloud:track,
    album:release?.title ?? track?.albumTitle,durationMs:display?.durationMs || track?.durationMs || credit.durationMs,
    chart,platform:track ? sourceOf(track) : fallback};
}

function field(term:string){
  const key=searchText(term);
  const words=key.split(' ');
  return (value:string)=>{
    if(!key)return value.includes(term.trim());
    const text=searchText(value);
    return words.every(word=>text.includes(word));
  };
}

function durationMatches(duration:string,ms?:number){
  if(!ms)return duration==='unknown';
  const minutes=ms/60000;
  return duration===(minutes<2?'short':minutes<4?'medium':minutes<7?'long':'extended');
}

export function trackMatcher(filters:Filters,player:Player,scope:'library'|'playlist'='library'){
  if(!filterCount(filters))return;
  if(invalidPlays(filters)||invalidDuration(filters))return ()=>false;
  const {query,title,artist,album,genre,platform,audio,file,format,favorite,availability,duration,minPlays,maxPlays}=filters;
  const from=seconds(filters.fromTime),to=seconds(filters.toTime);
  const search=query.trim()?songSearch(query):undefined;
  // A number in a song title should not match another song's service ID.
  const playlistLink=scope==='playlist' && /^(?:https?:\/\/|[\w.-]+\.\w+\/)\S+$/i.test(query.trim()) ? query.trim().replace(/^https?:\/\//i,'') : undefined;
  const searchUrls=scope!=='playlist';
  const literal=atTitleSearch(title);
  const name=title.trim() && !literal ? field(title):undefined;
  const by=artist.trim()?field(artist):undefined;
  const release=album.trim()?field(album):undefined;
  const style=genre.trim()?field(genre):undefined;
  const liked=favorite && new Set(player.liked);
  const copies=(file||format) && new Set(player.offline);
  return (item:Track)=>{
    const song='url' in item ? undefined : item;
    const track='url' in item ? item : item.cloud;
    const id=trackId(item);
    const local=song?.local!==undefined;
    const provider=local?'local':song?.platform ?? (track && sourceOf(track));
    if(platform && platform!==provider && platform!==song?.fileInfo?.origin?.provider && !song?.fileMatch?.tracks.some(t=>sourceOf(t)===platform))return false;
    if(liked && liked.has(id)!==(favorite==='yes'))return false;
    if(availability && (local || !!track && player.canPlay(track))!==(availability==='playable'))return false;
    if(duration==='range'){
      const ms=item.durationMs || track?.durationMs;
      if(from!=null||to!=null){
        if(!ms)return false;
        const length=Math.floor(ms/1000);
        if(from!=null&&length<from || to!=null&&length>to)return false;
      }
    }else if(duration && !durationMatches(duration,item.durationMs || track?.durationMs))return false;
    if(style && !style([song?.genre,track?.genre,(song?.fileInfo ?? player.songById(id)?.fileInfo)?.genre].join(' ')))return false;
    if(minPlays!=null||maxPlays!=null){
      if(!player.counts.ready)return false;
      const count=player.counts.get(id)?.count ?? 0;
      if(minPlays!=null && count<minPlays || maxPlays!=null && count>maxPlays)return false;
    }
    if(copies){
      const offline=local || copies.has(id);
      if(file==='local'&&!local || file==='saved'&&(!offline||local) || file==='offline'&&!offline || file==='online'&&offline)return false;
      if(format && (!offline || (song?.format ?? player.songById(id)?.format ?? 'unknown')!==format))return false;
    }
    const selected=(audio||search) && track && !track.fromLikes ? player.audioOverride(id) : undefined;
    const source=(audio||search) && track ? selected ?? (id===player.current?.id ? player.playingSource : undefined)
      ?? player.copySources.get(id) ?? track.editionFile : undefined;
    const sound=source?sourceOf(source):track?sourceOf(track):local?'local':undefined;
    if(audio==='manual' ? !selected : audio==='other' ? !source || source.url===id : audio && audio!==sound)return false;
    if(literal && !literal.score(item))return false;
    if(!name&&!by&&!release&&!search)return true;
    const label=track && (name||by) ? uploadCredit(track) : undefined;
    if(name && !name(song?.title ?? label?.title ?? item.title))return false;
    const info=song?.fileInfo;
    if(by && !by([info?.channelOnly&&!song?.fileMatch?.tracks.length?undefined:song?.artist,info?.artist,info?.composer,label?.artist,track?.artist,track?.credits].join(' ')))return false;
    const record=song?.album || track?.albumTitle || info?.album || '';
    if(release && !release([record,info?.album,info?.soundtrack].join(' ')))return false;
    if(!search)return true;
    if(playlistLink)return [track,source,...(song?.fileMatch?.tracks ?? [])].some(t=>t?.url.includes(playlistLink));
    const ext=song?.format ?? (track && player.songById(id)?.format);
    const extra=[record,info?.keywords,song?.fileMatch?.tracks.map(t=>searchUrls?`${services[sourceOf(t)]} ${t.url}`:services[sourceOf(t)]).join(' '),ext,provider && platforms[provider],sound && sound!==provider && platforms[sound],
      track?.genre,track?.tags,track?.isrc,track?.upc,searchUrls && track?.url,source?.title,source?.artist,searchUrls && source?.url,
      song && track && song.title!==track.title && song.title,song && track && song.artist!==track.artist && song.artist];
    return search.inLibrary(track ?? item,extra.filter(Boolean).join(' '));
  };
}

export type Links={before:(index:number)=>number;target:(index:number)=>string|undefined};
export function projectTracks<T>(items:T[],match?: (item:T)=>boolean,links?:Links,ids?:ReadonlySet<string>){
  if(!match)return {items,links};
  const indices:number[]=[];
  const shown=items.filter((item,i)=>{
    if(!match(item))return false;
    indices.push(i);return true;
  });
  if(!links || !ids)return {items:shown,indices};
  const target=(i:number)=>{
    const to=links.target(indices[i]);
    return to && ids.has(to) ? to : undefined;
  };
  const prefix=[0];
  for(let i=0;i<shown.length;i++)prefix.push(prefix[i]+Number(!!target(i)));
  return {items:shown,indices,links:{target,before:(i:number)=>prefix[i]}};
}

export const trackSelection=Symbol('track selection');
export type TrackSelection={
  readonly ids?:ReadonlySet<string>;readonly sorted:boolean;readonly playback?:PlaybackList;
  registerReveal?:(reveal:(id:string)=>void)=>()=>void;
};

// The source may contain queue IDs or already be rearranged by saved Flow pairs.
// Keep its indices for reveal() without sorting the same tracks a second time.
export function orderedProjection<T>(source:T[],keyOf:(item:T)=>string|T,ids:ReadonlySet<string>){
  const positions=new Map<string,number>();
  source.forEach((item,i)=>positions.set(String(keyOf(item)),i));
  const indices:number[]=[];
  for(const id of ids){
    const index=positions.get(id);
    if(index!==undefined)indices.push(index);
  }
  return {items:indices.map(i=>source[i]),indices,links:undefined};
}
