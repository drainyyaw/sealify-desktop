export const effects = {
  auto:'Автомикс', crossfade:'Плавный', bass:'Бас', echo:'Эхо', filter:'Фильтр',
  vinyl:'Винил', reverb:'Реверберация', beat:'По ритму',
} as const;
export const descriptions:Record<Effect,string> = {
  auto:'Выбирает переход по ритму и громкости двух фрагментов.',
  crossfade:'Один трек плавно уступает место другому.',
  bass:'Передаёт низкие частоты второму треку в середине перехода.',
  echo:'Повторяет уходящий звук с затуханием.',
  filter:'Приглушает высокие частоты и раскрывает их на новом треке.',
  vinyl:'Замедляет первый трек, как при остановке пластинки.',
  reverb:'Оставляет короткий объёмный хвост первого трека.',
  beat:'Совмещает близкие темпы. При неясном ритме — плавный переход.',
};
export const curves = {power:'Ровная мощность',linear:'Линейная',smooth:'Мягкая S'} as const;
export type Effect = keyof typeof effects;
type Timing = {durationMs:number;fadeInMs?:number};
export const stems={full:'Весь трек',vocals:'Вокал',instrumental:'Инструментал'} as const;
export type Stem=keyof typeof stems;
type Parts={stemOut?:Stem;stemIn?:Stem};
export const isolated=(mode?:Stem)=>mode==='vocals' || mode==='instrumental';
export const needsStems=(r:Parts)=>isolated(r.stemOut) || isolated(r.stemIn);
function parts({stemOut,stemIn}:Parts):Parts {
  return {...(isolated(stemOut) && {stemOut}),...(isolated(stemIn) && {stemIn})};
}
export type Recipe = Timing & Parts & {effect:Effect; intensity:number; curve:keyof typeof curves; trimMs:number; cueMs:number};
export type Options = Recipe & {enabled:boolean; manual:boolean; preserveAlbum:boolean; silence:boolean; matchLevel:boolean; sync:boolean;preservePitch:boolean;tempoLimit:number};
export type Pair = Recipe & {from:string;to:string;label:string};
export type FlowState = {options:Options;pairs:Pair[]};
export const defaults:Options = {enabled:false,manual:true,preserveAlbum:true,silence:true,matchLevel:true,sync:true,preservePitch:true,tempoLimit:8,
  effect:'auto',durationMs:6000,intensity:75,curve:'power',trimMs:0,cueMs:0};
export const seconds=(ms:number)=>`${(ms/1000).toLocaleString('ru-RU',{maximumFractionDigits:2})} с`;
export const incomingMs=(r:Timing)=>r.fadeInMs ?? r.durationMs;
export const spanMs=(r:Timing)=>Math.max(r.durationMs,incomingMs(r));
export function fadeLabel(r:Timing & Parts) {
  const times=incomingMs(r)===r.durationMs ? seconds(r.durationMs) : `A ${seconds(r.durationMs)} · B ${seconds(incomingMs(r))}`;
  return needsStems(r) ? `${times} · ${stems[r.stemOut??'full']} → ${stems[r.stemIn??'full']}` : times;
}
export const clipLength=18000;
export function recipe(r:Recipe):Recipe {
  const {effect,durationMs,fadeInMs,intensity,curve,trimMs,cueMs}=r;
  return {effect,durationMs,...(fadeInMs!==undefined && {fadeInMs}),intensity,curve,trimMs,cueMs,...parts(r)};
}
function valid(r:Recipe) {
  return r && Object.hasOwn(effects,r.effect) && Object.hasOwn(curves,r.curve) &&
    [r.stemIn,r.stemOut].every(mode=>mode===undefined || typeof mode==='string' && Object.hasOwn(stems,mode)) &&
    [r.durationMs,r.intensity,r.trimMs,r.cueMs].every(Number.isSafeInteger) &&
    r.durationMs>=500 && r.durationMs<=12000 && r.intensity>=0 && r.intensity<=100 &&
    (r.fadeInMs===undefined || Number.isSafeInteger(r.fadeInMs) && r.fadeInMs>=500 && r.fadeInMs<=12000) &&
    r.trimMs>=0 && r.trimMs<=86400000 && r.cueMs>=0 && r.cueMs<=86400000;
}
export function readFlow(json:string|null):FlowState {
  const state:FlowState={options:{...defaults},pairs:[]};
  if (!json) return state;
  try {
    const {options,pairs}=JSON.parse(json);
    if (valid(options)) {
      Object.assign(state.options,recipe(options),{trimMs:0,cueMs:0});
      delete state.options.fadeInMs;
      for (const key of ['enabled','manual','preserveAlbum','silence','matchLevel','sync','preservePitch'] as const) {
        if (typeof options[key]==='boolean') state.options[key]=options[key];
      }
      if (Number.isInteger(options.tempoLimit) && options.tempoLimit>=1 && options.tempoLimit<=8) state.options.tempoLimit=options.tempoLimit;
    }
    if (Array.isArray(pairs)) state.pairs=pairs.filter(p=>valid(p) && typeof p.from==='string' && typeof p.to==='string' &&
      p.from!==p.to && typeof p.label==='string').slice(0,128).map((p:Pair)=>({from:p.from,to:p.to,label:p.label,...recipe(p)}));
  } catch {}
  return state;
}

