import type { CloudTrack } from './SoundCloud';
import { directProviders, identity, mainArtist, musicServices, playableSource, sourceOf, type DefaultSource } from './Catalog.ts';
import { playerMatch, queuePlayer } from './ServicePlayers.ts';
import { MemoryCache } from './MemoryCache.ts';
import { completeReference, findAlternatives, findSongUpload, releaseMatch } from './ReleaseSources.ts';
import { soundCloudDetails } from './TrackInfo.ts';

const recent = new MemoryCache<CloudTrack[]>(256,180_000);
const credits = (track:CloudTrack) => ({...track,artist:track.credits || track.artist});

export function rememberStreams(tracks:CloudTrack[]) {
  for (const track of tracks) {
    if (track.fromLikes || !track.durationMs || !playableSource(track)) continue;
    const key=identity(credits(track));
    const rows=recent.get(key) ?? [];
    recent.set(key,[track,...rows.filter(row=>row.url!==track.url)].slice(0,12));
  }
}

export function knownStreams(track:CloudTrack, candidates:CloudTrack[] = []) {
  if (track.fromLikes || !track.durationMs) return [];
  const wanted=credits(track);
  const bySource=new Map<string,Map<string,CloudTrack>>();
  for (const row of [...candidates,...(recent.get(identity(wanted)) ?? [])]) {
    if (row.url===track.url || row.fromLikes || !playableSource(row)) continue;
    const source=row.catalog?.provider ?? 'soundcloud';
    if (!bySource.has(source)) bySource.set(source,new Map());
    const group=bySource.get(source)!;
    if (!group.has(row.url)) group.set(row.url,row);
  }
  return [...bySource.values()].flatMap(rows=>releaseMatch(wanted,track.albumTitle ?? '',[...rows.values()]) ?? []);
}

export async function preferredStream(track:CloudTrack,preference:DefaultSource,signal:AbortSignal,candidates:CloudTrack[]=[]) {
  if (signal.aborted || preference==='all' || track.fromLikes || sourceOf(track)===preference || !track.durationMs) return;
  const known=knownStreams(track,candidates).find(t=>sourceOf(t)===preference);
  if (known) return known;
  const wanted=credits(track);
  const album=track.albumTitle ?? '';
  const service=musicServices.find(s=>s===preference);
  if (service) {
    const row=await playerMatch(wanted,service,signal);
    return row && queuePlayer(row) ? row : undefined;
  }
  if (preference==='soundcloud') return findSongUpload(wanted,album,signal);
  const provider=directProviders.find(s=>s===preference);
  if (!provider) return;
  let result:CloudTrack|undefined;
  await findAlternatives(mainArtist(wanted),album,[{...wanted,id:track.url,number:1,disc:1}],signal,(_,row)=>result=row,'track',[provider]);
  return result;
}

export class PlaybackSources {
  readonly tried=new Set<string>();
  private controller=new AbortController();
  private options:CloudTrack[]=[];
  private searching?:Promise<void>;
  private wake?:()=>void;
  private done=false;
  private attempts=0;

  async prefer(track:CloudTrack,preference:DefaultSource,candidates:CloudTrack[]) {
    const signal=AbortSignal.any([this.controller.signal,AbortSignal.timeout(6000)]);
    if (signal.aborted) return;
    const selected=await Promise.race([preferredStream(track,preference,signal,candidates).catch(()=>undefined),
      new Promise<undefined>(resolve=>signal.addEventListener('abort',()=>resolve(undefined),{once:true}))]);
    if (!signal.aborted) return selected;
  }

  cancel() {this.controller.abort();this.wake?.();}

  private async discover(original:CloudTrack,signal:AbortSignal) {
    let track=credits(original);
    if (!track.durationMs && !track.catalog) {
      const details=await soundCloudDetails({kind:'track',url:track.url,id:track.widgetId}).catch(()=>null);
      if (details?.durationMs && details.url===track.url) track={...track,durationMs:details.durationMs};
    }
    if (!track.durationMs) track=await completeReference(track,signal).catch(()=>track);
    if (signal.aborted || !track.durationMs) return;
    const offer=(row?:CloudTrack)=>{
      if (!row || signal.aborted || this.tried.has(row.url) || (!playableSource(row) && !queuePlayer(row))) return;
      this.options.push(row);
      this.wake?.();
    };
    const wanted={...track,id:track.url,number:1,disc:1};
    const album=track.albumTitle ?? '';
    const providers=directProviders.filter(provider=>provider!==track.catalog?.provider);
    const widgets=(['vk','ytmusic'] as const).filter(service=>service!==track.catalog?.provider &&
      !(service==='ytmusic' && track.catalog?.provider==='youtube'));
    await Promise.allSettled([
      ...providers.map(source=>findAlternatives(mainArtist(track),album,[wanted],signal,(_,row)=>offer(row),'track',[source])),
      ...(track.catalog ? [findSongUpload(wanted,album,signal).then(offer)] : []),
      ...widgets.map(service=>playerMatch(wanted,service,signal).then(offer)),
    ]);
  }

  async next(track:CloudTrack,candidates:CloudTrack[]) {
    if (track.fromLikes || !track.title.trim() || !track.artist.trim() || this.controller.signal.aborted || this.attempts++>=3) return;
    this.tried.add(track.url);
    const known=knownStreams(track,candidates).find(row=>!this.tried.has(row.url));
    if (known) { this.tried.add(known.url);return known; }
    if (!this.searching) {
      const signal=AbortSignal.any([this.controller.signal,AbortSignal.timeout(12_000)]);
      const finish=()=>{this.done=true;this.wake?.();};
      signal.addEventListener('abort',finish,{once:true});
      this.searching=this.discover(track,signal).then(finish,finish);
    }
    while (!this.controller.signal.aborted) {
      const next=this.options.shift();
      if (next) {
        if (this.tried.has(next.url)) continue;
        this.tried.add(next.url);
        return next;
      }
      if (this.done) return;
      await new Promise<void>(resolve=>{this.wake=resolve;});
    }
  }
}
