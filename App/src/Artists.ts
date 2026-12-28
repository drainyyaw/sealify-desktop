import { invoke } from '@tauri-apps/api/core';
import { identity, matchRecording, normalize, playableSource, uniqueTracks } from './Catalog.ts';
import { MemoryCache } from './MemoryCache.ts';
import { artistSearch } from './SearchText.ts';
import { uploadCredit } from './UploadCredit.ts';
import type { CloudTrack, SearchHit } from './SoundCloud';
import type { Account } from './ArtistSounds';
import type { AlbumCard } from './AlbumSearch';
import type { SoundCloudAlbum } from './SoundCloudAlbums';

export type Artist = { name:string; id?:string; genre?:string; handle?:string; origin?:string; image?:string; namesake?:boolean };
export type Credit = Pick<CloudTrack,'title'|'artist'|'durationMs'|'isrc'|'upc'> & {id:string; number:number; disc:number; url?:string;page?:string;editionOnly?:boolean};
export type Release = {id:string; title:string; artwork?:string; page?:string; date:string; count:number; guest:boolean; tracks:Credit[];
  card?:AlbumCard;yandex?:AlbumCard;deezer?:AlbumCard;soundcloud?:SoundCloudAlbum;unconfirmed?:boolean};
export type Listing = {credit:Credit; track?:CloudTrack; release?:Release; display?:Credit};
export type Discography = {releases:Release[]; limited:boolean};
export type Feed = Account & {tracks:CloudTrack[]};
export type Recordings = {tracks:CloudTrack[]; avatar?:string; collection?:string; more:boolean};

const cache = new MemoryCache<Artist[]>(48, 300_000);
const pending = new Map<string,Promise<Artist[]>>();
const discs = new MemoryCache<Discography>(18, 600_000);
const pendingDiscs = new Map<string,Promise<Discography>>();
const feeds = new MemoryCache<Feed>(32, 180_000);
const pendingFeeds = new Map<string,Promise<Feed>>();

export async function artistDiscography(id:string) {
  const cached=discs.get(id);
  if (cached) return cached;
  const loading=pendingDiscs.get(id);
  if (loading) return loading;
  const job=invoke<Discography>('artist_releases',{id}).then(data=>{
    if (!data.limited && data.releases.length) discs.set(id,data);
    return data;
  }).finally(()=>pendingDiscs.delete(id));
  pendingDiscs.set(id,job);
  return job;
}

export async function artistFeed(artist:Artist, refresh=false) {
  const key=artistKey(artist);
  const cached=refresh ? undefined : feeds.get(key);
  if (cached) return cached;
  const pending=pendingFeeds.get(key);
  if (pending) return pending;
  const job=invoke<Feed>('artist_feed',{name:artist.name,handle:artist.handle ?? null}).then(data=>{
    const tracks=data.tracks.map((track):CloudTrack=>({...track,access:'rss',artistAvatar:data.avatar}));
    const feed={...data,tracks};
    if (tracks.length || data.userId) feeds.set(key,feed);
    return feed;
  }).finally(()=>pendingFeeds.delete(key));
  pendingFeeds.set(key,job);
  return job;
}

export async function findArtists(query:string) {
  const key = normalize(query);
  const known = cache.get(key);
  if (known) return known;
  const job = pending.get(key);
  if (job) return job;
  const load = invoke<Artist[]>('artist_search',{query}).then(rows => {
    if (!Array.isArray(rows)) return [];
    if (rows.length) cache.set(key,rows);
    return rows;
  }).finally(()=>pending.delete(key));
  pending.set(key,load);
  return load;
}

