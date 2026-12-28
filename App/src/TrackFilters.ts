import { services, sourceOf, type Service } from './Catalog.ts';
import type { Listing } from './Artists';
import { atTitleSearch, searchText, songSearch } from './SearchText.ts';
import { uploadCredit } from './UploadCredit.ts';
import type { Session, Song } from './Session.svelte';
import type { CloudTrack } from './SoundCloud';

const {all,...sources}=services;
export const platforms={local:'На компьютере',...sources};
type Platform=Exclude<Service,'all'>|'local';
export const formats=['MP3','FLAC','WAV','OGG','M4A'];
export type FilterSong=Song & {platform?:Platform};
export type Track=FilterSong|CloudTrack;
type Player=Pick<Session,'offline'|'liked'|'counts'|'audioOverride'|'copySources'|'current'|'playingSource'|'canPlay'|'songById'>;

export function emptyFilters(){
  return {query:'',title:'',artist:'',album:'',platform:'',audio:'',file:'',format:'',favorite:'',duration:'',availability:'',
    minPlays:undefined as number|undefined,maxPlays:undefined as number|undefined};
}
export type Filters=ReturnType<typeof emptyFilters>;

export function filterCount(filters:Filters){
  return Object.values(filters).filter(value=>typeof value==='string'?value.trim():value!=null).length;
}

export function invalidPlays({minPlays,maxPlays}:Filters){
  return [minPlays,maxPlays].some(n=>n!=null&&(!Number.isSafeInteger(n)||n<0)) ||
    minPlays!=null && maxPlays!=null && minPlays>maxPlays;
}

export const trackId=(track:Track)=>'url' in track ? track.url : track.id;

export function listingTrack(row:Listing,fallback?:Platform):FilterSong{
  const {track,release}=row;
  const label=row.display ?? row.credit;
  return {id:track?.url ?? label.page ?? label.id,title:label.title,artist:label.artist,cloud:track,
    album:release?.title ?? track?.albumTitle,durationMs:label.durationMs ?? track?.durationMs,
    platform:track ? sourceOf(track) : fallback};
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

export function trackMatcher(filters:Filters,player:Player){
  if(!filterCount(filters))return;
  if(invalidPlays(filters))return ()=>false;
  const {query,title,artist,album,platform,audio,file,format,favorite,availability,duration,minPlays,maxPlays}=filters;
  const search=query.trim()?songSearch(query):undefined;
  const literal=atTitleSearch(title);
  const name=title.trim() && !literal ? field(title):undefined;
  const by=artist.trim()?field(artist):undefined;
  const release=album.trim()?field(album):undefined;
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
    if(duration && !durationMatches(duration,item.durationMs ?? track?.durationMs))return false;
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
    const ext=song?.format ?? (track && player.songById(id)?.format);
    const extra=[record,info?.keywords,song?.fileMatch?.tracks.map(t=>`${services[sourceOf(t)]} ${t.url}`).join(' '),ext,provider && platforms[provider],sound && sound!==provider && platforms[sound],
      track?.genre,track?.tags,track?.isrc,track?.upc,track?.url,source?.title,source?.artist,source?.url,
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
export type TrackSelection={readonly ids?:ReadonlySet<string>};
