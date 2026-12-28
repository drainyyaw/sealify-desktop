<script lang="ts" module>
  import type { Filters } from './TrackFilters';
  const saved=new WeakMap<object,Filters>();
</script>

<script lang="ts">
  import { onDestroy,setContext,untrack,type Snippet } from 'svelte';
  import Play from '@lucide/svelte/icons/play';
  import type { Session,Song } from './Session.svelte';
  import type { CloudTrack } from './SoundCloud';
  import type { QueueSource } from './IntelligentQueue';
  import { emptyFilters,trackMatcher,trackId,trackSelection,type Track,type TrackSelection } from './TrackFilters';
  import TrackFilters from './TrackFilters.svelte';

  let {player,items,source,scope,children}:{player:Session;items:Song[]|CloudTrack[];source?:QueueSource;scope?:object;children:Snippet<[boolean]>}=$props();
  const collection=untrack(()=>scope ?? items);
  let filters=$state(untrack(()=>saved.get(collection)) ?? emptyFilters());
  const match=$derived(trackMatcher(filters,player));
  const shown=$derived(match ? items.filter(match) : items);
  const ids=$derived(match && new Set(shown.map(trackId)));
  setContext<TrackSelection>(trackSelection,{get ids(){return ids;}});
  onDestroy(()=>{
    if(match)saved.set(collection,$state.snapshot(filters));
    else saved.delete(collection);
  });
  export function include(id:string){if(ids && !ids.has(id))filters=emptyFilters();}
  export function active(){return !!match;}
  function listen(){
    if(!source)return;
    const origin={...source,title:`${source.title} · Найденные`,key:`filtered:${source.key ?? source.title}`};
    if(shown.every((item:Track):item is CloudTrack=>'url' in item))player.startCollection(shown,origin);
    else if(shown.every((item:Track):item is Song=>'id' in item))player.startSongs(shown,origin);
  }
</script>

<TrackFilters bind:filters total={items.length} found={shown.length} ready={player.counts.ready}>
  {#if source && shown.some(item=>'url' in item ? player.canPlay(item) : !item.cloud || player.canPlay(item.cloud))}
    <button type="button" class="listen" aria-label="Слушать найденные" title="Слушать найденные" onclick={listen}><Play /><span>Слушать найденные</span></button>
  {/if}
</TrackFilters>
{@render children(!!match)}

<style>
  .listen{background:var(--accent-soft);color:var(--accent-ink);border-radius:2rem;font-size:.89rem;font-weight:700;padding:0 .95rem;height:2.55rem}
  .listen :global(svg){width:1.1rem;height:1.1rem;fill:currentColor}.listen:hover{background:var(--tint)}
  @container(max-width:45rem){.listen span{display:none}.listen{padding:0;width:2.55rem}}
</style>
