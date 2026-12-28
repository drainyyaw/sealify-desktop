import { invoke } from '@tauri-apps/api/core';
import { Lrc, Runner, type Lyric } from 'lrc-kit';
import type { Song } from './Session.svelte';
import type { CloudTrack } from './SoundCloud';
import { identity, normalize } from './Catalog.ts';
import { uploadCredit } from './UploadCredit.ts';
import { headingLines, lyricText, speakerLines, sungText, validOrder, validStarts, type LyricOrder } from './LyricTiming.ts';

export type Sheet={
  source:'lrclib'|'lyrica'|'amll'|'ovh'|'genius'|'soundcloud'|'paste'|'file';
  origin?:string; manual?:boolean; checkedAt?:number; geniusCheckedAt?:number;
  format:'lrc'|'lyricsfile'|'ttml'|'plain'|'instrumental';
  text:string; fallback?:string; shiftMs:number; linesOnly:boolean; marks?:number[]; order?:LyricOrder; skipped?:number[];
  lineEdits?:[number,number,number][];
};
export const providers={lrclib:'LRCLIB',lyrica:'LRCLIB · Lyrica',amll:'AMLL TTML DB',ovh:'Lyrics.ovh',genius:'Genius',soundcloud:'SoundCloud · Из описания',paste:'Свой текст',file:'Свой файл'};
export type TextQuery={artist:string;title:string;album?:string;durationMs?:number;aliases?:string[];isrc?:string;catalog?:boolean};
export type Page={runner?:Runner;lines:Lyric[];words:boolean;offset:number;plain:string;author?:string;occurrences?:number[]};
const invalid='Не удалось прочитать разметку текста.';
const tooBig='В тексте слишком много строк или меток времени.';
const validMs=(n:unknown):n is number=>typeof n==='number' && Number.isFinite(n) && n>=0 && n<=86400000;
const ms=(s:number)=>Math.round(s*1000);
const tag=/[<[]\d+:\d+(?:\.\d+)?[>\]]/g;
const checkedText=(s:string)=>{
  if(typeof s!=='string'||!s.trim()||s.includes('\0')) throw Error(invalid);
  if(s.length>524288) throw Error(tooBig);
  return s.replace(/^\uFEFF/,'').replace(/\r\n?/g,'\n');
};

const publicLabel=(s:string)=>!!s && s.length<=250 && !/[\\\x00-\x1f]|:\/\//.test(s) && !/^\.{1,2}$/.test(s);
const leadArtist=(s:string)=>s.split(/,\s+|\s+(?:&|feat(?:uring)?\.?|ft\.?)\s+/i,1)[0].trim();
const recordingCode=(s?:string)=>{
  const code=s?.replaceAll('-','').toUpperCase();
  return code && /^[A-Z]{2}[A-Z0-9]{3}\d{7}$/.test(code) ? code:undefined;
};

