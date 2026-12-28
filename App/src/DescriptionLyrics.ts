import type { Sheet } from './Lyrics.ts';
import { descriptionStart, nonVocalLines, repeatLabel } from './LyricTiming.ts';
import { soundCloudDetails, soundCloudRequest, type TrackInfo } from './TrackInfo.ts';

export type DescriptionLyrics = {sheet:Sheet; automatic:boolean};

const link=/(?:https?:\/\/|www\.|(?:t\.me|vk\.com|instagr\.am|instagram\.com|soundcloud\.com|youtu\.be|youtube\.com|linktr\.ee|bandcamp\.com|discord\.gg)\/|\S+@\S+\.\S+)/iu;
const contacts=/^(?:[@#][\p{L}\p{N}_.-]+[\s,;|]*)+$/u;
const byline=/^(?:(?:prod(?:uced)?\.?|beat|mixed|mastered|cover|artwork|written|lyrics)\s+by|prod\.|прод\.)\s+\S/iu;
const credit=/^(?:prod(?:uced)?(?:\s+by)?|beat(?: by)?|mix(?:ed)?(?:\s*(?:&|and|\/)\s*master(?:ed)?)?(?: by)?|master(?:ed)?(?: by)?|written by|recorded (?:at|by)|artwork|cover art|credits?|сведение|мастеринг|обложка|музыка|автор текста|бит|прод|запись|тг|tg|insta(?:gram)?|telegram|spotify|booking|контакты|реклама|socials?|follow me|free download|out now|слушать на всех площадках|подписывайтесь)(?:\s*[:.：—–-]|\s+@|$|\s+by\s)/iu;
const list=/^(?:\d{1,2}:\d{2}(?::\d{2})?\s|\d{1,3}[.)]\s+|tracklist\b|треклист[\s:])/iu;
const stamp=/^\[(\d{1,3}):([0-5]\d)(?:\.(\d{1,3}))?\]\s*/;

export function extractDescription(raw?:string,preview=false,durationMs?:number):DescriptionLyrics|undefined {
  if(!raw || raw.length>65536 || raw.includes('\0')) return;
  const lines=raw.replace(/\r\n?/g,'\n').split('\n');
  if(lines.length>2000 || lines.some(line=>line.length>2048)) return;
  const unbracket=(s:string)=>s.replace(/^[\[({]\s*|\s*[\])}]$/g,'').trim();
  const start=descriptionStart(lines);
  const hints=lines.map(repeatLabel);
  const hidden=nonVocalLines(lines);
  const keepSections=hints.some(label=>label.count>1) || hints.filter(label=>label.chorus).length>1;
  const kept:string[]=[];
  let labelled=start>=0, split=false, gap=false, interrupted=false, numbered=0;
  let count=0, natural=0, long=0, tagged=0, previous=-1, badTime=false;
  const unique=new Set<string>();
  for(let i=start+1;i<lines.length;i++) {
    if(hidden.has(i)) continue;
    const line=lines[i].trim();
    const clean=line.replace(/[\u200b\ufeff]/g,'').trim();
    if(!clean) {gap=true;continue;}
    const tag=clean.match(stamp);
    const content=tag ? clean.slice(tag[0].length) : clean;
    const label=unbracket(content);
    const hint=hints[i];
    if(repeatLabel(label).section || hint.section || (hint.standalone && hint.count>1)) {
      if(keepSections && (hint.section || (hint.standalone && hint.count>1))) {
        if(gap && kept.length) kept.push('');
        kept.push(line);
      }
      labelled=true;
      gap=!keepSections;
      continue;
    }
    if(link.test(clean) || contacts.test(clean) || credit.test(label) || byline.test(label) || /^[©℗]|^[-–—=_*•]{3,}$/u.test(clean)) {
      if(count) interrupted=true;
      gap=true;
      continue;
    }
    if(list.test(clean) && ++numbered>=2) return;
    if(!/\p{L}/u.test(content) && !count) continue;
    if(tag) {
      const time=(Number(tag[1])*60+Number(tag[2]))*1000+Number((tag[3]??'').padEnd(3,'0'));
      if(time<=previous || (durationMs && time>=durationMs)) badTime=true;
      previous=time;
      tagged++;
    }
    if(interrupted) split=true;
    if(gap && count) kept.push('');
    gap=false;
    kept.push(line);
    count++;
    if(content.length>115) long++;
    const words=content.toLowerCase().match(/[\p{L}\p{N}]+/gu)??[];
    if(words.length>=2 && words.length<=20 && words.join('').length>=5) natural++;
    unique.add(words.join(' '));
  }
  if(count<(labelled || tagged===count ? 2:4) || unique.size<2 || natural<count*.6 || long*3>count) return;
  const text=kept.join('\n');
  const timed=tagged===count && !badTime;
  const strong=labelled || timed || (count>=8 && (kept.includes('') || unique.size<count || count>=12));
  const automatic=strong && !split && !numbered && !long && natural>=count*.75 && !preview &&
    (!tagged || timed) && !/(?:…|\.{3})$/.test(text);
  return {automatic,sheet:{source:'soundcloud',format:timed?'lrc':'plain',text,shiftMs:0,linesOnly:false}};
}

export async function descriptionLyrics(song:TrackInfo):Promise<DescriptionLyrics|undefined> {
  if(song.local!==undefined || song.cloud?.fromLikes || !song.cloud || song.id!==song.cloud.url) return;
  const request=soundCloudRequest(song);
  if(request?.kind!=='track') return;
  const details=await soundCloudDetails(request);
  if(!details || details.url!==song.id) return;
  return extractDescription(details.description,details.descriptionPreview,details.durationMs || song.durationMs);
}
