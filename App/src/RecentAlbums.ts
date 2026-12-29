import type { Song } from './Session.svelte';

export type RecentAlbum = {
  key:string;
  title:string;
  artist:string;
  artwork?:string;
  songs:Song[];
};

const clean=(text?:string|null)=>text?.trim().replace(/\s+/g,' ') || '';
const normalize=(text:string)=>text.normalize('NFC').toLowerCase();

// The history is newest first. A release can have several track artists.
export function recentAlbums(history:readonly Song[]) {
  const albums=new Map<string,RecentAlbum>();
  for(const song of history){
    const title=clean(song.album)||clean(song.cloud?.albumTitle)||clean(song.fileInfo?.album);
    if(!title)continue;
    const artist=clean(song.fileInfo?.tags.albumArtist)||clean(song.artist===song.format?'':song.artist);
    const upc=clean(song.cloud?.upc);
    const key=upc ? `upc:${upc}` : JSON.stringify([normalize(title),normalize(artist)]);
    let album=albums.get(key);
    if(!album){
      album={key,title,artist,songs:[]};
      albums.set(key,album);
    }
    album.artwork ||= song.artwork || song.embeddedArtwork;
    album.songs.push(song);
  }
  return [...albums.values()];
}
