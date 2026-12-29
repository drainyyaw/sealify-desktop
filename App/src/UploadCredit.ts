import type { CloudTrack } from './SoundCloud';

type Upload = Pick<CloudTrack,'url'|'artist'|'title'|'credits'|'catalog'>;
const separator=/\s+[-−]\s+|[–—]/u;
const people=/\s*(?:,|;|\s(?:&|x|×|и|feat(?:uring)?\.?|ft\.?|фит\.?)\s)\s*/iu;
const version=/^(?:(?:super|ultra|extra)\s+)?(?:slowed|sped[ _-]?up|speed[ _-]?up|nightcore|reverb|bass boost|remix|edit|mix|live|demo|cover|instrumental|karaoke|remaster(?:ed)?|radio edit|original mix|official|prod(?:uced)?|feat|ft|version|single|ep|part|pt|vol|ремикс|кавер|минус|инструментал|замедлен[а-яё]*|ускорен[а-яё]*|версия|часть|прод)(?:$|[\s.:(+])/iu;
const key=(name:string)=>name.normalize('NFKC').toLowerCase().replace(/[^\p{L}\p{N}]/gu,'');
const lead=(name:string)=>name.split(people,1)[0].trim().replace(/^@/,'');

export function uploadCredit(track:Upload) {
  if(track.catalog || !track.url?.startsWith('https://soundcloud.com/') || !track.title)return;
  const pair=separator.exec(track.title.slice(0,100));
  if(!pair || pair.index>90)return;
  const handle=track.url.match(/^https:\/\/soundcloud\.com\/([\w-]+)\/[^/?#]+\/?$/)?.[1];
  if(!handle)return;
  const artist=track.title.slice(0,pair.index).trim();
  const title=track.title.slice(pair.index+pair[0].length).trim();
  const first=lead(artist), id=key(first);
  if(!id || !/\p{L}/u.test(first) || !/[\p{L}\p{N}]/u.test(title) ||
    /[\[\](){}|\\/:\r\n]/.test(artist) || /^(?:track|трек)\s*\d*$/iu.test(artist) ||
    version.test(artist) || version.test(title.replace(/[()[\]]/g,' ').trim()) ||
    /^(?:\d{4}|[^–—()[\]]{1,48}\s+(?:remix|edit|version|ремикс|версия))$/iu.test(title))return;

  const publisher=key(lead(track.artist)), account=key(handle);
  const credited=track.credits?.trim();
  const explicit=credited && key(lead(credited));
  if(/^@[\p{L}\p{M}\p{N}_.-]+$/u.test(artist) && id!==publisher && id!==account && id!==explicit) {
    if(credited && key(title.replace(/\s*[([][^)\]]+[)\]]\s*$/u,''))===key(credited)) {
      return {artist:credited,title:track.title,lead:lead(credited),reupload:explicit!==publisher && explicit!==account};
    }
    return;
  }
  if(explicit && explicit!==id && explicit!==publisher && explicit!==account)return;
  const reupload=id!==publisher && id!==account && key(artist)!==key(track.artist);
  const display=credited && explicit===id && people.test(credited) ? credited : artist;
  return {artist:display,title,lead:first,reupload};
}

export function displayCredit(track:CloudTrack,display?:Pick<CloudTrack,'title'|'artist'>) {
  return display && (display.title!==track.title || display.artist!==track.artist) ? display : uploadCredit(track) ?? track;
}

export function performers(track:CloudTrack) {
  return uploadCredit(track)?.artist || track.credits?.trim() || track.artist;
}

export function lookupArtist(item:{artist:string;title:string;cloud?:CloudTrack;credit?:{artist:string}}) {
  const parsed=item.cloud && uploadCredit(item.cloud);
  if(parsed && parsed.title===item.title && parsed.artist===item.artist)return parsed.artist;
  return item.credit?.artist || item.cloud?.credits || item.artist;
}

export function artistLabel(name:string,source?:string|CloudTrack) {
  if(!name || name.includes('💩'))return name;
  if(/nefudrr/i.test(name)){
    const marked=name.replace(/(^\s*|[,;]\s*|\s+(?:&|x|×|и|feat(?:uring)?\.?|ft\.?|фит\.?)\s+)(@?nefudrr)(?=\s*(?:$|[,;])|\s+(?:&|x|×|и|feat(?:uring)?\.?|ft\.?|фит\.?)\s+)/giu,'$1$2 💩');
    if(marked!==name)return marked;
  }
  const badge=typeof source==='string' ? /^@?nefudrr$/i.test(source) :
    source && /^https:\/\/soundcloud\.com\/nefudrr\//i.test(source.url) && !uploadCredit(source)?.reupload && name===source.artist;
  return badge ? `${name} 💩` : name;
}
