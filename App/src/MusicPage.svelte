<script lang="ts">
  import { setContext,type Snippet } from 'svelte';
  import Disc from '@lucide/svelte/icons/disc-3';
  import Loader from '@lucide/svelte/icons/loader-circle';
  import Search from '@lucide/svelte/icons/search';
  import Radio from '@lucide/svelte/icons/radio';
  import Download from '@lucide/svelte/icons/download';
  import Shuffle from '@lucide/svelte/icons/shuffle';
  import ExternalLink from '@lucide/svelte/icons/external-link';
  import { services, uniqueTracks, viewPage, type MusicPage } from './Catalog';
  import PlatformLogo from './PlatformLogo.svelte';
  import type { PlaybackList,Session } from './Session.svelte';
  import type { Preferences } from './Preferences.svelte';
  import { queuePlayer, servicePlayer } from './ServicePlayers';
  import type { TrackSearch } from './TrackSearch.svelte';
  import type { CloudTrack } from './SoundCloud';
  import type { Credit } from './Artists';
  import { trackInfo, type TrackInfo } from './TrackInfo';
  import { formatTime } from './Player';
  import { coverImage, trackImage } from './Artwork';
  import TrackWindow from './TrackWindow.svelte';
  import TrackFilters from './TrackFilters.svelte';
  import { emptyFilters,trackView } from './TrackFilters';
  import { popularityContext,type PopularityContext } from './Popularity';
  import PopularityBadge from './PopularityBadge.svelte';
  import TrackTitle from './TrackTitle.svelte';
  import { artistLabel,displayCredit } from './UploadCredit';
  import { publicationAlbum } from './AlbumRef';
  import AlbumPlaylistButton from './AlbumPlaylistButton.svelte';

  let {data,results,musicRow,inspect,search,player,preferences}:{data:MusicPage;results:TrackSearch;player:Session;preferences:Preferences;inspect:(item:TrackInfo)=>void;
    musicRow:Snippet<[CloudTrack,number,PlaybackList?,Credit?]>;search:(term:string)=>void}=$props();
  const available=$derived(data.tracks.filter(row=>results.recording.has(row.url)).length);
  const yandex=$derived(data.provider==='yandex' && player.yandex.musicAccess);
  const widgets=$derived([...results.recording.values()].filter(t=>!player.offline.has(t.url) && !player.canUseYandex(t) && queuePlayer(t)).length);
  const playlist=$derived(yandex && data.collection ? results.results.map(row=>row.cloud).filter(t=>player.canUseYandex(t)) : []);
  const remaining=$derived(playlist.filter(t=>!player.offline.has(t.url)));
  const summary=$derived([data.artist && artistLabel(data.artist), `Получено: ${data.tracks.length}${data.total && data.total>data.tracks.length ? ` из ${data.total}` : ''}`, `${widgets ? 'Можно добавить в очередь' : 'Доступно в Sealify'}: ${available}`].filter(Boolean).join(' · '));
  const cover=$derived(data.artwork || data.tracks[0]?.artwork || results.results[0]?.cloud.artwork);
  const sleeve=$derived(!data.collection && data.tracks.length===1
    ? trackImage(data.tracks[0].url,cover,'card') : cover && coverImage(cover,'card'));
  const page=$derived(results.term.startsWith('https://') ? results.term : undefined);
  const album=$derived(publicationAlbum(page,data));
  const official=$derived(servicePlayer(data.widgetPage || page));
  const pinned=$derived(page && preferences.vkPlaylists.includes(page));
  let filters=$state(emptyFilters());
  const multiple=$derived(data.collection || data.tracks.length>1);
  const view=$derived(trackView(data.tracks,multiple ? filters : undefined,player,row=>{
    const track=results.recording.get(row.url);
    const label=track ? displayCredit(track,row) : row;
    return {id:track?.url ?? row.url,title:label.title,artist:label.artist,album:row.albumTitle,
      durationMs:row.durationMs,genre:row.genre,bpm:row.bpm,cloud:track,publication:row,platform:data.provider};
  }));
  setContext<PopularityContext>(popularityContext,{get view(){return view.popularity;}});
  const playback=$derived(multiple && filters.order ? {
    tracks:uniqueTracks(view.items.flatMap(row=>results.recording.get(row.url) ?? [])),
    source:{kind:'publication' as const,key:page,title:data.title,sorted:true}
  } : undefined);
</script>

