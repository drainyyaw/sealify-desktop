<script lang="ts" generics="T">
  import { getContext, onMount, untrack, type Snippet } from 'svelte';
  import type { PlaybackList } from './Session.svelte';
  import { orderedProjection,projectTracks,trackSelection,type Links,type TrackSelection } from './TrackFilters';

  let {items:source, keyOf, children, links:sourceLinks, compact=false, disabled=false}:{
    items:T[]; keyOf:(item:T)=>string|T; children:Snippet<[T,number,PlaybackList?]>;
    links?:Links; compact?:boolean; disabled?:boolean;
  }=$props();
  const selection=getContext<TrackSelection|undefined>(trackSelection);
  onMount(()=>selection?.registerReveal?.(id=>reveal(source.findIndex(item=>keyOf(item)===id))));
  const view=$derived.by(()=>{
    const ids=selection?.ids;
    if(ids && selection?.sorted)return orderedProjection(source,keyOf,ids);
    return projectTracks(source,ids ? item=>ids.has(String(keyOf(item))) : undefined,sourceLinks,ids);
  });
  const {items,links,indices}=$derived(view);
  function rowIndex(index:number){return selection?.playback ? index : indices?.[index] ?? index;}

  const windowed=$derived(!disabled && items.length>(compact && !links ? 20 : 64));
  let list=$state<HTMLDivElement>();
  let ruler=$state<HTMLDivElement>();
  let rowHeight=$state(64), linkHeight=$state(31);
  let top=$state(0), height=$state(480);
  const overscan=5;

  function offset(i:number) {return i*rowHeight+(links?.before(i) ?? 0)*linkHeight;}
  function indexAt(y:number) {
    if (!links) return Math.floor(y/rowHeight);
    let low=0, high=items.length;
    while(low<high) {
      const mid=(low+high+1)>>>1;
      if (offset(mid)<=y) low=mid;
      else high=mid-1;
    }
    return low;
  }
  const first=$derived(windowed ? Math.max(0,Math.min(items.length,indexAt(top))-overscan) : 0);
  const end=$derived(windowed ? Math.min(items.length,Math.max(0,indexAt(top+height))+overscan+1) : items.length);
  const visible=$derived(windowed ? items.slice(first,end) : items);

  function update(node:HTMLDivElement,main:HTMLElement) {
    top=main.getBoundingClientRect().top-node.getBoundingClientRect().top;
    height=main.clientHeight;
  }

  $effect(()=>{
    const node=list;
    const measure=ruler;
    const main=node?.closest('main');
    if (!node || !main || !measure) return;
    let origin=0;
    const scroll=()=>{top=main.scrollTop-origin;};
    const resize=()=>{
      const box=getComputedStyle(measure);
      rowHeight=parseFloat(box.height) || 64;
      linkHeight=parseFloat(box.width) || 31;
      update(node,main);
      origin=main.scrollTop-top;
    };
    const observer=new ResizeObserver(resize);
    observer.observe(main);
    observer.observe(measure);
    if (main.firstElementChild) observer.observe(main.firstElementChild);
    main.addEventListener('scroll',scroll,{passive:true});
    untrack(resize);
    return ()=>{observer.disconnect(); main.removeEventListener('scroll',scroll);};
  });

  export function reveal(index:number) {
    if(indices)index=indices.indexOf(index);
    const main=list?.closest('main');
    if (!list || !main || index<0 || index>=items.length) return;
    const origin=list.getBoundingClientRect().top-main.getBoundingClientRect().top;
    main.scrollTop+=origin+offset(index)-(main.clientHeight-rowHeight)/2;
    update(list,main);
  }
</script>

{#if windowed}
  <div class={['windowed',{compact}]} bind:this={list} style:padding-top="{offset(first)}px" style:padding-bottom="{offset(items.length)-offset(end)}px">
    {#each visible as item,i (keyOf(item))}{@render children(item,rowIndex(first+i),selection?.playback)}{/each}
    <div class="rulerSize" bind:this={ruler} aria-hidden="true"></div>
  </div>
{:else}
  {#each items as item,i (keyOf(item))}{@render children(item,rowIndex(i),selection?.playback)}{/each}
{/if}

<style>
  .windowed{position:relative;overflow-anchor:none;--row-size:max(var(--track-height),calc(var(--art-size) + 19px))}
  .windowed.compact{--row-size:max(var(--track-height),calc(3.05rem + 17px),calc(var(--thumb-size) + 17px))}
  .rulerSize{position:absolute;visibility:hidden;inset:0 auto auto 0;width:var(--link-height);height:var(--row-size)}
  .windowed>:global(.track){height:var(--row-size)}
</style>