export function artistOf(track:CloudTrack):Artist {
  const credit=uploadCredit(track);
  if(credit?.reupload)return {name:credit.lead};
  const handle = track.url.match(/^https:\/\/soundcloud\.com\/([\w-]+)\//)?.[1];
  return {name:track.artist.trim(), handle, origin:track.url, image:track.artistAvatar || track.artwork};
}

export function artistKey(artist:Artist) {
  return artist.handle ? `sc:${artist.handle}` : artist.origin?.startsWith('https://hearthis.at/')
    ? `ht:${artist.origin.split('/')[3]}` : artist.id ? `id:${artist.id}` : `name:${normalize(artist.name)}`;
}

export function exactArtist(name:string, artists:Artist[]) {
  const matches = artists.filter(item=>normalize(item.name)===normalize(name));
  const exact = matches.filter(item=>item.name===name);
  return exact.length===1 ? exact[0] : matches.length===1 ? matches[0] : undefined;
}

export function artistCards(query:string, tracks:CloudTrack[], directory:Artist[], headings:SearchHit[]=[], albums:AlbumCard[]=[]) {
  const search=artistSearch(query);
  if (!search.key) return [];
  const cards=new Map<string,{artist:Artist;score:number;urls:Set<string>}>();
  const scores=new Map<string,number>();
  function score(value?:string) {
    if (!value) return 0;
    const known=scores.get(value);
    if (known!==undefined) return known;
    const result=search.score(value);
    scores.set(value,result);
    return result;
  }
  function offer(seed:Artist) {
    const relevance=Math.max(score(seed.name),score(seed.handle));
    if (!relevance) return;
    const key=artistKey(seed);
    let card=cards.get(key);
    if (!card || relevance>card.score) {
      const artist=seed.id ? seed : {...exactArtist(seed.name,directory),...seed};
      card={artist,score:relevance,urls:card?.urls ?? new Set()};
      cards.set(key,card);
    }
    if (seed.origin) card.urls.add(seed.origin);
    if (!card.artist.image && seed.image) card.artist={...card.artist,image:seed.image};
  }
  for (const track of tracks) {
    if (track.fromLikes) continue;
    const performer=artistOf(track);
    offer(performer);
    if(!performer.handle && !track.catalog && track.url.startsWith('https://soundcloud.com/')){
      const handle=track.url.split('/')[3];
      if(score(handle)>=120 || score(track.artist)>=120)offer({name:track.artist,handle,origin:track.url,image:track.artistAvatar});
    }
    if (track.credits && score(track.credits)>=120) offer({name:track.credits});
  }
  for (const hit of headings) {
    if (hit.artist?.trim() && /^[\w-]{1,128}$/.test(hit.handle) && hit.url.startsWith(`https://soundcloud.com/${hit.handle}/`)) {
      offer({name:hit.artist.trim(),handle:hit.handle,origin:hit.url});
    }
  }
  for (const album of albums) if (score(album.artist)>=120) offer({name:album.artist,image:album.artwork});
  for (const artist of directory) offer(artist);
  const sorted=[...cards.values()].sort((a,b)=>b.score-a.score || Number(!!b.artist.handle)-Number(!!a.artist.handle) ||
    b.urls.size-a.urls.size || Number(!!b.artist.id)-Number(!!a.artist.id));
  const ids=new Set<string>();
  const names = new Set<string>();
  const results:Artist[]=[];
  for (const {artist:item} of sorted) {
    const name=normalize(item.name);
    if (!item.handle && !item.origin?.startsWith('https://hearthis.at/') && (item.id ? ids.has(item.id) : names.has(name))) continue;
    results.push(names.has(name) ? {...item,namesake:true} : item);
    if (item.id) ids.add(item.id);
    names.add(name);
  }
  return results;
}

export function sameArtist(artist:Artist, track:CloudTrack) {
  const other=artistOf(track);
  if (artist.handle && other.handle) return artist.handle===other.handle;
  if (artist.origin?.startsWith('https://hearthis.at/') && other.origin?.startsWith('https://hearthis.at/')) {
    return artistKey(artist)===artistKey(other);
  }
  return normalize(other.name)===normalize(artist.name);
}

export function releaseType(release:Release) {
  if (release.guest) return 'Участие';
  if (release.soundcloud?.ep || / - EP$/i.test(release.title)) return 'EP';
  return release.count===1 || release.card?.single || release.soundcloud?.single || / - Single$/i.test(release.title) ? 'Сингл' : 'Альбом';
}
export const releaseName = (item:Release) => item.title.replace(/ - (?:EP|Single)$/i,'');
export function plural(n:number,one:string,few:string,many:string) {
  const last=n%10;
  return `${n} ${n%100>=11 && n%100<=14 ? many : last===1 ? one : last>=2 && last<=4 ? few : many}`;
}
export const trackCount=(n:number)=>plural(n,'трек','трека','треков');
export const releaseCount=(n:number)=>plural(n,'релиз','релиза','релизов');

export function recordings(tracks:CloudTrack[], releases:Release[], resolved:ReadonlyMap<string,CloudTrack> = new Map()) {
  const pool = uniqueTracks(tracks.filter(playableSource));
  const byUrl = new Map(pool.map(track=>[track.url,track]));
  const index = new Map<string,CloudTrack[]>();
  for (const track of pool) {
    const name = identity({...track,artist:track.credits || track.artist});
    const alternatives = index.get(name) ?? [];
    alternatives.push(track);
    index.set(name,alternatives);
  }
  const byRelease = new Map<string,Listing[]>();
  const matched = new Map<string,Listing>();
  const missing = new Map<string,Listing>();
  for (const release of releases) {
    const entries = release.tracks.map(credit => {
      const key=identity(credit);
      const options=index.get(key) ?? [];
      const track = credit.url ? byUrl.get(credit.url) : matchRecording(credit,options.filter(t=>t.access==='rss')) ??
        matchRecording(credit,options) ?? resolved.get(credit.id);
      const entry={credit,track,release};
      if (track) {
        if (!matched.has(track.url)) matched.set(track.url,entry);
      } else if (!credit.url) {
        const edition = `${key}:${Math.round((credit.durationMs ?? 0)/1000)}`;
        if (!missing.has(edition)) missing.set(edition,entry);
      }
      return entry;
    });
    byRelease.set(release.id,entries);
  }
  const playable = uniqueTracks([...pool,...[...matched.values()].flatMap(entry=>entry.track ?? [])]);
  const all:Listing[] = playable.map((track,i) => matched.get(track.url) ?? {
    track,credit:{...track,id:track.url,number:i+1,disc:1},
  });
  all.push(...missing.values());
  return {byRelease,all,playable};
}
