import { searchText, typoDistance } from './SearchText.ts';

const en="`qwertyuiop[]asdfghjkl;'zxcvbnm,.";
const ru='ёйцукенгшщзхъфывапролджэячсмитьбю';
const keys=new Map<string,string>();
for (let i=0;i<en.length;i++) {
  keys.set(en[i],ru[i]);
  keys.set(ru[i],en[i]);
}

// Keep punctuation keys until after decoding (e.g. , = б, . = ю, ; = ж).
// Avoid changing a plausible stage name solely because it has few vowels.
function readability(word:string) {
  const russian=/[а-яё]/.test(word);
  const letters=word.replace(/[^a-zа-яё]/g,'');
  const vowels=letters.match(russian ? /[аеёиоуыэюя]/g : /[aeiou]|y(?![a-z])/g)?.length ?? 0;
  const common=russian ? /ст|но|то|на|ен|ов|ни|ра|во|ко|ро|по|пр|ос|ер|ре|ли|ор|ка|ет|ки|мо|те|де|ри|та|ит|ан|ин|ис|ал|ол|не|за|ом|ло|со|ве|ва|ар|гр|лу|лю|бо|ми|ск|тр|ле|ви|ак|ая|ие|ть|ый|ой/g :
    /th|he|in|er|an|re|on|at|en|nd|ti|es|or|te|of|ed|is|it|al|ar|st|to|nt|ng|se|ha|as|ou|io|le|ve|co|me|de|hi|ri|ro|ic|ne|ea|ra|ce|li|ch|ll|be|ma|si|lo|el|we|ho|la|sh|ck|ie|ee|ay|yo|qu|ig|ly|oo|ai|ey/g;
  let score=Math.min(3,letters.match(common)?.length ?? 0);
  if (!vowels) score-=3;
  else if (vowels/letters.length<.2 || vowels/letters.length>.75) score--;
  if (russian ? /^[ыъь]|[йьъ]{2}|[жшчщ]ы|[чщ][яю]|[аеиоуыэюяё][ьъ]|щ[вдзкмптфшщ]|[бвгджзклмнпрстфхцчшщ]{5}|щ$/.test(letters) : /[jqxz]{2}|q(?!u)|[bcdfghjklmnpqrstvwxz]{5}|[bcdfghjklmnpqrstvwxz]j$/.test(letters)) score-=2;
  if (/[\[\]`,;]|\.[a-z]|цуу|[щъы]щ|[кгвлдт]кк$|кы|гы|хы/.test(word)) score-=2;
  return score;
}

export function layoutQuery(input:string) {
  const value=input.trim().toLowerCase();
  if (value.length<3 || value.length>120 || /[@:/\\#?=&]|\bwww\.|\.(?:com|ru|org|net|io|mp3|wav|flac)\b/i.test(value)) return;
  const tokens=value.split(/(\s+|[-—–]+)/);
  let gain=0;
  const options=tokens.map(word=>{
    if (!/^(?:[a-z`\[\];',.]+|[а-яё]+)$/.test(word)) return;
    const other=Array.from(word,c=>keys.get(c)).join('');
    const before=readability(word),after=readability(other);
    const delta=after-before;
    if (word.length>=3) gain+=delta;
    return {other,before,after,delta};
  });
  const map=(strong:boolean)=>tokens.map((word,i)=>{
    const item=options[i];
    if (!item) return word;
    const {other,before,after,delta}=item;
    const likely=word.length>=3 && after>=1 && before<=0 && delta>=4;
    const short=word.length<=3 && /^(?:я|в|и|к|у|с|о|а|из|на|по|от|the|in|of|to|a|i)$/.test(other);
    const inPhrase=gain>=4 && (short || after>=0 && (delta>=0 || word.length===3 && delta>=-1 && options[i-2]?.other==='и'));
    if (strong && !likely && !inPhrase) return word;
    return other;
  }).join('');
  const best=map(true);
  const alternate=best===value ? map(false) : best;
  if (alternate===value || !/[a-zа-яё]{3}/.test(alternate)) return;
  return {term:alternate,confident:best!==value,plausible:gain>0 && value.length>=4};
}

type Spelling={artist?:string;title:string;credits?:string};

export function nearbyQuery(term:string,rows:readonly Spelling[]) {
  if (term.length>100 || /[@:/\\#?=&]/.test(term)) return;
  const key=searchText(term).replaceAll(' ','');
  if (key.length<8 || key.length>64) return;
  let distance=3;
  const found=new Map<string,string>();
  for (const row of rows) {
    for (const name of [row.artist,row.credits,row.title]) {
      if (!name || name.length>100 || /[@:/\\#?=&]/.test(name)) continue;
      const text=searchText(name);
      const candidate=text.replaceAll(' ','');
      if (candidate===key) return;
      if (candidate.startsWith(key) || Math.abs(candidate.length-key.length)>2) continue;
      const edits=typoDistance(key,candidate);
      if (!edits || edits>distance || edits===2 && key.length<12) continue;
      if (edits<distance) found.clear();
      distance=edits;
      found.set(candidate,name.trim());
    }
  }
  if (found.size===1) return found.values().next().value;
}

export function artistShortcut(input:string) {
  if (/^(?:говно|ujdyj)$/i.test(input.trim())) return 'nefudrr';
}

export function searchQuery(input:string,known:readonly Spelling[]=[],mode:'catalog'|'local'='local') {
  const handle=artistShortcut(input);
  if (handle) return handle;
  const layout=layoutQuery(input);
  const term=layout && (layout.confident || layout.term==='nefudrr' ||
    known.some(row=>[row.artist,row.title].some(name=>name?.toLowerCase()===layout.term))) ? layout.term : input;
  if (mode==='catalog' && term===input) return input;
  return nearbyQuery(term,known) ?? term;
}
