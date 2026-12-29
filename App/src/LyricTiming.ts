export function validStarts(marks:number[],count:number,duration:number) {
  return marks.length===count && marks.every((t,i)=>Number.isSafeInteger(t) && t>=0 && t<=86_400_000 &&
    (!duration || t<duration) && (!i || t>marks[i-1]));
}

export function formatMark(ms:number) {
  return `${Math.floor(ms/60000)}:${String(Math.floor(ms/1000)%60).padStart(2,'0')},${String(ms%1000).padStart(3,'0')}`;
}

export function parseMark(value:string) {
  const parts=/^(?:(\d{1,4}):([0-5]?\d)|(\d{1,5}))(?:[.,](\d{1,3}))?$/.exec(value.trim());
  if(!parts) return;
  return (Number(parts[1]??0)*60+Number(parts[2]??parts[3]))*1000+Number((parts[4]??'').padEnd(3,'0'));
}

export type LyricOrder=(number|null)[];
export function validOrder(order:LyricOrder,count:number) {
  return order.length>0 && order.length<=2000 && order.every((row,i)=>row===null ? i>0 && order[i-1]!==null :
    Number.isSafeInteger(row) && row>=0 && row<count);
}

const times=/(?:\s+|^|(?=[\[(]))[\[(]?\s*[xх×]\s*([2-9])\s*[\])]?$/iu;
const header=/^((?:(?:pre|post)[- ]?)?chorus|hook|refrain|(?:пред|пост|пре)?припев|хук|рефрен|verse|куплет|bridge|бридж|intro|интро|outro|аутро|interlude|instrumental|проигрыш|инструментал|вступление)(?:\s*\d+)?(?:\s*[:：–—-].*)?$/iu;
const chorus=/^(?:chorus|hook|refrain|припев|хук|рефрен)/iu;

export function repeatLabel(line:string) {
  const label=line.trim().replace(/^[\[(]|[\])]$/g,'').trim();
  const name=label.replace(times,'').trim().replace(/[\])]$/,'').trim();
  return {section:header.test(name),chorus:chorus.test(name) && header.test(name),
    count:Number(label.match(times)?.[1] ?? 1),standalone:!name};
}

export function sungText(row:string) {
  return row.replace(times,'').trim() || row;
}

const cueName=/^(?:(?:mc|dj)\s+)?[@$]?[\p{L}\p{N}][\p{L}\p{M}\p{N}_.’'\-$]{0,31}$/iu;
const role=/^(?:я|мы|он|она|они|оба|вместе|все|me|i|he|she|both|all)$/iu;
const metadata=/^(?:lyrics?|текст|слова|лирика|музыка|прод|сведение|credits?|prod|mix|master|тг|tg|telegram|insta|instagram|vk)$/iu;
const leadIn=/^(?:почему|зачем|как|когда|что|вот|помни|запомни|скажи|скажу|сказал[аи]?|слушай|смотри|смотришь|внимание|ответ|вопрос|важно|например|пойми|знай|why|what|listen|say|said|remember|note)$/iu;
const timePrefix=/^(?:\s*[\[<]\d+:[\d.:]+[\]>])+/;
const unbox=(s:string)=>s.replace(/^\[([^\]]+)\]$|^\(([^)]+)\)$/u,'$1$2').trim();

