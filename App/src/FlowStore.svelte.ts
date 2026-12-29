import { invoke } from '@tauri-apps/api/core';
import { analyse, clipLength, isolated, needsStems, planFlow, readFlow, recipe, recipeFor,
  type Analysis, type ClipData, type FlowState, type Options, type Pair, type Recipe, type StemLevels, type Transition } from './Flow';
import type { Session, Song } from './Session.svelte';
import type { TrackInfo } from './TrackInfo';

type PairAnalysis={left:Analysis;right:Analysis};

export class FlowStore {
  state=$state.raw<FlowState>(readFlow(null));
  options=$derived(this.state.options);
  pairs=$derived(this.state.pairs);
  private pairIndex=$derived(new Map(this.pairs.map(p=>[`${p.from}\0${p.to}`,p])));
  error=$state('');
  editor=$state.raw<{a?:TrackInfo;b?:TrackInfo}>();
  private prepared=$state.raw<{key:string;data?:PairAnalysis}>();
  private pending=new Map<string,Promise<Analysis>>();
  private cache=new Map<string,Analysis>();
  private separated=new WeakMap<Analysis,StemLevels>();
  private job=Date.now();
  private preparing?:AbortController;

  private writes=Promise.resolve();
  private persisted=this.state;
  ready=$state(false);

  async load() {
    try {this.persisted=this.state=readFlow(await invoke<string|null>('flow_settings'));}
    catch {this.error='Не удалось прочитать настройки переходов.';}
    finally {this.ready=true;}
  }

  update(changes:Partial<Options>,pairs=this.pairs) {
    if (!this.ready) return;
    const state=this.state={options:{...this.options,...changes},pairs};
    this.error='';
    this.writes=this.writes.then(async()=>{
      if (this.state!==state) return;
      try {
        await invoke('flow_settings',{settings:JSON.stringify(state)});
        this.persisted=state;
      } catch {
        if (state!==this.state) return;
        this.state=this.persisted;
        this.error='Не удалось сохранить переходы на компьютере.';
      }
    });
    return this.writes;
  }

  find(a:string,b:string) {return this.pairIndex.get(`${a}\0${b}`);}
  remove(p:Pair) {this.update({},this.pairs.filter(x=>x!==p));}
  async save(a:TrackInfo,b:TrackInfo,r:Recipe,data?:PairAnalysis) {
    if (!this.ready) return false;
    const pair={from:a.id,to:b.id,label:`${a.title} → ${b.title}`, ...recipe(r)};
    const others=this.pairs.filter(p=>p.from!==a.id || p.to!==b.id);
    if (others.length>=128) {this.error='Сохранено 128 переходов. Удалите один из них.';return false;}
    await this.update({enabled:true},[pair,...others]);
    if (!this.error && data) {
      this.preparing?.abort();
      const key=this.key(a,b,r);
      this.prepared={key,data};
      void this.prepareBeatForPair(a,b,r,data,key);
    }
    return !this.error;
  }

  open(player:Session,a:TrackInfo|undefined=player.current,b?:TrackInfo) {
    if (!a && player.queue.length) a=player.songById(player.queue[0]);
    if (!a) a=player.songs.find(t=>player.flowSource(t));
    if (!b && a) {
      if (a.id===player.current?.id) b=player.upcoming[0];
      else {
        const index=player.queue.indexOf(a.id);
        if (index>=0 && index+1<player.queue.length) b=player.songById(player.queue[index+1]);
      }
    }
    this.editor={a,b};
  }

  private clip(player:Session,item:TrackInfo,offsetMs:number) {
    const source=player.flowSource(item);
    if (!source) return Promise.reject(new Error('Для сведения нужна доступная аудиозапись.'));
    const key=JSON.stringify([source,offsetMs]);
    const cached=this.cache.get(key);
    if (cached) return Promise.resolve(cached);
    const job=this.pending.get(key);
    if (job) return job;
    const task=invoke<ClipData>('flow_clip',{source,offsetMs}).then(data=>{
      if (!data?.levels?.length) throw new Error('Нет данных для предпрослушивания.');
      const result=analyse({...data,offsetMs});
      this.cache.set(key,result);
      while (this.cache.size>4) {
        const oldest=this.cache.keys().next().value!;
        const token=this.cache.get(oldest)!.token;
        const pair=this.prepared?.data;
        if (pair && (token===pair.left.token || token===pair.right.token)) this.prepared=undefined;
        this.cache.delete(oldest);
      }
      return result;
    }).finally(()=>this.pending.delete(key));
    this.pending.set(key,task);
    return task;
  }

