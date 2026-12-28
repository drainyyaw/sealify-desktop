<script lang="ts">
  import { onMount } from 'svelte';
  import ArrowLeftRight from '@lucide/svelte/icons/arrow-left-right';
  import X from '@lucide/svelte/icons/x';
  import { services } from './Catalog';
  import { serviceFrame, type ServiceSession } from './ServiceTransport';
  import type { Session } from './Session.svelte';

  let {player,session}:{player:Session;session:ServiceSession}=$props();
  let frame:HTMLIFrameElement;
  let left=$state(false);
  const name=$derived(services[session.player.service]);
  const background=$derived(session.player.service==='yandex');
  const video=$derived(['ytmusic','youtube'].includes(session.player.service));
  onMount(()=>serviceFrame(frame,session,()=>player.volume));
</script>

<aside class={['serviceFrame','glassPanel',{left,video,background}]} inert={background} aria-label="Воспроизведение: {name}">
  {#if !background}
    <div>
      <strong>{name}</strong>
      <button class="icon" aria-label="Переместить плеер" title="Переместить плеер" onclick={()=>left=!left}><ArrowLeftRight /></button>
      <button class="icon" aria-label="Остановить плеер площадки" title="Остановить и закрыть" onclick={()=>player.stopService()}><X /></button>
    </div>
  {/if}
  <iframe bind:this={frame} name="sealify-stream-{session.key}" title="Воспроизведение: {name}"
    sandbox="allow-scripts allow-same-origin" referrerpolicy="origin" allow="autoplay; encrypted-media; fullscreen"></iframe>
</aside>

<style>
  aside{position:fixed;bottom:calc(var(--bottom) + 10px);right:var(--gutter);width:clamp(356px,31vw,470px);max-width:90vw;z-index:2;background:var(--card);padding:0 .55rem .55rem;box-shadow:0 8px 28px #39201936}
  aside.left{right:auto;left:var(--gutter)}
  aside.background{visibility:hidden;pointer-events:none}
  div{display:flex;align-items:center;gap:.3rem;padding:.25rem}
  strong{margin-right:auto;font-size:.93rem}
  div button{height:2rem;width:2rem}
  iframe{display:block;width:100%;height:clamp(205px,33vh,320px);border-radius:12px;border:0}
  .video iframe{height:auto;aspect-ratio:16/9;min-height:200px}
</style>
