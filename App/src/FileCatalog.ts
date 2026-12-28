import { invoke } from '@tauri-apps/api/core';
import { identity, nextSearchId, normalize, sourceOf } from './Catalog.ts';
import { searchText } from './SearchText.ts';
import { queuePlayer } from './ServicePlayers.ts';
import { matchingCredit } from './ReleaseSources.ts';
import { catalogTerms, describeFile, type FileInfo } from './FileMetadata.ts';
import type { Song } from './Session.svelte';
import type { CloudTrack } from './SoundCloud';

type Seed={file:FileInfo;durationMs?:number;artist?:string;query:string};
type Group={tracks:CloudTrack[];related:boolean};
export type Suggestion={track:CloudTrack;reason:string;exact:boolean};

export function catalogSeed(song:Song):Seed|undefined {
  let file=song.fileInfo;
  let terms=file?catalogTerms(file):[];
  const row=song.cloud;
  if(!terms.length && row && !row.fromFilename && !row.fromLikes && row.url.startsWith('https://')){
    file=describeFile({tags:{title:row.title,artist:row.artist,album:row.albumTitle,isrc:row.isrc,source:row.url},bytes:0,hasCover:false},'');
    terms=catalogTerms(file);
  }
  if(!file)return;
  if(!terms.length)return;
  return {file,durationMs:song.durationMs,artist:terms.includes(file.artist??'')?file.artist:undefined,query:terms[0]};
}

const key=(t:CloudTrack)=>identity(t).replace(/\s+/g,' ');
const albumKey=(s:string)=>searchText(s).replace(/\b(?:original|game|ost|soundtrack)\b/g,'').trim();

export function catalogPicks(seed:Seed,groups:Group[],exclude:CloudTrack[]=[]):Suggestion[] {
  const {artist,file,durationMs}=seed;
  const wanted={artist:artist||'',title:file.title,durationMs,isrc:file.tags.isrc || undefined};
  const album=albumKey(file.soundtrack || file.album || '');
  const urls=new Set(exclude.map(t=>t.url));
  const ids=new Set(exclude.map(key));
  const codes=new Set(exclude.map(t=>t.isrc?.toUpperCase()).filter(Boolean));
  const exact:Suggestion[]=[],similar:Suggestion[]=[],other:Suggestion[]=[];
  for(const group of groups){
    const rows=group.tracks.filter(t=>t.url!==file.origin?.url && !!queuePlayer(t));
    const match=artist && durationMs && !group.related && matchingCredit(wanted,'',rows);
    for(const track of rows){
      if(urls.has(track.url))continue;
      urls.add(track.url);
      if(track===match){exact.push({track,reason:'Совпадают название, исполнитель и длительность',exact:true});continue;}
      if(ids.has(key(track)) || track.isrc && codes.has(track.isrc.toUpperCase()) ||
        searchText(track.title)===searchText(file.title) || (track.durationMs??0)<30000)continue;
      const sameArtist=artist && normalize(track.artist)===normalize(artist);
      const release=albumKey(track.albumTitle || '');
      const sameAlbum=album && release===album && (sameArtist || file.soundtrack);
      if(!sameArtist && !sameAlbum && !group.related)continue;
      ids.add(key(track));
      if(track.isrc)codes.add(track.isrc.toUpperCase());
      const reason=sameAlbum?`Из релиза «${track.albumTitle}»`:sameArtist?'Тот же исполнитель':`Похожий исполнитель по данным Deezer · ${artist}`;
      (group.related?other:similar).push({track,reason,exact:false});
    }
  }
  const picks:Suggestion[]=[];
  const artists=new Map<string,number>();
  other.sort((a,b)=>a.track.artist.localeCompare(b.track.artist));
  for(let i=0;i<6;i++){
    if(similar[i])picks.push(similar[i]);
    const next=other.findIndex(t=>(artists.get(t.track.artist)??0)<=Math.floor(i/3));
    if(next>=0){const [row]=other.splice(next,1);artists.set(row.track.artist,(artists.get(row.track.artist)??0)+1);picks.push(row);}
  }
  return [...exact,...picks];
}

export async function searchCatalog(seed:Seed,signal:AbortSignal,exclude:CloudTrack[]) {
  signal.throwIfAborted();
  async function search(source:'deezer'|'apple',query:string,related=false):Promise<Group>{
    const requestId=nextSearchId();
    const cancel=()=>void invoke('cancel_catalog',{requestId}).catch(()=>{});
    signal.addEventListener('abort',cancel,{once:true});
    try{
      const rows=await invoke<CloudTrack[]>('catalog_search',{requestId,source,query,relatedArtist:related});
      return {tracks:rows.filter(t=>sourceOf(t)===source),related};
    }finally{signal.removeEventListener('abort',cancel);}
  }
  const requests=[search('apple',seed.query),search('deezer',seed.artist || seed.query)];
  if(seed.artist)requests.push(search('deezer',seed.artist,true));
  const results=await Promise.allSettled(requests);
  signal.throwIfAborted();
  const groups=results.flatMap(r=>r.status==='fulfilled'?[r.value]:[]);
  if(!groups.length)throw new Error('Нет ответа от каталогов.');
  return catalogPicks(seed,groups,exclude);
}
