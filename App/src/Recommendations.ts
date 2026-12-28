import { invoke } from '@tauri-apps/api/core';
import { artistFeed } from './Artists.ts';
import { artistSounds } from './ArtistSounds.ts';
import { mainArtist, normalize, playableSource } from './Catalog.ts';
import { affinity, allowed, features, owner, primary, recordingKey, type Context, type Match } from './Affinity.ts';
import { defaults } from './RecommendationOptions.ts';
import { uploadCredit } from './UploadCredit.ts';
import { analyseThemes, knownThemes } from './LyricThemes.ts';
import { analyseAudio, knownAudio } from './Acoustics.ts';
import { MemoryCache } from './MemoryCache.ts';
import type { CloudTrack, SearchHit } from './SoundCloud.ts';

const relatedCache = new MemoryCache<SearchHit[]>(96, 300_000);
async function related(url: string) {
  const cached = relatedCache.get(url);
  if (cached) return cached;
  const rows = await invoke<SearchHit[]>('related_tracks', { url });
  if(!Array.isArray(rows))throw Error('Нет данных SoundCloud');
  relatedCache.set(url, rows);
  return rows;
}

async function recordings(handle: string, signal: AbortSignal) {
  const feed = await artistFeed({ name: handle, handle });
  signal.throwIfAborted();
  if (feed.handle !== handle) return [];
  const budget=AbortSignal.any([signal,AbortSignal.timeout(feed.tracks.length ? 3600 : 8500)]);
  const sounds = await artistSounds(feed, budget).catch(error => {
    if (!feed.tracks.length) throw error;
    return [];
  });
  const byURL=new Map(sounds.map(t=>[t.url,t]));
  for(const t of feed.tracks) byURL.set(t.url,{...byURL.get(t.url),...t});
  return [...byURL.values()];
}

export type Options=Context & {library?:CloudTrack[];offline?:ReadonlySet<string>};
type Sources={related:typeof related;recordings:typeof recordings};
const eligible=(track:CloudTrack)=>!track.fromLikes && !track.url.startsWith('local:');
const spaced=<T>(items:T[],limit:number)=>items.length<=limit?items:
  Array.from({length:limit},(_,i)=>items[Math.floor(i*(items.length-1)/(limit-1))]);

async function yieldToUI(signal:AbortSignal){
  const {scheduler}=globalThis as typeof globalThis & {scheduler?:{yield?:()=>Promise<void>}};
  if(scheduler?.yield)await scheduler.yield();
  else await new Promise(resolve=>setTimeout(resolve,0));
  signal.throwIfAborted();
}

function shortlist(tracks:CloudTrack[],limit:number) {
  const byArtist=new Map<string,CloudTrack[]>();
  for(const track of tracks){
    const artist=primary(track)||track.url;
    const rows=byArtist.get(artist)??[];
    rows.push(track);byArtist.set(artist,rows);
  }
  const result:CloudTrack[]=[];
  for(let i=0;result.length<Math.min(limit,tracks.length);i++){
    for(const rows of byArtist.values())if(rows[i]){
      result.push(rows[i]);if(result.length===limit)break;
    }
  }
  return result;
}

export class Recommendations {
  private readonly handles: Set<string>;
  private readonly uploaders = new Set<string>();
  private readonly seedArtists: Set<string>;
  private readonly seeds:CloudTrack[];
  private readonly matches=new Map<string,Match>();
  private readonly metadata=new Map<string,CloudTrack>();
  private readonly authors:string[];
  private readonly seedUrls:Set<string>;
  private libraryLoaded=false;
  private readonly typical: number;
  private readonly visited = new Set<string>();
  private readonly loaded = new Set<string>();
  private readonly votes = new Map<string, number>();
  private readonly artists = new Map<string, number>();
  private readonly pool = new Map<string, CloudTrack>();
  private readonly sources:Sources;

  constructor(seeds: CloudTrack[], sources:Sources = { related, recordings }) {
    this.sources = sources;
    const sample=spaced(seeds.filter(t=>!t.fromLikes),64);
    const representatives=spaced(sample,18);
    const selected=new Set(representatives);
    this.seeds=shortlist([...representatives,...sample.filter(t=>!selected.has(t))],18);
    this.seedUrls=new Set(seeds.map(t=>t.url));
    this.handles = new Set(this.seeds.filter(eligible).map(owner).filter(Boolean));
    this.seedArtists=new Set(this.seeds.map(primary));
    for(const t of this.seeds)if(uploadCredit(t)?.reupload)this.uploaders.add(owner(t));
    this.authors=[...new Set(this.seeds.filter(eligible).map(t=>{
      const parsed=uploadCredit(t);
      return parsed?.reupload ? parsed.lead : t.catalog ? mainArtist(t) : '';
    })
      .filter(n=>n && n.length<=120 && !/[\\/:@]/.test(n)))].slice(0,4);
    const lengths = this.seeds.flatMap(track => track.durationMs || []).sort((a,b) => a-b);
    this.typical = lengths[Math.floor(lengths.length / 2)] || 150_000;
  }

