import type { Mix } from './Mixes';
import { Recommendations } from './Recommendations';
import { discoveryContext } from './DiscoveryContext';
import type { QueueSource } from './IntelligentQueue';
import type { Session } from './Session.svelte';
import type { CloudTrack } from './SoundCloud';

export class MixFeed {
  readonly mix: Mix;
  readonly source: QueueSource;
  readonly tracks = $state<CloudTrack[]>([]);
  private recommendations: Recommendations;
  private request?: AbortController;
  loading = $state(false);
  error = $state(false);
  done = $state(false);

  constructor(mix: Mix) {
    this.mix = mix;
    const key='mix:'+mix.cover;
    this.source={kind:'mix',key,title:mix.title,suggestions:{key,originals:new Set(mix.tracks.map(t=>t.url))}};
    this.tracks.push(...mix.tracks.map(track => ({...track})));
    this.recommendations = new Recommendations(mix.tracks);
  }

  cancel() {
    this.request?.abort();
    this.request = undefined;
    this.loading = false;
  }

  why(url:string){return this.recommendations.why(url);}

  reset(){
    this.cancel();
    this.tracks.splice(this.mix.tracks.length);
    this.recommendations=new Recommendations(this.mix.tracks);
    this.done=this.error=false;
  }

  async more(player:Session,tags:string[]) {
    if (!player.discoverySettings.enabled || this.loading || this.done) return;
    const request = this.request = new AbortController();
    this.loading = true;
    this.error = false;
    try {
      const context=discoveryContext(player,this.mix.tracks,[this.mix.genre,...tags].join(' '),false,'mix:'+this.mix.cover);
      const rows = await this.recommendations.next(this.tracks, request.signal,context);
      if (request.signal.aborted) return;
      this.tracks.push(...rows);
      this.done = !this.recommendations.hasMore(this.tracks);
      return rows;
    } catch {
      if (!request.signal.aborted) this.error = true;
    } finally {
      if (request === this.request) {
        this.loading = false;
        this.request = undefined;
      }
    }
  }
}
