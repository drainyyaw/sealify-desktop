import type { Song } from './Session.svelte';
import type { Personal } from './Shelves.svelte';

const clean=(value?:string|null)=>value?.replace(/[\u0000-\u001f\u007f]+/g,' ').replace(/\s+/g,' ').trim() ?? '';
const canonical=(s:string)=>clean(s).normalize('NFKC').toLowerCase();
const shorten=(s:string,n=100)=>s.length<=n?s:s.slice(0,n-1).replace(/[\uD800-\uDBFF]$/,'').trimEnd()+'…';
function unique(values:(string|undefined)[]){
  const names=new Map<string,string>();
  for(const raw of values){
    const value=clean(raw),key=canonical(value);
    if(value&&!names.has(key))names.set(key,value);
  }
  return [...names.values()];
}

export function automaticTitle(songs:Song[],folder?:string|null,selectedNames?:Record<string,string>){
  const name=clean(folder);
  if(name)return shorten(name);
  if(!songs.length)return '';
  const titles=unique(songs.map(s=>{
    const selected=selectedNames?.[s.id.slice(6)];
    return selected && !s.fileInfo?.tagged && selected!==s.fileTitle ? selected : s.title;
  }));
  if(songs.length===1)return shorten(titles[0] || 'Моя музыка');
  const albums=unique(songs.map(s=>s.album || s.cloud?.albumTitle));
  if(albums.length===1 && songs.every(s=>clean(s.album || s.cloud?.albumTitle)))return shorten(albums[0]);
  const artists=unique(songs.map(s=>s.fileInfo?.channelOnly || s.artist===s.format ? undefined : s.artist));
  if(artists.length===1 && songs.every(s=>s.artist && s.artist!==s.format && !s.fileInfo?.channelOnly))return shorten(artists[0]);
  if(songs.every(s=>s.fileInfo?.soundtrack))return 'Саундтреки · '+shorten(artists[0] || titles[0] || 'Моя музыка',85);
  const names=artists.length>=2?artists:titles;
  return names.slice(0,2).map(s=>shorten(s,43)).join(' · ')+(names.length>2?' и другие':'') || 'Моя музыка';
}

export function playlistName(base:string,ids:string[],lists:Personal[]) {
  const taken=new Map<string,Personal[]>();
  for(const list of lists){
    const name=canonical(list.title);
    const items=taken.get(name)??[];
    items.push(list);taken.set(name,items);
  }
  for(let n=1;;n++){
    const suffix=n===1?'':` (${n})`;
    const title=shorten(base,100-suffix.length)+suffix;
    const matches=taken.get(canonical(title));
    if(!matches)return {title};
    const existing=matches.find(list=>list.tracks.length===ids.length && list.tracks.every((t,i)=>'local' in t && t.local===ids[i]));
    if(existing)return {title:existing.title,existing};
  }
}