  why(url:string){return this.matches.get(url);}

  private async take(visible:CloudTrack[],signal:AbortSignal,options:Options) {
    const p=options.profile??defaults;
    const urls=new Set<string>(), ids=new Set<string>(), codes=new Set<string>(), titles=new Set<string>();
    let since=performance.now();
    for(const t of visible){
      urls.add(t.url);
      if(t.widgetId)ids.add(t.widgetId);
      if(t.isrc)codes.add(t.isrc.toUpperCase());
      titles.add(recordingKey(t));
      if(performance.now()-since>=4){await yieldToUI(signal);since=performance.now();}
    }
    const duplicate=(t:CloudTrack)=>urls.has(t.url)||titles.has(recordingKey(t))||
      !!(t.widgetId && ids.has(t.widgetId) || t.isrc && codes.has(t.isrc.toUpperCase()));
    const pool:CloudTrack[]=[];
    for(const track of this.pool.values()){
      if(duplicate(track)||!allowed(track,options))this.pool.delete(track.url);
      else pool.push(track);
    }
    if(!pool.length || !this.seeds.length)return [];
    const offline=(t:CloudTrack)=>!!options.offline?.has(t.url);
    const seeds=this.seeds.map(t=>this.metadata.get(t.url)??t);
    const audio=(t:CloudTrack)=>p.sound?knownAudio(t,offline(t),p):undefined;
    const describe=(t:CloudTrack,tags='')=>features(t,audio(t)??undefined,tags,
      p.lyrics && p.text?knownThemes(t.url,p.onlineLyrics):undefined);
    const profile=()=>seeds.map(t=>describe(t,options.tags));
    const rank=async(anchors:ReturnType<typeof profile>)=>{
      const rows=[];
      for(const track of pool){
        const candidate=describe(track);
        const match=affinity(anchors,candidate,options,this.unrelatedUpload(track)?0:this.votes.get(track.url));
        rows.push({track,match,artist:candidate.artist||track.url});
        if(performance.now()-since>=4){await yieldToUI(signal);since=performance.now();}
      }
      return rows;
    };
    const initial=(await rank(profile())).sort((a,b)=>b.match.score-a.match.score);
    const available=(t:CloudTrack)=>!!p.sound && !!(offline(t)||t.waveform) && audio(t)===undefined;
    const audioSeeds=seeds.filter(available).slice(0,4);
    const canMeasure=new Set(seeds.filter(t=>available(t)||audio(t)).map(offline));
    const candidates=shortlist(initial.map(r=>r.track).filter(t=>available(t)&&canMeasure.has(offline(t))),options.mode==='sound'?16:10);
    const jobs=[...audioSeeds,...candidates];
    const attempted=new Set<string>();
    const deadline=AbortSignal.any([signal,AbortSignal.timeout(offline(seeds[0]) && (p.neural||p.harmony)?6500:3500)]);
    const worker=async()=>{
      while(jobs.length && !deadline.aborted){
        const t=jobs.shift()!;
        attempted.add(t.url);
        await analyseAudio(t,offline(t),deadline,p).catch(()=>{});
      }
    };
    const tasks=jobs.length?[worker(),worker(),worker()]:[];
    if(p.lyrics && p.text)tasks.push(analyseThemes(seeds,initial.map(row=>row.track),p.onlineLyrics,signal));
    await Promise.all(tasks);
    signal.throwIfAborted();
    const rescored=tasks.length ? await rank(profile()) : initial;
    signal.throwIfAborted();
    const ranked=rescored.filter(row=>{
      if(row.match.related)return true;
      if(attempted.has(row.track.url) || !available(row.track) || !canMeasure.has(offline(row.track)))
        this.pool.delete(row.track.url);
      return false;
    });
    const page:CloudTrack[]=[];
    const counts=new Map<string,number>();
    const anchors=new Set<string>();
    let last=visible.length?primary(visible[visible.length-1]):'';
    const variety=.4+p.experiment*.015;
    const weight=(row:typeof ranked[number])=>row.match.score-variety*((counts.get(row.artist)??0)*4+
      (last===row.artist?8:0)+(row.match.anchor && anchors.has(row.match.anchor)?2:0));
    while(ranked.length && page.length<8){
      const best=ranked.reduce((a,b)=>weight(a)>=weight(b)?a:b);
      ranked.splice(ranked.indexOf(best),1);
      const {track,artist,match}=best;
      this.pool.delete(track.url);
      if(duplicate(track))continue;
      titles.add(recordingKey(track));
      if(track.widgetId)ids.add(track.widgetId);
      if(track.isrc)codes.add(track.isrc.toUpperCase());
      counts.set(artist,(counts.get(artist)??0)+1);
      if(match.anchor)anchors.add(match.anchor);
      last=artist;
      this.matches.set(track.url,match);
      page.push({...track});
    }
    return page;
  }

