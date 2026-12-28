<script lang="ts">
  import { onDestroy } from 'svelte';
  import { sampleCover } from './CoverColors';
  import type { Shade } from './Accent';
  let { image, placeholder, local, sample, background, colors }: {
    image?:HTMLImageElement; placeholder:string; local:boolean; sample:boolean; background:boolean; colors:(shades:Shade[])=>void;
  } = $props();
  const layers:HTMLCanvasElement[]=[];
  let active=$state<number>();
  let next=0;
  let painted='';
  let loaded=$state.raw<{image:HTMLImageElement;src:string}>();

  onDestroy(()=>colors([]));
  $effect(()=>{
    if(!sample || !loaded){colors([]);return;}
    const {image:cover,src}=loaded;
    if(cover!==image)return;
    const controller=new AbortController();
    void sampleCover(cover,src,controller.signal).then(result=>{
      if(!controller.signal.aborted && cover===image && cover.currentSrc===src)colors(result);
    });
    return ()=>controller.abort();
  });

  $effect(()=>{
    const cover=image;
    if (!cover) return;
    const draw=background;
    if(!draw){painted='';active=undefined;}
    const clear=()=>{active=undefined;painted='';loaded=undefined;};
    const paint=()=>{
      const fallback=cover.getAttribute('src')===placeholder;
      if (!cover.naturalWidth || (fallback && !local)) return clear();
      loaded=fallback ? undefined : {image:cover,src:cover.currentSrc};
      if (!draw || cover.currentSrc===painted) return;
      const canvas=layers[next];
      const ctx=canvas.getContext('2d');
      if (!ctx) return clear();
      ctx.clearRect(0,0,canvas.width,canvas.height);
      ctx.imageSmoothingQuality='high';
      ctx.filter='blur(3px) saturate(190%)';
      ctx.drawImage(cover,0,0,canvas.width,canvas.height);
      painted=cover.currentSrc;
      active=next;
      next=1-next;
    };
    const failed=()=>{if(cover.complete && !cover.naturalWidth)clear();};
    cover.addEventListener('load',paint);
    cover.addEventListener('error',failed);
    if (cover.complete) paint();
    return ()=>{
      cover.removeEventListener('load',paint);
      cover.removeEventListener('error',failed);
    };
  });
</script>

{#each background?[0,1]:[] as i}
  <canvas bind:this={layers[i]} class={['coverBackground',{active:active===i}]} width="32" height="32" aria-hidden="true"></canvas>
{/each}

<style>
  .coverBackground{position:fixed;inset:-10%;width:120%;height:120%;pointer-events:none;z-index:-1;opacity:0;transition:opacity calc(600ms / var(--motion-speed)) ease}
  .active{opacity:.21}
  :global(:root[data-tone=dark]) .active{opacity:.23}
  @starting-style{.coverBackground.active{opacity:0}}
</style>