type Track={id:string;artist:string;durationMs?:number;cloud?:{albumTitle?:string;upc?:string}};
export function recipeFor(state:FlowState, a:Track, b:Track, manual=false) {
  const o=state.options;
  if (!o.enabled || a.id===b.id || (manual && !o.manual)) return;
  const custom=state.pairs.find(p=>p.from===a.id && p.to===b.id);
  if (custom) return custom;
  const sameAlbum=a.cloud?.upc && b.cloud?.upc ? a.cloud.upc===b.cloud.upc :
    a.cloud?.albumTitle && a.cloud.albumTitle===b.cloud?.albumTitle && a.artist===b.artist;
  if (o.preserveAlbum && sameAlbum) return;
  return o;
}

export type ClipData={token:number; levels:number[];durationMs?:number;offsetMs:number};
export type StemLevels={vocals:number[];instrumental:number[]};
export type Analysis=ClipData & {period:number;phase:number;first:number;last:number;energy:number;split?:StemLevels};
export type Transition=Timing & Parts & {effect:Exclude<Effect,'auto'>;curve:Recipe['curve'];intensity:number;rate:number;balance:number;clipOut?:number;clipIn?:number;preservePitch?:boolean;beatStart?:number};
export type Plan={start:number;cue:number;transition:Transition};

export function analyse(clip:ClipData):Analysis {
  const v=clip.levels;
  const peak=v.reduce((a,b)=>Math.max(a,b),0);
  const gate=Math.max(0.002,peak*0.028);
  let first=0,last=v.length;
  while (first<last && v[first]<gate) first++;
  while (last>first && v[last-1]<gate) last--;
  if (last===first) {first=0;last=v.length;}
  const energy=Math.sqrt(v.reduce((sum,x)=>sum+x*x,0)/Math.max(1,last-first));
  const hits=v.map((x,i)=>Math.max(0,x-(v[i-1]??0)-energy*0.12));
  let best=0.27, lag=0, phase=0;
  for(let n=33;n<=90 && n*4<=v.length;n++) {
    let dot=0,a=0,b=0;
    for(let i=n;i<hits.length;i++) {
      dot+=hits[i]*hits[i-n];a+=hits[i]**2;b+=hits[i-n]**2;
    }
    const score=dot/Math.sqrt(a*b+1e-12);
    if (score>best+0.015) {best=score;lag=n;}
  }
  if (lag) {
    const phases=new Float64Array(lag);
    hits.forEach((h,i)=>phases[i%lag]+=h);
    phase=phases.indexOf(Math.max(...phases))*10;
  }
  return {...clip,period:lag*10,phase,first:first*10,last:last*10,energy};
}

export function planFlow(a:Track,b:Track,r:Recipe,o:Options,left?:Analysis,right?:Analysis,manual=false):Plan | undefined {
  const end=a.durationMs || left?.durationMs || 0;
  const length=b.durationMs || right?.durationMs || 0;
  if (!end && !manual) return;
  let cut=end-r.trimMs, cue=r.cueMs;
  if (o.silence && !r.trimMs && left && !manual) cut=Math.min(cut,left.offsetMs+left.last+40);
  if (o.silence && !cue && right) cue=Math.max(0,right.offsetMs+right.first-40);
  const room=length ? Math.floor((length-cue)/2) : Infinity;
  const duration=Math.floor(Math.min(r.durationMs,manual ? Infinity : cut/2,room));
  if (duration<150) return;
  const fades=r.fadeInMs===undefined ? {} : {fadeInMs:Math.min(r.fadeInMs,room)};
  const ratio=left?.period && right?.period ? left.period/right.period : 0;
  const beats=ratio>=1-o.tempoLimit/100 && ratio<=1+o.tempoLimit/100;
  let effect=r.effect;
  if (effect==='auto') {
    if (beats && o.sync && !manual) effect='beat';
    else if (left && right && left.energy>0.02 && right.energy>0.02) {
      effect=left.period && right.period ? 'echo' : left.energy>right.energy*1.7 ? 'filter' : 'bass';
    } else effect='crossfade';
  }
  if (effect==='beat' && (!beats || manual)) effect='crossfade';
  let rate=1;
  if (effect==='beat' && left && right) {
    rate=ratio;
    cut-=Math.ceil(duration*Math.max(0,rate-1));
    const start=cut-duration;
    const phase=left.offsetMs+left.phase-(right.offsetMs+right.phase-cue)*rate;
    cut-=Math.round(((start-phase)%left.period+left.period)%left.period);
  }
  if (!manual && cut<duration) return;
  const balance=o.matchLevel && left?.energy && right?.energy ? Math.min(.5,Math.max(-.5,(right.energy-left.energy)/(right.energy+left.energy))) : 0;
  const tracks={...parts(r),...(isolated(r.stemOut) && left?.split && {clipOut:left.token}),...(isolated(r.stemIn) && right?.split && {clipIn:right.token})};
  const start=Math.max(0,cut-duration);
  const lock=effect==='beat' && rate!==1 && o.preservePitch && left;
  if(lock && start<lock.offsetMs){effect='crossfade';rate=1;}
  const beat=lock && effect==='beat' ? {preservePitch:true,beatStart:start-lock.offsetMs,clipOut:lock.token} : {};
  return {start,cue,transition:{effect,durationMs:duration,...fades,...tracks,...beat,curve:r.curve,intensity:r.intensity,rate,balance}};
}