  private unrelatedUpload(track:CloudTrack){
    const handle=owner(track);
    return !!handle && this.handles.has(handle) && (this.uploaders.has(handle) || uploadCredit(track)?.reupload) &&
      !this.seedArtists.has(primary(track));
  }

  private add(track:CloudTrack){
    if(!track.title || track.fromLikes || this.seedUrls.has(track.url) || this.matches.has(track.url) ||
      /\b(?:type beat|sample pack|snippet|preview)\b/i.test(track.title) ||
      track.durationMs && (track.durationMs<30_000 || track.durationMs>this.typical*3))return;
    if(this.pool.size<384 || this.pool.has(track.url))this.pool.set(track.url,track);
  }

  hasMore(visible: CloudTrack[]) {
    return this.pool.size > 0 || this.authors.length>0 || this.handles.size>0 && visible.some(t => eligible(t) && owner(t) && !this.visited.has(t.url)) ||
      [...this.handles, ...this.artists.keys()].some(handle => !this.loaded.has(handle));
  }

  async next(visible: CloudTrack[], signal: AbortSignal, options:Options={mode:'balanced'}) {
    signal.throwIfAborted();
    if(!this.seeds.length || options.profile?.enabled===false)return [];
    if(!this.libraryLoaded){
      for(const track of options.library??[])this.add(track);
      this.libraryLoaded=true;
    }
    const seen=new Set(visible.map(t=>t.url));
    let failed = false;
    for (let pass = 0; pass < 2; pass++) {
      const batch:CloudTrack[]=[];
      if(this.handles.size)for(const rows of [this.seeds,visible]){
        for(const t of rows){
          if(batch.length===2)break;
          if(eligible(t)&&owner(t)&&!this.visited.has(t.url)&&batch[0]?.url!==t.url)batch.push(t);
        }
      }
      const names=batch.length && !this.uploaders.size ? [] : this.authors.slice(0,2);
      const [lists,profiles]=await Promise.all([
        Promise.allSettled(batch.map(track=>this.sources.related(track.url))),
        Promise.allSettled(names.map(name=>artistFeed({name}))),
      ]);
      signal.throwIfAborted();
      this.authors.splice(0,names.length);
      profiles.forEach((profile,i)=>{
        if(profile.status==='rejected'){
          if(!this.uploaders.size){failed=true;this.authors.push(names[i]);}
          return;
        }
        if(normalize(profile.value.name)===normalize(names[i]) && profile.value.handle)this.handles.add(profile.value.handle);
      });
      lists.forEach((list, i) => {
        if (list.status === 'rejected') { failed = true; return; }
        this.visited.add(batch[i].url);
        const voted=new Set<string>();
        list.value.forEach(({url, handle}, rank) => {
          if (seen.has(url)||voted.has(url)) return;
          voted.add(url);
          const points = (this.seedUrls.has(batch[i].url) ? 5 : 3) + 2 / (rank + 1);
          this.votes.set(url, (this.votes.get(url) ?? 0) + points);
          this.artists.set(handle, (this.artists.get(handle) ?? 0) + points);
        });
      });

      const fresh = [...this.handles].filter(handle => !this.loaded.has(handle))
        .sort((a,b)=>Number(this.uploaders.has(a))-Number(this.uploaders.has(b)));
      const neighbours = [...this.artists.keys()].filter(handle => !this.loaded.has(handle))
        .sort((a,b) => this.artists.get(b)! - this.artists.get(a)!);
      const handles = [...new Set([...(options.mode==='explore'?[]:fresh.slice(0,1)), ...neighbours, ...fresh])].slice(0,2);
      if (this.pool.size < 24 || fresh.length) {
        const catalogues = await Promise.allSettled(handles.map(handle => this.sources.recordings(handle, signal)));
        signal.throwIfAborted();
        catalogues.forEach((catalogue, i) => {
          if (catalogue.status === 'rejected') { failed = true; return; }
          const handle = handles[i];
          this.loaded.add(handle);
          for (const track of catalogue.value) {
            if (owner(track) !== handle || !playableSource(track) || track.fromLikes) continue;
            if(this.seedUrls.has(track.url)){this.metadata.set(track.url,track);continue;}
            if(this.unrelatedUpload(track))continue;
            if (!this.handles.has(handle) && !this.votes.has(track.url)) continue;
            this.add(track);
          }
        });
      }
      const page = await this.take(visible,signal,options);
      if (page.length) return page;
      if (failed) throw new Error('Не удалось загрузить похожие треки.');
      if (!batch.length && !handles.length && !names.length) break;
    }
    return [];
  }
}
