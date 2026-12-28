<script lang="ts">
  import { onDestroy } from 'svelte';
  import Radio from '@lucide/svelte/icons/radio';
  import LoaderCircle from '@lucide/svelte/icons/loader-circle';
  import { recommendationSource } from './IntelligentQueue';
  import type { Session, Song } from './Session.svelte';

  let {player,listKey,title,loading,prepare,cancel}:{
    player:Session;listKey:string;title:string;loading:boolean;
    prepare:()=>Promise<Song[]|undefined>;cancel:()=>void;
  }=$props();
  const label=$derived(loading?'Отменить подбор':'Слушать на основе плейлиста');
  let mounted=true;
  onDestroy(()=>{mounted=false;});

  async function listen(){
    if(loading){cancel();return;}
    const selection=player.selection;
    const songs=await prepare().catch(()=>null);
    if(!mounted || songs===undefined || player.selection!==selection || player.resolving)return;
    if(songs?.length)player.startSongs(songs,recommendationSource(listKey,title));
    else {
      player.failedPage='';
      player.error=songs?'Пока нет похожих треков для этого плейлиста.':'Не удалось загрузить рекомендации. Попробуйте ещё раз.';
    }
  }
</script>

<button class="discoveryPlay" aria-label={label} title={label} onclick={listen}>
  {#if loading}<LoaderCircle class="spin" /><span>Отменить подбор</span>
  {:else}<Radio /><span>Слушать на основе плейлиста</span>{/if}
</button>

<style>
  .discoveryPlay{flex:none;height:2.8rem;padding:0 1.1rem;border-radius:2rem;background:var(--accent-soft);color:var(--accent-ink);font-size:.92rem;font-weight:720;letter-spacing:-.01em;box-shadow:inset 0 0 0 1px var(--rule)}
  .discoveryPlay:hover{background:color-mix(in srgb,var(--accent) 20%,transparent);transform:translateY(-2px)}
  .discoveryPlay :global(svg){width:1.3rem;height:1.3rem}
  @media(max-width:960px){.discoveryPlay{width:2.8rem;padding:0}.discoveryPlay span{display:none}}
</style>
