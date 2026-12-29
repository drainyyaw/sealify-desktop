import { releaseName, type Artist, type Release } from './Artists.ts';
import { catalogPage, musicService, type MusicPage } from './Catalog.ts';
import type { AlbumCard } from './AlbumSearch.ts';
import type { AlbumTab, Edition } from './Editions.ts';

export type AlbumRef=Omit<AlbumCard,'provider'>;

export function albumKey(page:string) {
  // Apple localizes the slug and storefront, but keeps the collection ID.
  if(musicService(page)==='apple')return `apple:${page.split('/').at(-1)}`;
  if(page.startsWith('https://archive.org/'))return `archive:${page.split('/')[4]}`;
  return page;
}

export function albumRef({page,artist,title,date,count,artwork,single}:AlbumRef):AlbumRef {
  return {page,artist,title,date:date || '',count,artwork:artwork?.startsWith('https://')?artwork:undefined,single};
}

export function publicationAlbum(page:string|undefined,data:MusicPage) {
  if(!page || !data.collection || catalogPage(page)!==page || data.provider!==musicService(page))return;
  const album=['apple','yandex','deezer','audiomack'].includes(data.provider) && page.includes('/album/') && !page.includes('?') && !page.includes('/track/');
  if(!album && !page.startsWith('https://music.youtube.com/playlist?list=OLAK5uy_'))return;
  const first=data.tracks[0];
  return albumRef({page,title:data.title,artist:data.artist || first?.artist || '',date:data.date || '',
    count:data.total ?? data.tracks.length,artwork:data.artwork || first?.artwork});
}

export function releaseAlbum(release:Release,artist:Artist,source:AlbumTab='all',edition?:Edition) {
  const set=release.soundcloud;
  if(set && source==='soundcloud')return albumRef({...set,count:set.total});
  if((source==='yandex'||source==='deezer') && release[source])return albumRef(release[source]);
  if(edition && source===edition.provider && source!=='archive') {
    const selected=publicationAlbum(edition.page,{...edition,provider:source,collection:true});
    if(selected)return selected;
  }
  if(release.card)return albumRef(release.card);
  if(set?.page===release.id)return albumRef({...set,count:set.total});
  const page=release.id.startsWith('archive:') ? artist.origin : release.page || `apple:${release.id}`;
  if(!page)return;
  return albumRef({page,title:releaseName(release),artist:artist.name,date:release.date,count:release.count,artwork:release.artwork});
}

export function albumProvider(page:string) {
  if(page.startsWith('apple:'))return 'apple';
  if(page.startsWith('https://archive.org/'))return 'archive';
  if(page.startsWith('https://soundcloud.com/'))return 'soundcloud';
  return musicService(page);
}
