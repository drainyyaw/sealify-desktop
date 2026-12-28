<script lang="ts">
  import Download from '@lucide/svelte/icons/download';
  import Check from '@lucide/svelte/icons/circle-check';
  import Loader from '@lucide/svelte/icons/loader-circle';
  import type { Session } from './Session.svelte';
  import type { CloudTrack } from './SoundCloud';

  let {player,track,compact=false}:{player:Session;track:CloudTrack;compact?:boolean}=$props();
  const saved=$derived(player.offline.has(track.url));
  const saving=$derived(player.saving.has(track.url));
  const progress=$derived(player.progress.get(track.url));
  const label=$derived(saved ? 'Доступно офлайн' : saving ? `Сохранение${progress===undefined ? '…' : `: ${progress}%`}` : 'Скачать из Яндекс Музыки');
</script>

<button class={['yandexSave',{icon:compact,minor:!compact,queued:saved || saving}]} disabled={saved || saving}
  aria-label="{label}: {track.title}" title={label} aria-busy={saving}
  onclick={()=>player.requestDownload([track])}>
  {#if saved}<Check />
  {:else if saving && progress!==undefined}<span role="status">{progress}%</span>
  {:else if saving}<Loader class="spin" />
  {:else}<Download />{/if}
  {#if !compact && (!saving || progress===undefined)}{saved ? 'Офлайн' : saving ? 'Сохранение…' : 'Скачать'}{/if}
</button>

<style>
  .yandexSave{flex:none;color:var(--accent-ink)}
  .yandexSave:disabled{opacity:1}
  .yandexSave.queued{color:var(--success,#317362)}
  .yandexSave span{font-variant-numeric:tabular-nums;font-size:.83rem;font-weight:750}
  .icon.yandexSave span{font-size:.73rem}
  .minor.yandexSave{padding-block:.65rem}
</style>
