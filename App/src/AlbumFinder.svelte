<script lang="ts">
  import { onMount } from 'svelte';
  import Search from '@lucide/svelte/icons/search';
  import LoaderCircle from '@lucide/svelte/icons/loader-circle';
  import { albumSources, rankedAlbums, searchAlbums, type AlbumCard } from './AlbumSearch';
  import AlbumResults from './AlbumResults.svelte';
  import { services } from './Catalog';
  import type { ArtistProfile } from './ArtistProfile.svelte';
  import type { Session } from './Session.svelte';

  let {profile,openAlbum,player}:{profile:ArtistProfile;openAlbum:(card:AlbumCard)=>void;player:Session}=$props();
  let items=$state.raw<AlbumCard[]>([]);
  let failed=$state<string[]>([]);
  let pending=$state(0);
  let submitted=$state('');
  let generation=0;
  let timer:number|undefined;
  const matches=$derived(rankedAlbums(submitted,items));

  function run() {
    clearTimeout(timer);
    const query=profile.albumQuery.trim();
    const id=++generation;
    items=[];
    failed=[];
    submitted=query;
    pending=query ? albumSources.length : 0;
    if (!query) return;
    for (const source of albumSources) {
      void searchAlbums(source,query).then(rows=>{
        if (generation===id) items=[...items,...rows];
      }).catch(()=>{
        if (generation===id) failed=[...failed,services[source]];
      }).finally(()=>{if (generation===id) pending--;});
    }
  }

  function changed() {
    generation++;
    clearTimeout(timer);
    items=[]; failed=[]; submitted=''; pending=0;
    timer=window.setTimeout(run,420);
  }

  onMount(()=>{
    run();
    return ()=>{clearTimeout(timer);generation++;};
  });
</script>

<form class="albumFinder glassTile" onsubmit={event=>{event.preventDefault();run();}}>
  <Search />
  <input type="text" autocomplete="off" maxlength="250" aria-label="Поиск альбомов" placeholder="Исполнитель и название альбома"
    bind:value={profile.albumQuery} oninput={changed} />
  <button type="submit" class="minor" disabled={!profile.albumQuery.trim()}>Найти</button>
</form>
<div class="summary" role="status">
  {#if pending}<LoaderCircle class="spin" /> Ищем альбомы…
  {:else if submitted && !matches.length && failed.length<albumSources.length}Альбомы не найдены. Попробуйте убрать год или уточнить название.
  {:else if matches.length}Найдено: {matches.length}{/if}
  {#if failed.length} Нет ответа: {failed.join(', ')}. <button class="minor" onclick={run}>Повторить</button>{/if}
</div>
<AlbumResults items={matches} {openAlbum} {player} />

<style>
  .albumFinder,.summary{display:flex;align-items:center;gap:.7rem}
  .albumFinder{border:1px solid var(--rule);border-radius:var(--round);padding:.7rem 1rem;margin-top:1rem;background:var(--card);color:var(--muted)}
  .albumFinder:focus-within{border-color:var(--accent)}
  input{flex:1;min-width:0;font-size:1rem;user-select:text;color:var(--text);background:transparent}
  .summary{color:var(--muted);font-size:.88rem;margin:.8rem 0;flex-wrap:wrap}
  .summary :global(svg){width:1rem}
</style>
