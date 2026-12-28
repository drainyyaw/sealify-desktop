<script lang="ts">
  import History from '@lucide/svelte/icons/history';
  import { maxRecentLimit, validRecentLimit } from './Listening';
  import type { Session } from './Session.svelte';

  let {player}:{player:Session}=$props();
  let limit=$derived<number|undefined>(player.recentLimit);
  const disabled=$derived(!player.recentReady || player.savingRecentLimit);
  const valid=$derived(validRecentLimit(limit));
</script>

<form class="recentSettings" onsubmit={e=>{e.preventDefault();if(validRecentLimit(limit))void player.setRecentLimit(limit);}}>
  <div>
    <label for="recent-limit"><History aria-hidden="true" />Недавно слушали</label>
    <p id="recent-hint">Сколько треков запоминать: от 1 до {maxRecentLimit}. Повторы поднимаются в начало.</p>
    {#if player.recentError}<p role="alert">{player.recentError}</p>
    {:else if valid && limit!==undefined && limit<player.recent.length}
      <p role="status">После применения из истории исчезнут самые старые треки. Плейлисты сохранятся.</p>
    {/if}
  </div>
  <div class="controls">
    <input type="number" id="recent-limit" aria-label="Лимит треков «Недавно слушали»" aria-describedby="recent-hint" required
      min="1" max={maxRecentLimit} step="1" bind:value={limit} {disabled} />
    <button class="solid" disabled={disabled || !valid || limit===player.recentLimit}>Применить</button>
  </div>
</form>

<style>
  form,label,.controls{display:flex;align-items:center;gap:.62rem}
  form{flex-wrap:wrap;border-bottom:1px solid var(--rule);margin-bottom:.9rem;padding-bottom:.9rem}
  form>div:first-child{flex:1 1 19rem}
  label{font-size:1.22rem;font-weight:760;letter-spacing:-.035em}
  label :global(svg){width:1.24rem;color:var(--accent-ink)}
  p{margin:.25rem 0 0 1.86rem;color:var(--muted);font-size:.85rem;overflow-wrap:anywhere}
  p[role]{color:var(--accent-ink)}.controls{margin-left:auto}
  input{width:5.4rem;padding:.45rem .65rem;border:1px solid var(--rule);border-radius:.75rem;background:var(--tint);user-select:text;font-weight:700;text-align:center}
  input:focus{border-color:var(--accent-ink)}.solid{padding-inline:1rem;height:2.6rem;font-size:.9rem}
</style>
