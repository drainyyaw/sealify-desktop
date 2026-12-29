<script lang="ts">
  import type { Snippet } from 'svelte';
  import ArrowLeft from '@lucide/svelte/icons/arrow-left';
  import History from '@lucide/svelte/icons/history';
  import ListPlus from '@lucide/svelte/icons/list-plus';
  import Play from '@lucide/svelte/icons/play';
  import Settings from '@lucide/svelte/icons/settings';
  import { trackCount } from './Artists';
  import { trackImage } from './Artwork';
  import type { RecentAlbum } from './RecentAlbums';
  import type { QueueSource } from './IntelligentQueue';
  import type { Session, Song } from './Session.svelte';
  import FilteredTracks from './FilteredTracks.svelte';

  let {player,songs,source,album,back,from,rows,settings}:{
    player:Session;songs:Song[];source:QueueSource;album?:RecentAlbum;back:()=>void;from:string;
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
    {#if !album}<button class="minor" onclick={settings} title="Настроить лимит истории"><Settings />Лимит: {player.recentLimit}</button>{/if}
  </div>
  <div class="overview">
    {#if album}<img alt="" referrerpolicy="no-referrer" {...trackImage(album.key,album.artwork,'player')} />{:else}<History aria-hidden="true" />{/if}
    <div class="info">
      <h1 id="recent-title">{source.title}</h1>
      <p>{#if album}{album.artist ? album.artist+' · ' : ''}Из истории: {/if}{trackCount(songs.length)}</p>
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
  .overview img{width:5rem;aspect-ratio:1;border-radius:.85rem}
  .info{flex:1 1 auto;min-width:0;overflow-wrap:anywhere}h1{font-size:clamp(1.5rem,2.4vw,2.25rem);letter-spacing:-.045em}
  p{color:var(--muted);font-size:.93rem;margin-top:.2rem}
  .actions{gap:.7rem}.create{height:3.18rem;padding-inline:1.25rem;border-radius:3rem;background:var(--tint);color:var(--accent-ink);font-size:.96rem;font-weight:700;box-shadow:inset 0 0 0 1px var(--rule)}
  .create:enabled:hover{background:var(--accent-soft)}
  @media(max-width:850px){.overview{padding:1rem}.actions{flex-basis:100%}.solid,.create{padding-inline:1rem;height:2.75rem}}
</style>
