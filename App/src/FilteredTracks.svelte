<script lang="ts" module>
  import type { Filters } from './TrackFilters';
  const saved=new WeakMap<object,Filters>();
</script>

<script lang="ts">
  import { onDestroy,setContext,tick,untrack,type Snippet } from 'svelte';
  import Play from '@lucide/svelte/icons/play';
  import type { PlaybackList,Session,Song } from './Session.svelte';
  import type { CloudTrack } from './SoundCloud';
  import type { QueueSource } from './IntelligentQueue';
  import { emptyFilters,trackView,trackId,trackSelection,type Track,type TrackSelection } from './TrackFilters';
  import TrackFilters from './TrackFilters.svelte';
  import { popularityContext,type PopularityContext } from './Popularity';

  let {player,items,source,scope,playlist=false,children}:{player:Session;items:Song[]|CloudTrack[];source?:QueueSource;scope?:object;playlist?:boolean;children:Snippet<[boolean,boolean]>}=$props();
  const collection=untrack(()=>scope ?? items);
  let filters=$state(untrack(()=>saved.get(collection)) ?? emptyFilters());
  const view=$derived(trackView<Track>(items,filters,player,t=>t,playlist?'playlist':'library'));
  const shown=$derived(view.items);
  setContext<PopularityContext>(popularityContext,{get view(){return view.popularity;}});
  const sorted=$derived(!!filters.order);
  const ids=$derived(view.filtered||sorted ? new Set(shown.map(trackId)) : undefined);
  const listenLabel=$derived(view.filtered?'Слушать найденные':'Слушать по порядку');
  const playback=$derived.by(():PlaybackList|undefined=>{
    if(!source || !sorted && !view.filtered)return;
    const origin={...source,title:`${source.title} · ${view.filtered?'Найденные':'По порядку'}`,key:`filtered:${source.key ?? source.title}`,sorted};
    if(shown.every((item):item is CloudTrack=>'url' in item))return {tracks:shown,source:origin};
    if(shown.every((item):item is Song=>'id' in item))return {songs:shown,source:origin};
  });
  let reveal:((id:string)=>void)|undefined;
  const current=$derived(playlist && player.current?.id);
  const canJump=$derived(current && items.some(item=>trackId(item)===current));
  async function jump(panel:HTMLElement){
    if(!current)return;
    const id=current;
    include(id);
    await tick();
    const active=panel.closest('.openedPlaylist')?.querySelector('.track.current');
    if(active)active.scrollIntoView({block:'center'});
    else reveal?.(id);
  }
  setContext<TrackSelection>(trackSelection,{
    registerReveal(fn){reveal=fn;return ()=>{if(reveal===fn)reveal=undefined;};},
    get ids(){return ids;},get sorted(){return sorted;},get playback(){return sorted ? playback : undefined;}
  });
  onDestroy(()=>{
    if(view.filtered||sorted)saved.set(collection,$state.snapshot(filters));
    else saved.delete(collection);
  });
  export function include(id:string){if(ids && !ids.has(id))filters={...emptyFilters(),order:filters.order};}
  export function active(){return view.filtered;}
  function listen(){
    if(!playback)return;
    if('tracks' in playback)player.startCollection(playback.tracks,playback.source);
    else player.startSongs(playback.songs,playback.source);
  }
</script>

<TrackFilters bind:filters total={items.length} found={shown.length} ready={player.counts.ready} popularity={view.popularity}
  {playlist} jump={canJump?jump:undefined} label={playlist?'Поиск в плейлисте':undefined}>
  {#if source && shown.some(item=>'url' in item ? player.canPlay(item) : !item.cloud || player.canPlay(item.cloud))}
    <button type="button" class="listen" aria-label={listenLabel} title={listenLabel} onclick={listen}><Play /><span>{listenLabel}</span></button>
  {/if}
</TrackFilters>
{@render children(view.filtered,sorted)}

<style>
  .listen{background:var(--accent-soft);color:var(--accent-ink);border-radius:2rem;font-size:.89rem;font-weight:700;padding:0 .95rem;height:2.55rem}
  .listen :global(svg){width:1.1rem;height:1.1rem;fill:currentColor}.listen:hover{background:var(--tint)}
  @container(max-width:57rem){.listen span{display:none}.listen{padding:0;width:2.55rem}}
</style>
