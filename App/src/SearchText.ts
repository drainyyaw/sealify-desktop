import { uploadCredit } from './UploadCredit.ts';
type Candidate = {title:string;artist?:string;credits?:string;handle?:string;durationMs?:number;url?:string;isrc?:string};
const lookalikes:Record<string,string>={a:'а',c:'с',e:'е',o:'о',p:'р',x:'х',y:'у',k:'к',m:'м',t:'т'};
const roman:Record<string,string>={
  а:'a',б:'b',в:'v',г:'g',д:'d',е:'e',ж:'zh',з:'z',и:'i',й:'y',к:'k',л:'l',м:'m',н:'n',о:'o',п:'p',
  р:'r',с:'s',т:'t',у:'u',ф:'f',х:'kh',ц:'ts',ч:'ch',ш:'sh',щ:'shch',ъ:'',ы:'y',ь:'',э:'e',ю:'yu',я:'ya',
};
export function searchText(value:string) {
  const text=value.normalize('NFKC').toLowerCase().replace(/ё/g,'е').replace(/[’‘'\u0301\u200b]/g,'')
    .replace(/[^\p{L}\p{N}]+/gu,' ').trim();
  if (!/[а-я]/.test(text) || !/[aceopxykmt]/.test(text)) return text;
  return text.replace(/[a-zа-я]+/g,word=>/[а-я]/.test(word) ? word.replace(/[aceopxykmt]/g,c=>lookalikes[c]) : word);
}

const transliterate=(s:string)=>s.replace(/[а-я]/g,c=>roman[c]);
function compact(text:string) {
  const joined=text.replaceAll(' ','');
  return /[\u00c0-\u024f]/.test(joined) ? joined.replace(/[\u00c0-\u024f]/g,c=>c.normalize('NFD').replace(/\p{M}/gu,'')) : joined;
}

export function typoDistance(a:string,b:string) {
  const length=Math.min(a.length,b.length);
  const limit=length>=10 ? 2 : 1;
  if (length<4 || length>64 || Math.abs(a.length-b.length)>limit ||
      (/\d/.test(a) || /\d/.test(b)) && a.replace(/\D/g,'')!==b.replace(/\D/g,'')) return 0;
  function within(i:number,j:number,budget:number):boolean {
    while (i<a.length && a[i]===b[j]) {i++;j++;}
    if (i===a.length || j===b.length) return a.length-i+b.length-j<=budget;
    if (!budget) return false;
    if (a[i]===b[j+1] && a[i+1]===b[j] && within(i+2,j+2,budget-1)) return true;
    if (length===4 && a.length===b.length) return false;
    const delta=(a.length-i)-(b.length-j);
    return Math.abs(delta)<budget && within(i+1,j+1,budget-1) ||
      delta>=0 && within(i+1,j,budget-1) || delta<=0 && within(i,j+1,budget-1);
  }
  if (a===b) return 0;
  if (Math.abs(a.length-b.length)<=1 && within(0,0,1)) return 1;
  return limit===2 && within(0,0,2) ? 2 : 0;
}

function typoScore(query:string,value:string,base:number) {
  const edits=typoDistance(query,value);
  return edits ? base-2*edits+Number(query.length===value.length) : 0;
}

export function joinedQuery(term:string) {
  const value=term.trim();
  if (!/^[\p{L}\p{M}\p{N}]+(?:[\s._-]+[\p{L}\p{M}\p{N}]+){1,4}$/u.test(value)) return;
  const joined=value.replace(/[\s._-]+/g,'');
  if (joined.length>=5 && joined.length<=64 && /\p{L}/u.test(joined)) return joined;
}

export function artistSearch(term:string) {
  const key=searchText(term);
  const joined=compact(key);
  const latin=transliterate(joined);
  const explicit=term.trim().startsWith('@');
  function score(name?:string) {
    if (!name || !key) return 0;
    const text=searchText(name);
    if (text===key) return 150;
    const value=compact(text);
    if (value===joined) return 145;
    if (explicit || joined.length<2) return 0;
    if (latin.length>=3 && (joined!==latin || /[а-я]/.test(value)) && transliterate(value)===latin) return 135;
    if (` ${text} `.includes(` ${key} `)) return 130;
    const nearby=typoScore(joined,value,127);
    if (nearby) return nearby;
    if (value.startsWith(joined)) return 110;
    if (text.includes(' '+key)) return 95;
    if (joined.length>=3 && value.includes(joined)) return 80;
    return 0;
  }
  return {key,joined,score};
}
const version=/(?:^| )(?:remix|rmx|edit|bootleg|cover|karaoke|live|instrumental|mashup|demo|acoustic|remake|ремикс|кавер|караоке|инструментал|минусовка|концертная|лайв|демо|мэшап|мешап|акустика)(?: |$)/;
const repost=/(?:^| )(?:reupload|re upload|repost|перезалив|репост)(?: |$)/;

const effects=[
  ['Slowed',/(?:^| )(?:(?:(?:super|ultra|extra) ?){0,2}slowed(?: ?down)?|day ?core|замедлен(?:ная|ный|ное|но|о|а)?|замедление|слоу(?:д|ед))(?= |$)/],
  ['Sped up',/(?:^| )(?:spee?d ?up|ускорен(?:ная|ный|ное|но|о|а)?|ускорение|спид ?ап)(?= |$)/],
  ['Nightcore',/(?:^| )(?:night ?core|найт ?кор)(?= |$)/],
  ['Reverb',/(?:^| )(?:reverb(?:ed|eration)?|реверб(?:ерация)?)(?= |$)/],
  ['Bass boost',/(?:^| )(?:bass ?boost(?:ed)?|басс? ?буст)(?= |$)/],
  ['8D',/(?:^| )8d(?: audio)?(?= |$)/],
] as const;
type Effect=typeof effects[number][0];
const divider=/[()[\]【】#|:–—]|\s-\s/u;
const creditPrefix=/(?:^| )(?:ft|feat|featuring|prod|produced by|prod by)$/;

function processing(text:string,rawTitle?:string) {
  const tags:Effect[]=[];
  let rest=text;
  for (const [name,pattern] of effects) {
    const match=pattern.exec(rest);
    if (!match) continue;
    if (creditPrefix.test(rest.slice(0,match.index))) continue;
    const tail=rest.slice(match.index+match[0].length).trim();
    if (rawTitle && tail && !(name==='Nightcore' && match.index===0) &&
        !/^(?:version|ver|edit|mix|remix|версия|official|audio|video|mp3|flac|wav|ogg)(?: |$)/.test(tail) &&
        !effects.some(([,next])=>next.test(tail))) {
      if (!rawTitle.split(divider).some(part=>searchText(part)===match[0].trim())) continue;
    }
    tags.push(name);
    rest=(rest.slice(0,match.index)+' '+tail).trim();
  }
  if (tags.length>1) rest=rest.replace(/(?:^| )(?:and|и|with|x|n)$/,'').trim();
  if (rawTitle && !rest && tags.length===1) tags.length=0;
  return {tags,rest};
}

type SearchEntry={
  rawTitle:string;rawArtist?:string;rawCredits?:string;
  title:string;artist:string;credits:string;version:boolean;effects:Effect[];
  shortTitle:string;shortArtist:string;shortCredits:string;
  extra?:string;text?:string;alias?:string;words?:string[];
};
const entries=new WeakMap<Candidate,SearchEntry>();
function entry(row:Candidate) {
  const {title:rawTitle,artist:rawArtist,credits:rawCredits}=row;
  let cached=entries.get(row);
  if (!cached || cached.rawTitle!==rawTitle || cached.rawArtist!==rawArtist || cached.rawCredits!==rawCredits) {
    const title=searchText(rawTitle);
    const artist=rawArtist ? searchText(rawArtist) : '';
    const credits=rawCredits ? searchText(rawCredits) : '';
    cached={rawTitle,rawArtist,rawCredits,title,artist,credits,version:version.test(title),effects:processing(title,rawTitle).tags,
      shortTitle:compact(title),shortArtist:compact(artist),shortCredits:compact(credits)};
    entries.set(row,cached);
  }
  return cached;
}

export function modification(row:Candidate,recording?:Candidate) {
  const tags=entry(row).effects;
  return (!tags.length && recording && recording.title!==row.title ? entry(recording).effects : tags).join(' + ');
}

export function labelledTitle(title:string) {
  const suffix=title.match(/(?:\([^()]+\)|\[[^\[\]]+\]|【[^【】]+】)$/u) ?? title.match(/\s[-–—|]\s[^–—|]+$/u);
  if (!suffix?.index) return title;
  const {tags,rest}=processing(searchText(suffix[0]));
  const name=title.slice(0,suffix.index).trim();
  return name && tags.length && (!rest || /^(?:version|ver|версия)$/.test(rest)) ? name : title;
}

export function atTitleSearch(term:string) {
  const key=term.normalize('NFKC').trim().toLowerCase();
  if(!/^@[\p{L}\p{M}\p{N}_.-]{1,128}$/u.test(key) || !/[\p{L}\p{N}]/u.test(key)) return;
  function score(row:Candidate) {
    const raw=row.title.normalize('NFKC').trim().toLowerCase();
    const split=raw.match(/\s+[-−]\s+|[–—]/u);
    const starts=raw.startsWith(key);
    const title=starts || !split ? raw : raw.slice(split.index!+split[0].length).trimStart();
    if(title===key) return 4;
    if(!title.startsWith(key)) return 0;
    const tail=title.slice(key.length);
    if(!/^(?:\s|[([【–—!?:])/.test(tail)) return 0;
    if(starts && split) {
      if(/^(?:\s*(?:[+&,×]|\bx\b|feat\b|ft\b|prod\b))/iu.test(tail)) return 0;
      const owner=row.handle || row.url?.match(/^https:\/\/soundcloud\.com\/([\w-]+)\//)?.[1];
      if(split.index===key.length && [owner,row.artist,row.credits].some(s=>s?.trim().toLowerCase().replace(/^@/,'')===key.slice(1))) return 0;
    }
    if(!starts && split && /(?:^|\s)(?:prod\.?|feat\.?|ft\.?|by)$/i.test(raw.slice(0,split.index).trim())) return 0;
    if(/^\s*(?:[-−–—(\[【])/.test(tail)) return starts ? 3 : 2;
    return 1;
  }
  function rank<T extends Candidate>(rows:readonly T[]) {
    return rows.map(row=>({row,rank:score(row)})).filter(hit=>hit.rank>0)
      .sort((a,b)=>b.rank-a.rank).map(hit=>hit.row);
  }
  return {score,rank};
}

export function songSearch(term:string) {
  return buildSearch(term,true);
}

function buildSearch(term:string,detectEffects:boolean) {
  const atTitle=atTitleSearch(term);
  const key=searchText(term);
  const joined=compact(key);
  const words=key.split(' ');
  const latin=transliterate(key);
  const joinedLatin=compact(latin);
  const latinWords=latin.split(' ');
  const paddedKey=` ${key} `;
  const prefixes=words.map(word=>` ${word}`);
  const wholeWords=prefixes.map(prefix=>`${prefix} `);
  const containsWords=(padded:string)=>wholeWords.every(word=>padded.includes(word));
  const wantsVersion=version.test(key);
  const requested=detectEffects ? processing(key) : {tags:[],rest:''};
  const base=requested.tags.length && requested.rest ? buildSearch(requested.rest,false) : undefined;
  const requestedEffects=(row:SearchEntry)=>requested.tags.length>0 && requested.tags.every(tag=>row.effects.includes(tag));
  const matchesArtist=(name?:string)=>!!key && !!name && compact(searchText(name))===joined;

  const fuzzy=words.length<=8 && joined.length>=5 && joined.length<=64 && words.some(w=>w.length>=4) && !/\d/.test(joined);
  function nearbyWords(row:SearchEntry) {
    if (!fuzzy) return 0;
    const tokens=row.words??=`${row.title} ${row.artist} ${row.credits}`.trim().split(/ +/).slice(0,40);
    if (tokens.length<words.length) return 0;
    const used:number[]=[];
    let errors=0;
    for (const word of words) {
      let at=-1,best=3;
      for (let i=0;i<tokens.length;i++) {
        if (used.includes(i)) continue;
        if (word===tokens[i]) {at=i;best=0;break;}
        const edits=typoDistance(word,tokens[i]);
        if (edits && edits<best) {at=i;best=edits;}
      }
      if (at<0 || (errors+=best)>(joined.length>=9 ? 2 : 1)) return 0;
      used.push(at);
    }
    if (!errors) return 0;
    const titleWords=row.title ? row.title.split(' ').length : 0;
    return (used.every(i=>i<titleWords) ? 102 : 98)-errors;
  }

  function looseScore(row:SearchEntry) {
    const {shortArtist:artist,shortCredits:credits,shortTitle:title}=row;
    if (joined.length<3) return 0;
    if (title===joined) return 136;
    if (artist && (artist+title===joined || title+artist===joined) ||
        credits && (credits+title===joined || title+credits===joined)) return 148;
    const byArtist=Math.max(typoScore(joined,artist,113),typoScore(joined,credits,113));
    if (byArtist) return byArtist;
    const byTitle=typoScore(joined,title,110);
    if (byTitle) return byTitle;
    const pair=Math.max(
      artist ? typoScore(joined,artist+title,114) || typoScore(joined,title+artist,114) : 0,
      credits ? typoScore(joined,credits+title,114) || typoScore(joined,title+credits,114) : 0);
    if (pair) return pair;
    if (joined.length>=4 && (artist.includes(joined) || credits.includes(joined) || title.includes(joined))) return 80;
    return 0;
  }

  function textScore(row:Candidate):number {
    if (!key) return 0;
    const cached=entry(row);
    const title=cached.title;
    const artist=cached.rawArtist || !row.handle ? cached.artist : searchText(row.handle);
    const credits=cached.rawCredits ? cached.credits : artist;
    const pair=`${artist} ${title}`;
    const text=credits===artist ? pair : `${pair} ${credits}`;
    if (artist===key || credits===key) return 145;
    if (cached.shortArtist===joined || cached.shortCredits===joined) return 143;
    const exact=pair===key || `${title} ${artist}`===key || `${credits} ${title}`===key || `${title} ${credits}`===key;
    if (exact) return 150;
    const penalty=(!wantsVersion && cached.version ? 35 : 0) + ((row.durationMs ?? 0)>900_000 ? 20 : 0);
    if (title===key) return 140-penalty;
    if (matchesArtist(row.handle)) return 138;
    const loose=looseScore(cached);
    if (loose>=136) return loose-penalty;
    if (words.length>1 && (pair.startsWith(key) || `${credits} ${title}`.startsWith(key))) return 115-penalty;
    const paddedTitle=` ${title} `;
    if (paddedTitle.includes(paddedKey)) return 105-penalty;
    if (words.length>1 && containsWords(paddedTitle)) return 104-penalty;
    const padded=` ${text} `;
    if (containsWords(padded)) return 95-penalty;
    if (prefixes.every(prefix=>padded.includes(prefix))) return 80-penalty;
    if (latin.length>=3 && (latin!==key || /[а-я]/.test(text))) {
      const alias=transliterate(text);
      if (joinedLatin && transliterate(cached.shortArtist)===joinedLatin) return 130;
      if (transliterate(title)===latin || alias===latin) return 120-penalty;
      if (latinWords.every(word=>alias.includes(word))) return Math.max(loose,70)-penalty;
    }
    if (loose) return loose-penalty;
    const nearby=nearbyWords(cached);
    if (nearby) return nearby-penalty;
    if (title.length>=3 && paddedKey.includes(` ${title} `)) return 40;
    return 0;
  }

  function score(row:Candidate):number {
    if(atTitle) {
      const match=atTitle.score(row);
      return match ? 120+10*match : 0;
    }
    const literal=textScore(row);
    if (!requested.tags.length || !requestedEffects(entry(row))) return literal;
    // Match equivalent spellings (e.g. speedup / sped up / ускоренная).
    return Math.max(literal,base ? base.score(row) : 105);
  }

  function priority(row:Candidate,match:number) {
    if (match<=0) return 0;
    const cached=entry(row);
    if (base && !cached.effects.length && (cached.title===key || match===150)) return 4;
    if (requestedEffects(cached)) return 3;
    return cached.effects.length ? 1 : 2;
  }

  function original(row:Candidate) {
    const cached=entry(row);
    if (cached.effects.length || cached.version && cached.title!==key || repost.test(cached.title)) return false;
    return !row.url || !row.artist || !uploadCredit({artist:row.artist,title:row.title,url:row.url,credits:row.credits})?.reupload;
  }

  function rank<T extends Candidate>(rows:T[],originals=false) {
    if(atTitle) return atTitle.rank(rows);
    if (!key) return rows.slice();
    return rows.map(row=>{
      const match=score(row);
      const cached=entry(row);
      const literal=match>=120 || match>0 && containsWords(` ${cached.title} ${cached.artist} ${cached.credits} `);
      let group=priority(row,match);
      let quality=0;
      if (originals && group===2 && !wantsVersion && !requested.tags.length) {
        if (cached.version && cached.title!==key && match!==150) group=1;
        const handle=row.handle || row.url?.match(/^https:\/\/soundcloud\.com\/([\w-]+)\//)?.[1];
        if (!original(row) && !repost.test(key)) quality=-1;
        else if (match!==145 && match!==143 && (row.isrc || handle && (matchesArtist(handle) || compact(searchText(handle))===cached.shortArtist))) quality=1;
      }
      return {row,match,group,literal,quality};
    }).sort((a,b)=>b.group-a.group || Number(b.literal)-Number(a.literal) || b.match-a.match || b.quality-a.quality).map(item=>item.row);
  }

  function inLibrary(row:Candidate, extra=''):boolean {
    if(atTitle) return !!atTitle.score(row);
    if (!key) return !term.trim() || `${row.artist} ${row.title} ${extra}`.includes(term.trim());
    const cached=entry(row);
    if (requestedEffects(cached) && (!base || base.inLibrary(row,extra))) return true;
    if (cached.extra!==extra || cached.text===undefined) {
      cached.extra=extra;
      cached.text=`${cached.title} ${cached.artist} ${cached.credits} ${extra ? searchText(extra) : ''}`;
      cached.alias=undefined;
    }
    const text=cached.text;
    if (words.every(word=>text.includes(word))) return true;
    if (cached.shortArtist===joined || cached.shortCredits===joined || looseScore(cached) || nearbyWords(cached)) return true;
    if (latin.length<3 || (key===latin && !/[а-я]/.test(text))) return false;
    const alias=cached.alias??=transliterate(text);
    return latinWords.every(word=>alias.includes(word)) || compact(alias).includes(joinedLatin);
  }
  return {key,rank,score,matchesArtist,inLibrary,atTitle,original,wantsVersion:wantsVersion || !!requested.tags.length,
    alternative:latin!==key && latin.length>=3 && latin.length<=200 ? latin : undefined};
}
