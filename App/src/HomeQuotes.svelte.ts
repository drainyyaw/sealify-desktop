import { cachedLyrics, lookupHomeLyrics, lyricsQuery, onLyricsSaved, parseSheet, quoteLines, type Sheet } from './Lyrics';
import type { Session } from './Session.svelte';

function sample<T>(items:T[],count:number) {
  for(let i=0;i<Math.min(count,items.length);i++) {
    const j=i+Math.floor(Math.random()*(items.length-i));
    [items[i],items[j]]=[items[j],items[i]];
  }
  return items.slice(0,count);
}

export class HomeQuotes {
  current=$state.raw<{id:string;text:string}>();
  fallback=$state(0);
  private opening=true;
  private likes=new Set<string>();
  private ready=new Map<string,string[]>();
  private missed=new Map<string,number>();
  private preferred?:string;
  private refillAfter=0;
  private refill?:()=>void;
  revision=$state(0);

  listen() {
    return onLyricsSaved(id=>{
      if(!this.likes.delete(id)) return;
      this.ready.delete(id);
      this.missed.delete(id);
      if(this.current?.id===id) this.current=undefined;
      this.revision++;
    });
  }

  private show(id:string) {
    if(this.opening) return;
    const lines=this.ready.get(id)!;
    const text=lines.shift()!;
    lines.push(text);
    this.current={id,text};
  }

  next() {
    this.opening=false;
    const ids=[...this.ready.keys()];
    const index=this.current ? ids.indexOf(this.current.id) : -1;
    if(ids.length) this.show(ids[(index+1)%ids.length]);
    else this.fallback++;
    this.refill?.();
  }

  start(player:Session,ids:string[]) {
    const additions=ids.filter(id=>!this.likes.has(id));
    if(additions.length) this.preferred=this.likes.size || additions.length===1 ? additions.at(-1) : undefined;
    this.likes=new Set(ids);
    for(const cache of [this.ready,this.missed]) {
      for(const id of cache.keys()) if(!this.likes.has(id)) cache.delete(id);
    }
    if(this.preferred && !this.likes.has(this.preferred)) this.preferred=undefined;
    if(this.current && !this.ready.has(this.current.id)) this.current=undefined;
    if(!this.current && this.ready.size) this.show(this.ready.keys().next().value!);
    if(!ids.length) return;

    let stopped=false, busy=false, online=false;
    const accept=async(id:string,sheet?:Sheet|null)=>{
      const lines=sheet ? await parseSheet(sheet).then(quoteLines).catch(()=>[]) : [];
      if(stopped) return;
      if(lines.length) {
        const short=lines.filter(text=>text.length<=44);
        this.ready.set(id,sample(short.length>=2 ? short : lines,16));
        if(!this.current || this.preferred===id) this.show(id);
        if(this.ready.size>8) {
          const oldest=[...this.ready.keys()].find(key=>key!==this.current?.id)!;
          this.ready.delete(oldest);
        }
      } else this.missed.set(id,Date.now()+600_000);
      if(this.preferred===id) this.preferred=undefined;
    };
    const fill=async()=>{
      const now=Date.now();
      if(stopped || busy || (!this.preferred && (this.ready.size>=8 || now<this.refillAfter))) return;
      busy=true;
      try {
        const candidates=sample(ids.filter(id=>id!==this.preferred && !this.ready.has(id) && (this.missed.get(id)??0)<=now),12);
        if(this.preferred) candidates.unshift(this.preferred);
        if(!candidates.length) return;
        const publicIds:string[]=[];
        const target=Math.max(3,Math.min(8,this.ready.size+1));
        for(const id of candidates) {
          const sheet=await cachedLyrics(id).catch(()=>null);
          if(stopped) return;
          const song=player.songById(id);
          if(!sheet && song && lyricsQuery(song)) publicIds.push(id);
          else await accept(id,sheet);
          if(stopped || this.ready.size>=target || now<this.refillAfter) break;
        }
        for(const id of publicIds.slice(0,3)) {
          if(stopped || (this.ready.size>=target && id!==this.preferred)) break;
          const song=player.songById(id);
          const query=song && lyricsQuery(song);
          if(!query) continue;
          online=true;
          const result=await lookupHomeLyrics(query).catch(()=>null);
          online=false;
          if(stopped) return;
          await accept(id,result && !('genius' in result) ? result : null);
        }
      } finally {
        busy=false;
        if(!stopped) this.refillAfter=Date.now()+30_000;
      }
    };
    this.refill=()=>void fill();
    const timer=window.setTimeout(()=>void fill(),120);
    return ()=>{
      stopped=true;
      clearTimeout(timer);
      this.refill=undefined;
      if(online) void lookupHomeLyrics(null).catch(()=>{});
    };
  }
}
