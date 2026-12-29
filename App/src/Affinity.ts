import { compareWaves, harmonicMatch, similarity, type Acoustics } from './Acoustics.ts';
import { defaults, rejectedKey, type Profile } from './RecommendationOptions.ts';
import { searchText, modification } from './SearchText.ts';
import { performers, uploadCredit } from './UploadCredit.ts';
import type { CloudTrack } from './SoundCloud.ts';

export type Discovery='balanced'|'sound'|'explore';
export const modes={balanced:'Баланс',sound:'По звуку',explore:'Открытия'} as const;
export type Context={mode:Discovery; tags?:string; liked?:ReadonlySet<string>; recent?:ReadonlySet<string>;
  profile?:Profile; scope?:string; memory?:ReadonlyMap<string,number>; saved?:ReadonlySet<string>;
  likedTrackArtists?:ReadonlySet<string>; together?:ReadonlyMap<string,number>};
export type Match={score:number; reasons:string[]; anchor?:string; audio:boolean;related:boolean};
const compact=(value:string)=>searchText(value).replaceAll(' ','');
export const owner=(track:CloudTrack)=>track.url.match(/^https:\/\/soundcloud\.com\/([\w-]+)\//)?.[1]??'';
const split=/\s*(?:,|;|\s(?:&|x|×|и|feat\.?|ft\.?)\s)\s*/iu;
const credit=/(?:^|[\s([|])(feat(?:uring)?|ft|with|prod(?:uced)?(?:\s+by)?|beat by|фит|прод|бит)\.?[:\s]+([^()[\]{}|]+?)(?=\s+(?:feat(?:uring)?|ft|prod(?:uced)?|beat by|фит|прод|бит)\.?[:\s]|[()[\]{}|]|$)/giu;
const names=(s:string)=>s.split(split).map(compact).filter(n=>n && !/^(?:wav|mp3|ogg|flac|unknown|variousartists)$/.test(n));
export function primary(t:CloudTrack){return names(performers(t))[0]||owner(t);}
export function recordingKey(t:CloudTrack){
  const raw=uploadCredit(t)?.title ?? t.title;
  const title=searchText(raw.replace(/(?:^|[\s([])(?:feat(?:uring)?|ft|prod(?:uced by)?|фит|прод)\.?\s+[^)\]]+[)\]]?/giu,' '));
  return `${primary(t)}:${title}`;
}

const styles:Record<string,string[]>={
  'саундтрек':['ost','soundtrack','саундтрек'],
  'pluggnb':['pluggnb','plugg n b','плагнб'], 'dark plugg':['dark plugg','darkplugg','дарк плаг'],
  'plugg':['plugg','плаг'], 'jugg':['jugg','джагг'], 'rage':['rage','рейдж'], 'jerk':['jerk','jerk rap','джерк'],
  'drain':['drain','drain gang','дрейн'], 'slung':['slung','сланг рэп'], 'digicore':['digicore','диджикор'],
  'cloud rap':['cloud rap','cloudrap','клауд рэп'], 'hip-hop':['hip hop','hiphop','rap','рэп'],
  'trap':['trap','трэп','трап'], 'drill':['drill','дрилл'], 'phonk':['phonk','фонк'], 'hyperpop':['hyperpop','хайперпоп'],
  'ambient':['ambient','эмбиент'], 'R&B':['r b','rnb','rhythm and blues'], 'lo-fi':['lo fi','lofi','лоу фай'],
  'indie':['indie','инди'], 'rock':['rock','рок'], 'metal':['metal','метал'], 'pop':['pop','поп'],
  'house':['house','хаус'], 'techno':['techno','техно'], 'drum & bass':['dnb','drum and bass','drum bass','днб'],
  'garage':['ukg','garage','uk garage'], 'shoegaze':['shoegaze','шугейз'], 'soul':['soul','соул'], 'jazz':['jazz','джаз'],
};
const moods:Record<string,string[]>={
  'меланхолия':['sad','sadness','lonely','melancholy','emo','грусть','грустный','тоска','одиночество'],
  'спокойствие':['chill','soft','relax','calm','peaceful','спокойный','спокойствие','чилл','тихо'],
  'драйв':['energetic','hype','aggressive','hard','rage','gym','драйв','агрессия','кач','тренировка'],
  'мрачное':['dark','evil','gloomy','darkplugg','дарк','мрачный','тьма'],
  'мечтательное':['dreamy','dream','ethereal','atmospheric','атмосферный','мечты','воздушный'],
  'ночное':['night','midnight','ночь','ночной','ночью'], 'светлое':['sunny','happy','uplifting','лето','радость'],
};
function labels(text:string,vocabulary:Record<string,string[]>){
  return Object.keys(vocabulary).filter(key=>vocabulary[key].some(word=>text.includes(` ${word} `)));
}
export function features(track:CloudTrack,audio?:Acoustics,tags='',themes:string[]=[]) {
  const parsed=uploadCredit(track),title=parsed?.title ?? track.title;
  const people=names(parsed?.artist || track.credits?.trim() || track.artist), producers:string[]=[];
  for(const m of title.matchAll(credit)){
    const group=/^(?:prod|beat|прод|бит)/i.test(m[1]) ? producers : people;
    group.push(...names(m[2]));
  }
  const text=` ${searchText([tags,track.genre,track.tags,title].join(' '))} `;
  const genres=labels(text,styles);
  const custom=track.genre && searchText(track.genre);
  if(custom && !genres.includes(custom) && !['music','all','other','музыка'].includes(custom))genres.push(custom);
  const bpm=track.bpm ?? audio?.bpm;
  const account=owner(track);
  const profileOnly=!parsed && !track.credits?.trim() ? account : '';
  return {track,title,reupload:!!parsed?.reupload,profileOnly,people,producers,artist:people[0]||account,genres,moods:labels(text,moods),themes,
    version:modification(track),audio,bpm:bpm && bpm>=40 && bpm<=240 ? bpm : undefined};
}
type Features=ReturnType<typeof features>;
const common=(a:string[],b:string[])=>a.find(x=>b.includes(x));
export function tempoDistance(a:number,b:number) {
  const ratio=Math.abs(Math.log2(a/b));
  return Math.min(ratio,Math.abs(1-ratio));
}

function compare(a:Features,b:Features,mode:Discovery,p:Profile) {
  const signals:{points:number;label:string}[]=[];
  let score=0;
  function add(points:number,label:string){score+=points;if(points>0)signals.push({points,label});}
  const same=!!a.artist && a.artist===b.artist;
  if(same)add((mode==='explore'?1:mode==='sound'?3:6)*p.artist/40,'тот же исполнитель');
  else if(a.profileOnly && a.profileOnly===b.profileOnly &&
    (a.artist===compact(a.profileOnly) || b.artist===compact(a.profileOnly)))add(2*p.artist/40,'тот же профиль SoundCloud');
  if(a.track.albumTitle && b.track.albumTitle && compact(a.track.albumTitle)===compact(b.track.albumTitle) &&
    (same || /\b(?:OST|soundtrack)\b|саундтрек/iu.test(a.track.albumTitle)))add(6*p.genre/90,`общий релиз: ${a.track.albumTitle}`);
  const person=common(a.people.slice(1),b.people) || common(b.people.slice(1),a.people);
  if(person && (person!==a.artist || !same))add(6*p.guests/70,`общий участник: ${person}`);
  const producer=common(a.producers,b.producers);
  if(producer)add(6*p.guests/70,`продюсер: ${producer}`);
  const genre=common(a.genres,b.genres);
  if(genre)add((genre==='hip-hop'?1.5:5)*p.genre/90,`жанр: ${genre}`);
  const mood=common(a.moods,b.moods);
  if(mood)add(4*p.mood/80,`настроение: ${mood}`);
  if(p.lyrics && p.text){
    const shared=a.themes.filter(t=>b.themes.includes(t));
    if(shared.length)add(p.text*(.06+.02*shared.length),`темы текста: ${shared.join(', ')}`);
  }
  if(a.version && a.version===b.version)add(2,`версия: ${a.version}`);
  else if(b.version && !a.version)score-=2;
  if(p.originals && (b.reupload || b.version || /\b(?:remix|cover|edit|live|instrumental)\b|ремикс|кавер/iu.test(b.title)))score-=8;
  const sound=(mode==='sound'?1.9:1)*p.sound/90;
  if(a.bpm && b.bpm){
    const d=tempoDistance(a.bpm,b.bpm);
    if(d<.11)add(sound*(4-25*d),`темп ≈ ${Math.round(a.bpm)} и ${Math.round(b.bpm)} BPM`);
    else if(d>.28)score-=1.5*sound;
  }
  const wave=sound && a.audio && b.audio && compareWaves(a.audio,b.audio);
  if(wave){
    add(sound*(wave.dynamics-.62)*12,'похожая динамика');
    if(wave.tone!==undefined)add(sound*(wave.tone-.65)*12,'близкий баланс баса и верхов');
    if(p.neural){
      const timbre=similarity(a.audio?.embedding,b.audio?.embedding);
      if(timbre!==undefined)add(sound*(timbre-.80)*25,'близкий тембр');
    }
    if(p.harmony && a.audio?.harmony && b.audio?.harmony){
      const h=harmonicMatch(a.audio.harmony,b.audio.harmony);
      if(h.label)add(sound*4,`тональности: ${h.label}`);
      if(h.chroma!==undefined)add(sound*(h.chroma-.84)*10,'близкий набор нот');
      if(h.bass!==undefined)add(sound*(h.bass-.75)*7,'похожие басовые ноты');
      if(h.intervals!==undefined)add(sound*(h.intervals-.7)*6,'похожие интервалы');
    }
  }
  const related=signals.some(s=>s.points>=1);
  if(a.track.durationMs && b.track.durationMs){
    const d=Math.abs(Math.log(a.track.durationMs/b.track.durationMs));
    if(d<.22)add(1-d*4,'похожая длительность');
  }
  return {score,signals,audio:!!wave,anchor:a.title,related};
}

export function allowed(track:CloudTrack,context:Context,now=Date.now()){
  const p=context.profile??defaults;
  if(!p.enabled || track.fromLikes)return false;
  if(p.excludeReuploads && uploadCredit(track)?.reupload)return false;
  if(p.excludePlayed && context.recent?.has(track.url))return false;
  if(p.excludeSaved && (context.saved?.has(track.url)||context.liked?.has(track.url)))return false;
  if(p.learning && context.memory?.has(rejectedKey(context.scope??'',track.url)))return false;
  return !p.newOnly || !!track.released && track.released<=now && now-track.released<=90*86400000;
}

export function affinity(seeds:Features[],candidate:Features,context:Context,votes=0):Match {
  const {mode,profile:p=defaults}=context;
  const pairs=seeds.map(a=>compare(a,candidate,mode,p)).sort((a,b)=>b.score-a.score);
  const best=pairs[0];
  const signals=best?.signals??[];
  let score=(best?.score??0)+.23*(pairs[1]?.score??0)+.12*(pairs[2]?.score??0);
  const {url}=candidate.track;
  const evidence=(points:number,label:string)=>{score+=points;signals.push({points,label});};
  if(votes>0)evidence(Math.min(18,votes+(votes>7?2:0))*(mode==='sound' ? .65 : 1),votes>7?'несколько связей SoundCloud':'похожие записи SoundCloud');
  const overlap=context.together?.get(url);
  if(overlap)evidence(Math.min(5,1.5+overlap),'встречается в пересекающихся плейлистах');
  if(p.artist && context.likedTrackArtists?.has(candidate.artist))evidence(1.25*p.artist/40,'исполнитель трека из «Любимых»');
  if(p.learning && context.memory){
    const taste=(context.memory.get('song:'+url)??0)*.55+(context.memory.get('artist:'+candidate.artist.slice(0,128))??0)*.4;
    if(taste>0)evidence(Math.min(8,taste),'по твоим оценкам и прослушиваниям');
    else score+=Math.max(-10,taste);
  }
  if(!candidate.track.catalog && candidate.track.plays!==undefined){
    const popularity=Math.min(1,Math.log10(1+candidate.track.plays)/7);
    if(p.popularity && popularity>.25)evidence(4*p.popularity/100*popularity,'популярность на SoundCloud');
    if(p.underground && popularity<.7)evidence(6*(1-popularity),'мало прослушиваний');
  }
  if(context.liked?.has(url))score+=mode==='explore'?-5:1;
  if(context.recent?.has(url))score-=mode==='explore'?7:3;
  if(candidate.artist && !seeds.some(s=>s.artist===candidate.artist) && score>2 && p.novelty)
    evidence((mode==='explore'?4:1.25)*p.novelty/100,'новый исполнитель для подборки');
  const reasons=signals.sort((a,b)=>b.points-a.points).map(s=>s.label);
  return {score,reasons,anchor:best?.related?best.anchor:undefined,audio:best?.audio??false,related:!!(best?.related||votes||overlap)};
}