function profileName(track:CloudTrack,artist:string) {
  if(track.catalog || !track.artist || uploadCredit(track)?.reupload ||
    normalize(leadArtist(artist))!==normalize(leadArtist(track.artist))) return;
  const handle=track.url?.match(/^https:\/\/soundcloud\.com\/([\w-]{2,80})\/[^/?#]+\/?$/)?.[1];
  if(handle && /[a-z]/i.test(handle) && !/^user-\d+$/i.test(handle)) return handle;
}

export function lyricsQuery(song:Pick<Song,'id'|'title'|'artist'|'local'|'cloud'|'durationMs'>,copies:readonly (CloudTrack|undefined)[]=[]):TextQuery|undefined {
  if (song.local!==undefined || song.id.startsWith('local:') || !song.cloud || song.cloud.fromLikes) return;
  const parsed=uploadCredit(song.cloud);
  const artist=parsed?.artist || song.cloud.credits?.trim() || song.artist.trim();
  let title=parsed?.title || song.title.trim();
  if(artist.startsWith('@') || !publicLabel(artist) || !publicLabel(title)) return;
  const pair=title.match(/^(.+?)\s+[-–—]\s+(.+)$/);
  if(pair && pair[1].toLowerCase()===artist.toLowerCase()) title=pair[2].trim();
  const album=song.cloud.albumTitle?.trim();
  const durationMs=song.cloud.durationMs || song.durationMs || undefined;
  const query:TextQuery={artist,title,album:album && publicLabel(album) ? album:undefined,durationMs};
  const names=new Map<string,string>();
  const add=(candidate?:string)=>{
    if(!candidate || names.size>=4) return;
    const name=leadArtist(candidate), key=normalize(name);
    if(!name.startsWith('@') && publicLabel(name) && key!==normalize(leadArtist(artist))) names.set(key,name);
  };
  const isrc=recordingCode(song.cloud.isrc);
  if(isrc) query.isrc=isrc;
  if(song.id===song.cloud.url) add(profileName(song.cloud,artist));
  const key=identity(query).split('\n',1)[0];
  for(const copy of [...copies,...(song.cloud.copies??[])]) {
    if(!copy || copy.fromLikes || copy.fromFilename || copy.url===song.id || !copy.url?.startsWith('https://')) continue;
    const code=recordingCode(copy.isrc);
    if(query.isrc && code && query.isrc!==code) continue;
    const sameId=!!code && code===query.isrc;
    if(!sameId && song.cloud.upc && copy.upc && song.cloud.upc!==copy.upc) continue;
    if(durationMs && copy.durationMs ? Math.abs(durationMs-copy.durationMs)>1500 : !sameId) continue;
    const credit=uploadCredit(copy);
    const name=credit?.artist || copy.credits?.trim() || copy.artist;
    if(!name || identity({...copy,title:credit?.title || copy.title,artist:name}).split('\n',1)[0]!==key) continue;
    if(code) query.isrc=code;
    add(name);
    add(profileName(copy,name));
  }
  if(names.size) query.aliases=[...names.values()];
  if(song.cloud.catalog && !song.cloud.fromFilename && durationMs && !query.isrc && !names.size) query.catalog=true;
  return query;
}

export function conflictingLyrics(description:string,genius:string) {
  const phrases=(text:string)=>{
    const words=text.slice(0,32000).normalize('NFKC').toLowerCase().replace(/ё/g,'е')
      .replace(/\[[^\]\n]{0,120}\]|<\d+:[\d.:]+>/g,' ').replace(/[’'\u200b\ufeff]/g,'').match(/[\p{L}\p{N}]+/gu)??[];
    const set=new Set<string>();
    for(let i=2;i<words.length;i++) set.add(`${words[i-2]} ${words[i-1]} ${words[i]}`);
    return set;
  };
  const a=phrases(description), b=phrases(genius);
  const size=Math.min(a.size,b.size);
  if(size<10) return false;
  let shared=0;
  for(const phrase of a) if(b.has(phrase)) shared++;
  return shared<Math.min(8,Math.ceil(size*.12));
}

export function pastedSheet(text:string):Sheet {
  text=checkedText(text).trim();
  if(new TextEncoder().encode(text).length>524288) throw Error('Выберите текст размером до 512 КиБ.');
  const format=/^\s*\[\d+:\d+(?:\.\d+)?\]/m.test(text)?'lrc':'plain';
  return {source:'paste',format,text,shiftMs:0,linesOnly:false};
}

function timed(lrc:Lrc,offset=0,author?:string,filterSpeakers=true,filterTitles=true):Page {
  if (lrc.lyrics.length>2000) throw Error(tooBig);
  let count=0;
  const hidden=filterSpeakers ? speakerLines(lrc.lyrics.map(l=>l.content),true) : undefined;
  const source=lrc.lyrics.filter((l,i)=>!hidden?.has(i) && validMs(ms(l.timestamp))).sort((a,b)=>a.timestamp-b.timestamp);
  const titles=filterTitles ? headingLines(source.map(l=>l.content)) : undefined;
  const occurrences=titles?.size ? source.map((_,i)=>i).filter(i=>!titles.has(i)) : undefined;
  const rows=occurrences ? occurrences.map(i=>source[i]) : source;
  if(!rows.some(l=>l.content.trim())) throw Error(invalid);
  for(const line of rows) {
    if(line.content.length>2048) throw Error(tooBig);
    const words=line.wordTimestamps;
    if(!words) continue;
    count+=words.length;
    if(count>16000) throw Error(tooBig);
    if(!words.length || words.some((w,i)=>!validMs(ms(w.timestamp)) || w.timestamp<line.timestamp || (i>0 && w.timestamp<words[i-1].timestamp)) ||
        words.map(w=>w.content).join('').trim()!==line.content.trim()) delete line.wordTimestamps;
  }
  lrc.lyrics=rows;
  const runner=new Runner(lrc,false);
  const lines=runner.getLyrics();
  const first=lines.findIndex(l=>l.content.trim());
  const onset=lines[first].wordTimestamps?.find(w=>w.content.trim())?.timestamp;
  if(onset!==undefined && onset>lines[first].timestamp && onset<(lines[first+1]?.timestamp??Infinity)) {
    lines[first].timestamp=onset;
  }
  for(const line of lines) if(line.wordTimestamps?.length===1) delete line.wordTimestamps;
  return {runner,lines,words:lines.some(l=>!!l.wordTimestamps),plain:'',offset:Math.abs(offset)<=60000?offset:0,author,occurrences};
}

function parseLrc(value:string):Page {
  const raw=checkedText(value);
  const rows=raw.split('\n');
  if(rows.length>2200 || rows.some(s=>s.length>4096 || (s.match(tag)?.length??0)>256 ||
      (s.trim().match(/^(?:\[\d+:[\d.:]+\]\s*)+/)?.[0].match(/\[/g)?.length??0)>16)) throw Error(tooBig);
  const hidden=speakerLines(rows,true);
  const titles=headingLines(rows);
  const clean=rows.map((s,i)=>{
    if(hidden.has(i)) return '';
    if(titles.has(i)) return s.replace(/^(\s*(?:\[\d+:[\d.:]+\]\s*)+)\[([^\]]+)\]/,'$1$2');
    return s.replace(/(\[\d+:\d+(?:\.\d+)?\])\s+\[00:00\.000\]/g,' $1');
  }).join('\n');
  const lrc=Lrc.parse(clean,{enhanced:true});
  if(!lrc.lyrics.length) return reading(raw);
  for(const line of lrc.lyrics){
    if(line.timestamp===0 && /[<[]\d+:/.test(line.rawContent)) {
      const fixed=Lrc.parse('[00:00.001]'+line.rawContent,{enhanced:true}).lyrics[0];
      if(fixed?.wordTimestamps?.length){
        if(!/^[<[]\d+:/.test(line.rawContent)) fixed.wordTimestamps[0].timestamp=0;
        line.content=fixed.content;
        line.wordTimestamps=fixed.wordTimestamps;
      }
    }
    line.content=line.content.replace(tag,'').trim();
  }
  return timed(lrc,-Number.parseInt(lrc.info.offset,10)||0,undefined,false);
}

export function ttmlTime(value:string|null) {
  if(!value || !/^(?:\d+:){0,2}\d+(?:\.\d+)?(?:ms|s)?$/.test(value)) return;
  const n=value.endsWith('ms') ? Number(value.slice(0,-2)) : ms(value.replace(/s$/,'').split(':').reduce((n,v)=>n*60+Number(v),0));
  return validMs(n) ? n:undefined;
}

function parseTtml(value:string):Page {
  if(/<!DOCTYPE|<!ENTITY/i.test(value)) throw Error(invalid);
  const xml=new DOMParser().parseFromString(checkedText(value),'application/xml');
  if(xml.documentElement.localName!=='tt' || xml.querySelector('parsererror')) throw Error(invalid);
  const lrc=new Lrc();
  const meta=Array.from(xml.getElementsByTagNameNS('*','meta'));
  const author=meta.find(el=>el.getAttribute('key')==='ttmlAuthorGithubLogin')?.getAttribute('value')?.slice(0,64);
  for(const p of Array.from(xml.getElementsByTagNameNS('*','p'))) {
    const start=ttmlTime(p.getAttribute('begin'));
    if(start===undefined) continue;
    const words:NonNullable<Lyric['wordTimestamps']>=[];
    let text='';
    for(const part of Array.from(p.childNodes)) {
      if(part.nodeType===Node.TEXT_NODE){
        const gap=(part.textContent??'').replace(/\s+/g,' ');
        text+=gap;
        if(words.length) words[words.length-1].content+=gap;
      } else if(part instanceof Element && part.localName==='span' && !part.hasAttribute('ttm:role')) {
        const time=ttmlTime(part.getAttribute('begin'));
        const content=part.textContent??'';
        text+=content;
        if(time!==undefined && content) words.push({timestamp:time/1000,content});
      }
    }
    if(text.trim()) lrc.lyrics.push({timestamp:start/1000,content:text.trim(),rawContent:text,wordTimestamps:words});
  }
  return timed(lrc,0,author??undefined);
}

async function parseWordFile(value:string) {
  const {parse}=await import('yaml');
  const data=parse(checkedText(value),{maxAliasCount:0,logLevel:'silent',stringKeys:true,prettyErrors:false});
  if(!Array.isArray(data?.lines) || data.lines.length>2000) throw Error(invalid);
  const lrc=new Lrc();
  for(const row of data.lines) {
    if(!validMs(row?.start_ms)) continue;
    const words:NonNullable<Lyric['wordTimestamps']>=[];
    if(Array.isArray(row.words)) for(const w of row.words) {
      if(typeof w?.text==='string' && validMs(w.start_ms)) words.push({timestamp:w.start_ms/1000,content:w.text});
    }
    const text=typeof row.text==='string'?row.text:words.map(w=>w.content).join('');
    lrc.lyrics.push({timestamp:row.start_ms/1000,content:text,rawContent:text,wordTimestamps:words});
  }
  return timed(lrc,Number(data.metadata?.offset_ms)||0);
}

function reading(value:string):Page {
  return {plain:lyricText(checkedText(value).trim()).display,words:false,offset:0,lines:[]};
}

export function plainTimeline(text:string,order?:LyricOrder,marks?:number[],skipped?:number[],description=false) {
  const {rows,hidden,display}=lyricText(text,skipped,description);
  if(order && !validOrder(order,rows.length)) throw Error(invalid);
  if(!hidden.size || (!order && !marks?.length)) return {rows,display,order,marks};
  const kept:LyricOrder=[], times:number[]=[];
  const sequence=order ?? rows.map((_,i)=>i);
  for(const [i,row] of sequence.entries()) {
    if(row===null ? !kept.length || kept.at(-1)===null : hidden.has(row)) continue;
    kept.push(row);
    if(marks && i<marks.length) times.push(marks[i]);
  }
  return {rows,display,order:kept,marks:times};
}

async function parseSource(sheet:Sheet):Promise<Page> {
  switch(sheet.format) {
    case 'instrumental': return {plain:'',words:false,offset:0,lines:[]};
    case 'ttml': return parseTtml(sheet.text);
    case 'lyricsfile':
      try {return await parseWordFile(sheet.text);}
      catch {if(sheet.fallback) return parseLrc(sheet.fallback);throw Error(invalid);}
    case 'lrc': {
      let page:Page;
      try {page=parseLrc(sheet.text);}
      catch(e) {if(!sheet.fallback) throw e;page=reading(sheet.fallback);}
      return page.plain && sheet.marks?.length ? parseSheet({...sheet,format:'plain',text:page.plain}) : page;
    }
    case 'plain': {
      const {rows,display,order,marks}=plainTimeline(checkedText(sheet.text).trim(),sheet.order,sheet.marks,sheet.skipped,sheet.source==='soundcloud');
      if(rows.length && marks && validStarts(marks,order?.length??rows.length,0)) {
        const lrc=new Lrc();
        const performed=order ? order.map(row=>row===null?'':sungText(rows[row])) : rows;
        lrc.lyrics=performed.map((content,i)=>({timestamp:marks[i]/1000,content,rawContent:content}));
        return timed(lrc,0,undefined,false,false);
      }
      return {plain:display,words:false,offset:0,lines:[]};
    }
    default:throw Error(invalid);
  }
}

export const lineStarts=(page:Page)=>page.lines.map(line=>ms(line.timestamp));

export function editLineTimes(sheet:Sheet,page:Page,marks:number[],duration:number):Sheet {
  const before=lineStarts(page);
  if(!marks.length || marks.length!==before.length) throw Error(invalid);
  const offset=page.offset+sheet.shiftMs;
  const edits=new Map((sheet.lineEdits??[]).filter(([i])=>!page.occurrences || page.occurrences.includes(i)).map(entry=>[entry[0],entry]));
  for(const [i,time] of marks.entries()) {
    if(time===before[i]) continue;
    if(!Number.isSafeInteger(time) || !validMs(time) || time+offset<0 || (duration && time+offset>=duration) ||
      time<=marks[i-1] || time>=marks[i+1]) throw Error('Проверьте время строки и соседние метки.');
    const row=page.occurrences?.[i]??i;
    const original=edits.get(row)?.[1]??before[i];
    if(time===original) edits.delete(row);
    else edits.set(row,[row,original,time]);
  }
  if(sheet.format==='plain') {
    const {order}=plainTimeline(sheet.text,sheet.order,sheet.marks,sheet.skipped,sheet.source==='soundcloud');
    if(!validStarts(marks,before.length,0)) throw Error(invalid);
    return {...sheet,manual:true,marks:[...marks],order};
  }
  return {...sheet,manual:true,lineEdits:[...edits.values()].sort((a,b)=>a[0]-b[0])};
}

export async function parseSheet(sheet:Sheet):Promise<Page> {
  const page=await parseSource(sheet);
  if(sheet.format==='plain' || !sheet.lineEdits?.length || !page.lines.length) return page;
  const starts=lineStarts(page);
  const edits=sheet.lineEdits.map(([row,original,time])=>[page.occurrences?.indexOf(row)??row,original,time]).filter(([i])=>i>=0);
  for(const [i,original,time] of edits) {
    if(starts[i]!==original || !Number.isSafeInteger(time) || !validMs(time)) return page;
    starts[i]=time;
  }
  if(starts.some((t,i)=>i>0 && t<starts[i-1])) return page;
  for(const [i,original,time] of edits) {
    const line=page.lines[i];
    line.timestamp=time/1000;
    if(line.wordTimestamps) {
      const last=ms(line.wordTimestamps.at(-1)!.timestamp)-original;
      const room=(starts[i+1]??86_400_001)-time-1;
      const scale=last>room && last>0 ? Math.max(0,room)/last : 1;
      for(const word of line.wordTimestamps) {
        word.timestamp=(time+Math.round(Math.max(0,ms(word.timestamp)-original)*scale))/1000;
      }
    }
  }
  return page;
}

export const plainRows=(text:string)=>text.split('\n').map(s=>s.trim()).filter(Boolean);

const section=/^(?:verse|(?:pre[- ]?|post[- ]?)?chorus|hook|bridge|intro|outro|refrain|interlude|breakdown|instrumental|solo|куплет|(?:пред|пост|пре)?припев|интро|аутро|бридж|хук|переход|проигрыш|инструментал|вступление|финал)(?:\s*\d+)?(?:\s*[:：–—-].*)?$/iu;
const credit=/^(?:lyrics(?: by| for|:|$)|paroles de la chanson|текст (?:песни|трека|песен)|слова:|музыка:|перевод:|prod(?:uced by|\.)|written by|you might also like|see .+ live|embed$|\d+ contributors?)|(?: lyrics|\d*embed)$/iu;
export function quoteLines(page:Page):string[] {
  const rows=page.lines.length ? page.lines.map(l=>l.content) : plainRows(page.plain);
  const unique=new Map<string,string>();
  for (const row of rows) {
    if (row.length>512) continue;
    const text=row.replace(/[\u200b\ufeff]/g,'').replace(tag,'').replace(/\[[^\[\]]*\]/g,' ')
      .replace(/[♪♫]/g,'').replace(/\s+/g,' ').trim();
    if (text.length>60 || /[\[\]<>【】{}]|https?:|www\.|\d+:\d{2}|^\(.*\)$|^[×xх]\s*\d+$/iu.test(text)) continue;
    if (section.test(text) || credit.test(text)) continue;
    const words=text.toLowerCase().match(/[\p{L}\p{M}\d]+/gu);
    if (!words || !/\p{L}/u.test(text) || words.join('').length<5 || (words.length===1 && !/[\p{Script=Han}\p{Script=Hiragana}\p{Script=Katakana}\p{Script=Thai}]/u.test(text))) continue;
    const key=words.join(' ');
    if (!unique.has(key)) unique.set(key,text);
  }
  return [...unique.values()];
}

export function atTime(page:Page,position:number,shift:number) {
  const runner=page.runner;
  if(!runner) return {index:-1,word:-1};
  runner.timeUpdate((position-shift-page.offset)/1000);
  return {index:runner.curIndex(),word:runner.curWordIndexes()?.wordIndex??-1};
}

export function linePosition(page:Page,index:number,shift:number) {
  return Math.max(0,ms(page.lines[index].timestamp)+shift+page.offset);
}

const pending=new Map<string,Promise<unknown>>();
const listeners=new Set<(id:string)=>void>();
export function onLyricsSaved(listener:(id:string)=>void) {
  listeners.add(listener);
  return ()=>{listeners.delete(listener);};
}
export async function cachedLyrics(id:string) {
  await pending.get(id)?.catch(()=>{});
  return invoke<Sheet|null>('lyrics_cache',{id});
}
export function storeLyrics(id:string,sheet:Sheet|null) {
  const job=Promise.resolve(pending.get(id)).catch(()=>{}).then(()=>invoke<void>('lyrics_cache',{id,sheet,remove:!sheet}))
    .then(()=>{for(const listener of listeners) listener(id);})
    .finally(()=>{if(pending.get(id)===job) pending.delete(id);});
  pending.set(id,job);
  return job;
}
export const lookupLyrics=(query:TextQuery|null,timedOnly=false)=>invoke<Sheet|{genius:string}|null>('lyrics_lookup',{query,timedOnly});
export const lookupHomeLyrics=(query:TextQuery|null)=>invoke<Sheet|{genius:string}|null>('lyrics_lookup',{query,home:true});
export const pickLyrics=()=>invoke<Sheet|null>('lyrics_pick');
export const alignLyrics=(id?:string,lines?:string[],restoreRepeats=true,durationMs?:number,quick=false)=>
  invoke<{marks:number[];uncertain:number[];order?:LyricOrder;skipped?:number[];estimated?:boolean}|null>('lyrics_align',{id,lines,restoreRepeats,durationMs,quick});