// Classify the entire line. Never strip a prefix from a sung phrase such as
// «Текст на стекле» or «слова: я здесь». Bare «слова» also occurs in verses.
const title=/^(?:lyrics?|song lyrics|текст(?: (?:песни|трека))?|слова(?: песни)?|лирика|(?:tekst|text)(?: (?:pesni|treka|piosenki))?|slova(?: pesni)?|lirika)$/iu;
const namedTitle=/^(?:текст (?:песни|трека)|слова песни|lyrics (?:for|of))\s+[«“"][^»”"]{1,160}[»”"]$/iu;
export function lyricsHeading(raw:string,leading=true) {
  if(raw.length>256) return false;
  const line=raw.normalize('NFKC').replace(/[\u200b-\u200f\ufeff\ufe0f]/g,'').replace(timePrefix,'').trim();
  const label=line.replace(/^[\s\[({【#*_=~:|•—–→↓👇🎵🎶-]+|[\s\])}】#*_=~:|•—–→↓👇🎵🎶-]+$/gu,'').replace(/\s+/g,' ');
  return namedTitle.test(label) || (title.test(label) && (leading || line!==label || !/^(?:слова|текст|лирика|text|slova)$/iu.test(label)));
}

export const descriptionStart=(lines:readonly string[])=>lines.findIndex((s,i)=>lyricsHeading(s,i===0 || !lines[i-1].trim()));

export function headingLines(lines:readonly string[]) {
  const hidden=new Set<number>();
  let leading=true;
  for(const [i,line] of lines.entries()) {
    if(lyricsHeading(line,leading)) hidden.add(i);
    else if(/\p{L}/u.test(line) && !/^\s*\[\w+:.*\]\s*$/u.test(line)) leading=false;
  }
  return hidden;
}

export function speakerLines(lines:readonly string[],timed=false) {
  const hidden=new Set<number>();
  const candidates:{i:number;strong:boolean;boundary:boolean}[]=[];
  const clean=lines.map(s=>s.replace(timePrefix,'').replace(/[\u200b\ufeff]/g,'').trim());
  for(let i=0;i<clean.length;i++) {
    const line=clean[i];
    if(line.length>64 || !/[:：]/.test(line)) continue;
    const unwrapped=unbox(line);
    if(!/[:：]$/.test(unwrapped)) continue;
    const name=unbox(unwrapped.slice(0,-1).trim());
    if(!cueName.test(name) || !/\p{L}/u.test(name) || metadata.test(name) || leadIn.test(name) || repeatLabel(line).section) continue;
    const next=clean[i+1] || clean[i+2];
    if(!next || !/\p{L}/u.test(next)) continue;
    const boundary=!clean[i-1] || repeatLabel(clean[i-1]).section || lyricsHeading(clean[i-1]) || metadata.test(clean[i-1].replace(/[:：]$/,''));
    const strong=role.test(name) || /^[\[(@$]/u.test(line);
    candidates.push({i,strong,boundary});
  }
  for(const {i,strong,boundary} of candidates) {
    const second=clean[i+1] ? clean[i+2] : clean[i+3];
    if(strong || candidates.length>=2 || ((timed || boundary || timePrefix.test(lines[i])) && /\p{L}/u.test(second??''))) hidden.add(i);
  }
  return hidden;
}

const production=/(?:^|[\s(\[])(?:prod(?:uced)?\.?|прод\.?|(?:beat|mix(?:ed)?|master(?:ed)?)\s+by)(?:\s+by)?(?:\s*[:：–—-]\s*|\s+)[@$]?[\p{L}\p{N}_.-]+(?:\s*(?:[+&,/]|\bx\b)\s*[@$]?[\p{L}\p{N}_.-]+)*[)\].!]*$/iu;
const promotion=/^(?:подписывайтесь|подпишитесь|спасибо (?:всем )?за (?:поддержку|прослушивание)|слушайте (?:трек|релиз|альбом) на|спасибо всем кто поддержал|follow me on|thanks for listening|stream (?:the )?(?:single|album) on)(?:\s|[.,!:]|$)/iu;
const stageCue=/^\[\s*(?:бэк(?:и|[- ]?вокал)?|backing vocals?|ad[- ]?libs?|пауза|тишина|instrumental break|music|аплодисменты|applause|смех|шум|проигрыш)(?:\s+\d+\s*(?:с|сек|s))?\s*\]$/iu;
const linkOnly=/^(?:https?:\/\/|www\.|t\.me\/|vk\.com\/)\S+$/iu;
const copiedFooter=/^(?:you might also like|\d+\s*embed|\d+\s+contributors?|see .{1,70} live|written by .{1,80})$/iu;
export function nonVocalLines(lines:readonly string[],description=false) {
  const hidden=speakerLines(lines);
  for(const i of headingLines(lines)) hidden.add(i);
  if(description) {
    const start=descriptionStart(lines);
    for(let i=0;i<=start;i++) hidden.add(i);
  }
  const clean=lines.map(s=>s.replace(/[\u200b\ufeff]/g,'').trim());
  if(clean.filter(s=>/\p{L}/u.test(s)).length<3) return hidden;
  for(let i=0;i<clean.length;i++) {
    const line=clean[i];
    if(!line || timePrefix.test(line) || repeatLabel(line).section) continue;
    const credit=line.match(production);
    if(credit?.index===0 || (!clean[i-1] && !clean[i+1] && (promotion.test(line) || (credit?.index??0)>=40))) hidden.add(i);
  }
  return hidden;
}

export function lyricText(text:string,skipped:readonly number[]=[],description=false) {
  const lines=text.split(/\r\n?|\n/);
  const labels=nonVocalLines(lines,description);
  const rows:string[]=[], hidden=new Set<number>();
  const visible=lines.filter((line,i)=>{
    if(!line.trim()) return true;
    const row=rows.push(line.trim())-1;
    if(!labels.has(i) && !skipped.includes(row)) return true;
    hidden.add(row);
    return false;
  });
  return {rows,hidden,display:hidden.size ? visible.join('\n').replace(/\n{3,}/g,'\n\n').trim() : text};
}

export function lyricPlan(text:string,expand=true,description=false) {
  const {rows,hidden}=lyricText(text,[],description);
  const order:number[]=[];
  if(rows.length>2000) throw Error('В тексте слишком много строк.');
  let part:number[]=[], refrain:number[]=[], isChorus=false, copies=1;
  function append(block:number[], n:number) {
    if(order.length+block.length*n>2000) throw Error('Слишком много повторов. Сократите разметку текста.');
    for(let j=0;j<n;j++) order.push(...block);
  }
  function finish() {
    if(isChorus && part.length) refrain=part;
    const block=part.length ? part : isChorus && expand ? refrain : [];
    const written=copies>1 && block.length%copies===0 && block.every((r,i)=>rows[r]===rows[block[i%(block.length/copies)]]);
    append(block,expand && !written ? copies : 1);
    part=[];copies=1;isChorus=false;
  }
  let i=-1;
  for(const raw of text.split(/\r\n?|\n/)) {
    const line=raw.trim();
    if(!line) {if(part.length) finish();continue;}
    i++;
    if(hidden.has(i)) continue;
    const clean=line.replace(/[\u200b\ufeff]/g,'').trim();
    if(stageCue.test(clean) || linkOnly.test(clean) || copiedFooter.test(clean) || !/[\p{L}\p{N}]/u.test(clean)) continue;
    const label=repeatLabel(line);
    if(label.section) {
      finish();isChorus=label.chorus;copies=label.count;
    } else if(label.standalone && label.count>1) {
      copies=label.count;
      if(part.length) finish();
    } else {
      const n=expand ? Number(line.match(times)?.[1] ?? 1) : 1;
      for(let j=0;j<n;j++) part.push(i);
    }
    if(part.length>2000) throw Error('В тексте слишком много строк.');
  }
  finish();
  return {rows,order};
}

export function mapPerformance(input:number[],order:LyricOrder|undefined,restore:boolean,skipped:number[]=[]) {
  if(skipped.length) {
    if(skipped.length>Math.min(3,input.length/4) || skipped.some((i,k)=>!Number.isInteger(i) || i<0 || i>=input.length || (k>0 && i<=skipped[k-1]))) throw Error('Некорректные пропуски строк.');
    const omitted=new Set(skipped.map(i=>input[i]));
    input=input.filter((_,i)=>!skipped.includes(i));
    if(input.some(row=>omitted.has(row))) throw Error('Повторяющуюся строку нельзя скрыть.');
  }
  if(!order?.length) return input;
  if(!validOrder(order,input.length)) throw Error('Некорректные номера строк в разметке.');
  let next=0;
  const mapped=order.map(i=>{
    if(i===null) return null;
    if(i===next) next++;
    else if(!restore || i>next) throw Error('Некорректный порядок строк.');
    return input[i];
  });
  if(next!==input.length) throw Error('Не все строки совпали с вокалом.');
  return mapped;
}

function activeRange(duration:number,wave?:Uint8Array) {
  const padding=Math.min(4500,Math.round(duration*.04));
  const fallback=[padding,duration-padding];
  if(!wave || wave.length<32) return fallback;
  const peak=wave.reduce((max,n)=>Math.max(max,n),0);
  if(!peak) return fallback;
  const audible=(n:number)=>n>=peak*.12;
  const start=wave.findIndex(audible);
  let end=wave.length;
  while(end>start && !audible(wave[end-1])) end--;
  if(end-start<wave.length*.5) return fallback;
  return [Math.round(duration*start/wave.length),Math.round(duration*end/wave.length)];
}

export function estimateLines(text:string,duration:number,wave?:Uint8Array) {
  if(!Number.isSafeInteger(duration) || duration<=0 || duration>86_400_000) return;
  const weights:number[]=[];
  let gap=false;
  for(const raw of text.split(/\r?\n/)) {
    const line=raw.trim();
    if(!line) {gap=true;continue;}
    if(weights.length>=2000 || line.length>2048) return;
    if(gap && weights.length) weights[weights.length-1]+=.45;
    gap=false;
    const letters=line.match(/[\p{L}\p{N}]/gu)?.length ?? 0;
    weights.push(/^\[[^\]]+\]$/.test(line) ? .3 : .4+Math.sqrt(Math.min(letters,100)/20));
  }
  if(!weights.length) return;
  const [start,end]=activeRange(duration,wave);
  const minimum=200;
  const free=end-start-minimum*weights.length;
  if(free<0) return;
  const unit=free/weights.reduce((a,b)=>a+b,0);
  let cursor=start;
  return weights.map(weight=>{
    const time=Math.round(cursor);
    cursor+=minimum+weight*unit;
    return time;
  });
}

export function fitDraft(original:number[],fixed:ReadonlyMap<number,number>,duration:number) {
  if(!validStarts(original,original.length,duration) || !duration || !original.length) return;
  const result=original.slice();
  const pins=[...fixed].sort(([a],[b])=>a-b);
  if(pins.some(([i,t])=>!Number.isInteger(i) || i<0 || i>=original.length || !Number.isSafeInteger(t) || t<0 || t>=duration)) return;
  pins.push([original.length,duration]);
  let prev=-1, start=0;
  for(const [index,end] of pins) {
    const count=index-prev;
    const minimum=prev===-1 ? 0 : 200;
    if(end-start<minimum+(count-1)*200) return;
    const from=prev<0 ? 0 : original[prev];
    const to=original[index]??duration;
    for(let i=prev+1;i<index;i++) {
      const ratio=(original[i]-from)/(to-from);
      const time=Math.round(start+(end-start)*ratio);
      result[i]=Math.max(i ? result[i-1]+200 : 0,Math.min(time,end-(index-i)*200));
    }
    if(index<result.length) result[index]=end;
    prev=index;
    start=end;
  }
  return validStarts(result,original.length,duration) ? result : undefined;
}