<section class="publication" data-provider={data.provider} aria-label={services[data.provider]}>
  <div class="summary">
    <div class="art"><Disc />{#if sleeve}{#key sleeve.src}<img referrerpolicy="no-referrer" alt="" {...sleeve} />{/key}{/if}</div>
    <div class="info">
      <div class="eyebrow"><PlatformLogo source={data.provider} />{services[data.provider]}</div>
      <h2 title={data.title}>{data.title}</h2>
      <p>{summary}</p>
      {#if page}
        <div class="actions">
          {#if album}<AlbumPlaylistButton {player} item={album} tracks={data.tracks.map(t=>results.recording.get(t.url)??t)} />{/if}
          {#if playlist.length}
            <button class="minor" onclick={()=>player.startCollection(playlist,{kind:'publication',key:page,title:data.title},true)}><Shuffle />Перемешать</button>
            {#if player.batch?.id===page}
              <span class="queued" role="status">Загружено: {player.batch.done} из {player.batch.total}</span>
              <button class="minor" disabled={player.batch.cancelled} onclick={()=>player.cancelBatch()}>Остановить загрузку</button>
            {:else if remaining.length}
              <button class="minor queued" disabled={!!player.batch} onclick={()=>player.requestDownload(remaining,page,data.title,data)}><Download />Скачать всё · {remaining.length}</button>
            {:else}<span class="queued" role="status">Все треки офлайн</span>{/if}
          {/if}
          {#if official}<button class="minor" onclick={()=>player.showPlayers(official?.page)}><Radio />Плеер площадки</button>{/if}
          {#if data.provider==='vk' && data.collection}
            <button class="minor" disabled={!pinned && preferences.vkPlaylists.length>=12}
              onclick={()=>page && preferences.setVKPlaylist(page,!pinned)}><Search />{pinned ? 'Убрать из поиска VK' : preferences.vkPlaylists.length>=12 ? 'Лимит: 12 плейлистов' : 'Добавить в поиск VK'}</button>
          {/if}
          <button class="minor" onclick={()=>page && void viewPage(page).catch(e=>player.error=String(e))}>На сайте <ExternalLink /></button>
        </div>
      {:else if data.provider==='vk'}<p>Поиск по открытым и сохранённым плейлистам</p>{/if}
    </div>
    {#if results.loading}<Loader class="spin" aria-label="Ищем записи" />{/if}
  </div>
  {#if data.total && data.total>data.tracks.length}
    <p class="hint">Площадка показала часть списка.</p>
  {/if}
  {#if widgets}<p class="hint">Доступность полного трека в виджете проверяется при запуске.{#if player.autoSwitch} Для фрагментов Sealify ищет полную версию на другой площадке.{/if}</p>{/if}
  {#if !results.loading && !available}
    <p class="hint" role="status">Не нашли полную версию для воспроизведения в Sealify. Нажмите «Найти запись», чтобы проверить песню отдельно.</p>
  {/if}
  {#if multiple && data.tracks.length}
    <TrackFilters bind:filters total={data.tracks.length} found={view.items.length} ready={player.counts.ready} popularity={view.popularity} loading={results.loading} />
  {/if}
  <TrackWindow items={view.items} keyOf={row=>row}>
    {#snippet children(row,index)}
    {const i=$derived(view.indices?.[index] ?? index)}
    {const track=$derived(results.recording.get(row.url))}
    {#if track}
      {@render musicRow(track,i,playback,{title:row.title,artist:row.artist,id:row.url,page:row.url,isrc:row.isrc,upc:row.upc,durationMs:row.durationMs || track.durationMs,number:i+1,disc:1})}
    {:else}
      <div class="track pendingRow">
        <span class="num">{String(i+1).padStart(2,'0')}</span>
        <span class="thumb"><Disc /><img loading="lazy" alt="" referrerpolicy="no-referrer" {...trackImage(row.url,row.artwork,'thumb')} /></span>
        <button class="text" title="О треке" aria-label="О треке: {row.title}"
          onclick={()=>inspect(trackInfo(row))}><TrackTitle item={row} /><small>{artistLabel(row.artist)}</small></button>
        {#if view.popularity}<PopularityBadge row={view.popularity.byId.get(row.url)} selected={filters.order?.source} />{/if}
        {#if row.durationMs}<time>{formatTime(row.durationMs)}</time>{/if}
        {#if row.durationMs || servicePlayer(row.url)}
          <button class="icon" aria-label="Другие площадки: {row.title}" title="Плееры площадок" onclick={()=>player.showPlayers(row.url,row)}><Radio /></button>
        {/if}
        {#if results.checked.has(row.url)}
          <button class="minor" onclick={()=>search(`${row.artist} ${row.title}`)}><Search />В общий поиск</button>
        {:else}
          <button class="minor" disabled={results.loading || !!results.checking} onclick={()=>results.checkRow(row)}>
            {#if results.checking===row.url}<Loader class="spin" />{:else}<Search />{/if}Найти запись
          </button>
        {/if}
      </div>
    {/if}
    {/snippet}
  </TrackWindow>
</section>

<style>
  .summary{display:flex;align-items:center;gap:1.25rem;padding:1.25rem 1.45rem;margin:1.3rem 0 1rem;border:1px solid var(--rule);border-radius:var(--round);background:linear-gradient(120deg,var(--accent-soft),#fff8)}
  [data-provider=vk] .summary{background:linear-gradient(120deg,#dbe9fc,#fff8)}
  [data-provider=yandex] .summary{background:linear-gradient(120deg,#ffe9ad,#fff8)}
  [data-provider=ytmusic] .summary{background:linear-gradient(120deg,#ffd9d4,#fff8)}
  .art{position:relative;display:grid;place-items:center;width:clamp(68px,8vw,108px);aspect-ratio:1;flex:none;border-radius:14px;overflow:hidden;background:#fff9}
  .art :global(svg){width:54%;height:54%;color:#775e52;stroke-width:1.35}
  .art img{position:absolute;inset:0;width:100%;height:100%}
  .art :global(img[hidden]){display:none}
  .info{min-width:0;flex:1}
  .info h2{margin:.35rem 0;overflow:hidden;white-space:nowrap;text-overflow:ellipsis}
  .info p{font-size:.92rem;color:#594d46;overflow-wrap:anywhere}
  .actions{display:flex;gap:1.25rem;flex-wrap:wrap;margin-top:.75rem}
  .pendingRow{color:var(--muted);gap:1rem}
  .pendingRow .text{flex:1;display:block;text-align:left}
  .pendingRow .text:hover{color:var(--accent-ink)}
  .pendingRow .minor{padding:.7rem;flex:none}
</style>
