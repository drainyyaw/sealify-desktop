<script lang="ts">
  import type { Snippet } from 'svelte';
  import ArrowLeft from '@lucide/svelte/icons/arrow-left';
  import History from '@lucide/svelte/icons/history';
  import ListPlus from '@lucide/svelte/icons/list-plus';
  import Play from '@lucide/svelte/icons/play';
  import Settings from '@lucide/svelte/icons/settings';
  import { trackCount } from './Artists';
  import type { QueueSource } from './IntelligentQueue';
  import type { Session, Song } from './Session.svelte';
  import FilteredTracks from './FilteredTracks.svelte';

  let {player,songs,source,back,from,rows,settings}:{
    player:Session;songs:Song[];source:QueueSource;back:()=>void;from:string;
    rows:Snippet<[(Song|string)[]]>;settings:()=>void;
  }=$props();
  const shelves=$derived(player.playlists.shelves);
  const playable=$derived(songs.filter(s=>!s.cloud||player.canPlay(s.cloud)).length);
  const available=$derived(songs.filter(s=>!s.cloud?.fromLikes));

  function create() {
    shelves.editor={title:source.title,songs:available};
  }
</script>

<section class="recentPage" aria-labelledby="recent-title">
  <div class="toolsRow">
    <button class="minor back" onclick={back} aria-label="Назад" title="Назад · Esc"><ArrowLeft /> {from}</button>
    <button class="minor" onclick={settings} title="Настроить лимит истории"><Settings />Лимит: {player.recentLimit}</button>
  </div>
  <div class="overview">
    <History aria-hidden="true" />
    <div class="info">
      <h1 id="recent-title">{source.title}</h1>
      <p>{trackCount(songs.length)}{#if songs.length>1} · Сначала новые{/if}</p>
    </div>
    <div class="actions">
      <button class="solid" disabled={!playable} onclick={()=>player.startSongs(songs,source)}><Play fill="currentColor" />{playable && playable<songs.length?`Слушать доступные · ${playable}`:'Слушать всё'}</button>
      <button class="create" disabled={!available.length||!shelves.ready||shelves.saving} onclick={create}><ListPlus />Создать плейлист</button>
    </div>
  </div>
  {#if !shelves.ready && shelves.error}<p role="alert">{shelves.error}</p>{/if}
  {#if available.length<songs.length}<p>В плейлист можно сохранить {trackCount(available.length)}. Остальные записи пока недоступны для сохранения.</p>{/if}
  {#if songs.length}
    <FilteredTracks {player} items={songs} {source}>
      {@render rows(songs)}
    </FilteredTracks>
  {:else}<div class="empty"><p>Здесь появятся треки, которые вы послушаете.</p></div>{/if}
</section>

<style>
  .toolsRow,.overview,.actions{display:flex;align-items:center;gap:1rem;flex-wrap:wrap}
  .toolsRow{justify-content:space-between;margin-bottom:.75rem}.minor{min-height:2.7rem}
  .back:hover :global(svg){transform:translateX(-3px)}
  .overview{padding:1.35rem;background:var(--accent-faint);border-radius:var(--round);margin-bottom:.8rem}
  .overview>:global(svg){width:2.5rem;height:2.5rem;color:var(--accent-ink)}
  .info{flex:1 1 auto}h1{font-size:clamp(1.5rem,2.4vw,2.25rem);letter-spacing:-.045em}
  p{color:var(--muted);font-size:.93rem;margin-top:.2rem}
  .actions{gap:.7rem}.create{height:3.18rem;padding-inline:1.25rem;border-radius:3rem;background:var(--tint);color:var(--accent-ink);font-size:.96rem;font-weight:700;box-shadow:inset 0 0 0 1px var(--rule)}
  .create:enabled:hover{background:var(--accent-soft)}
  @media(max-width:850px){.overview{padding:1rem}.actions{flex-basis:100%}.solid,.create{padding-inline:1rem;height:2.75rem}}
</style>
