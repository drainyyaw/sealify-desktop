<script lang="ts">
  import { onMount } from 'svelte';
  import type { OnlineFrame } from './Online.svelte';

  let { slot, active }: { slot: OnlineFrame; active: boolean } = $props();
  let frame: HTMLIFrameElement;
  onMount(() => slot.mount(frame));
</script>

<div id={active ? 'soundcloud-player' : undefined} inert aria-hidden="true" data-widget-id={slot.id}>
  <iframe bind:this={frame} title={active ? 'Плеер SoundCloud' : 'Предзагрузка SoundCloud'} sandbox="allow-scripts allow-same-origin"
    allow="autoplay; encrypted-media" referrerpolicy="origin"></iframe>
</div>

<style>
  div{position:fixed;left:0;bottom:0;visibility:hidden;pointer-events:none}
  iframe{display:block;width:300px;height:166px;border:0}
</style>