  async analysePair(player:Session,a:TrackInfo,b:TrackInfo,r:Recipe):Promise<PairAnalysis> {
    const duration=a.durationMs || (await this.clip(player,a,0)).durationMs;
    if (!duration) throw new Error('Не удалось определить длительность первого трека.');
    const [left,right]=await Promise.all([
      this.clip(player,a,Math.max(0,duration-r.trimMs-clipLength)),
      this.clip(player,b,Math.max(0,r.cueMs-2000)),
    ]);
    return {left,right};
  }

  async split(clip:Analysis,signal:AbortSignal):Promise<Analysis> {
    signal.throwIfAborted();
    const ready=clip.split ?? this.separated.get(clip);
    if (ready) return {...clip,split:ready};
    const job=++this.job;
    const cancel=()=>void invoke('cancel_flow_stems',{job}).catch(()=>{});
    signal.addEventListener('abort',cancel,{once:true});
    try {
      const [vocals,instrumental]=await invoke<[number[],number[]]>('flow_stems',{token:clip.token,job});
      signal.throwIfAborted();
      if (![vocals,instrumental].every(levels=>levels.length===clip.levels.length && levels.every(v=>Number.isFinite(v) && v>=0))) {
        throw new Error('Не удалось прочитать разделённые дорожки.');
      }
      const split={vocals,instrumental};
      this.separated.set(clip,split);
      return {...clip,split};
    } finally {signal.removeEventListener('abort',cancel);}
  }

  private key(a:TrackInfo,b:TrackInfo,r:Recipe) {
    const {sync,preservePitch,tempoLimit,silence}=this.options;
    return JSON.stringify([a.id,b.id,a.durationMs,b.durationMs,r.trimMs,r.cueMs,r.durationMs,r.effect,r.stemOut,r.stemIn,sync,preservePitch,tempoLimit,silence]);
  }

  async prepareBeat(plan:Transition) {
    if (plan.preservePitch) await invoke('flow_beat',{token:plan.clipOut,plan});
  }

  private async prepareBeatForPair(a:TrackInfo,b:TrackInfo,r:Recipe,data:PairAnalysis,key:string) {
    const plan=planFlow(a,b,r,this.options,data.left,data.right);
    if (!plan?.transition.preservePitch) return;
    try {await this.prepareBeat(plan.transition);}
    catch {
      if (this.prepared?.key===key) this.error='Не удалось подстроить темп. Треки будут сведены плавно.';
    }
  }

  prepare(player:Session,a:Song,b:Song) {
    const r=recipeFor(this.state,a,b);
    if (!r || !a.durationMs || a.durationMs-r.trimMs-player.position>(needsStems(r)?60000:32000)) return;
    if (!needsStems(r) && r.effect!=='auto' && r.effect!=='beat' && !this.options.silence && !this.options.matchLevel) return;
    const key=this.key(a,b,r);
    if (this.prepared?.key===key) return;
    this.preparing?.abort();
    const controller=this.preparing=new AbortController();
    this.prepared={key};
    void this.analysePair(player,a,b,r).then(async data=>{
      const {signal}=controller;
      if (signal.aborted || this.prepared?.key!==key) return;
      const [left,right]=await Promise.all([
        isolated(r.stemOut) ? this.split(data.left,signal) : data.left,
        isolated(r.stemIn) ? this.split(data.right,signal) : data.right,
      ]);
      if (!signal.aborted && this.prepared?.key===key) {
        this.prepared={key,data:{left,right}};
        await this.prepareBeatForPair(a,b,r,{left,right},key);
      }
    }).catch(()=>{
      if (!controller.signal.aborted && needsStems(r) && this.prepared?.key===key) {
        this.error='Не удалось разделить дорожки. Для этой пары будет использовано обычное сведение.';
      }
    });
  }

  plan(a:Song,b:Song,manual=false,override?:Recipe) {
    const r=override ?? recipeFor(this.state,a,b,manual);
    if (!r) return;
    const data=this.prepared?.key===this.key(a,b,r) ? this.prepared.data : undefined;
    return planFlow(a,b,r,this.options,data?.left,data?.right,manual);
  }
}
