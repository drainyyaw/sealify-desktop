<script lang="ts">
  import Check from '@lucide/svelte/icons/circle-check';
  import Download from '@lucide/svelte/icons/download';
  import FileMusic from '@lucide/svelte/icons/file-music';
  import Loader from '@lucide/svelte/icons/loader-circle';
  import Zap from '@lucide/svelte/icons/zap';
  import X from '@lucide/svelte/icons/x';
  import type { Session } from './Session.svelte';
  import { openTrackPage, type CloudTrack } from './SoundCloud';
  import { credit, reference, sourceName, sourceOf, viewPage } from './Catalog';
  import PlatformLogo from './PlatformLogo.svelte';
  import { knownCopies, marked } from './Editions';
  import { trackInfo } from './TrackInfo';
  import YandexSave from './YandexSave.svelte';

  let { player, track, remove, inAlbum=false, playlist=false }: { player: Session; track: CloudTrack; remove: (track: CloudTrack) => void; inAlbum?:boolean; playlist?:boolean } = $props();
  const saved = $derived(player.offline.has(track.url));
  const selected=$derived(!track.fromLikes ? player.audioOverride(track.url) : undefined);
  const copy=$derived(selected ?? player.copySources.get(track.url) ?? (saved ? undefined : (player.current?.id===track.url ? player.playingSource : track.editionFile ?? player.preparedCopies.get(track.url))));
  const linked=$derived(knownCopies(track)[0]);
  const prepared=$derived(track.widgetId && player.online.frames.get(track.widgetId)?.ready);
  const unavailable = $derived(track.access === 'unavailable');
  const progress = $derived(player.progress.get(track.url));
  const buffered = $derived(player.isWarm(track.url) && player.current?.id !== track.url);
  async function officialDownload() {
    player.error = '';
    try { await openTrackPage(track.url); }
    catch (error) { player.error = String(error); }
  }
</script>

{#snippet sourceLabel(item:CloudTrack)}
  <PlatformLogo source={sourceOf(item)} />{sourceName(item)}
{/snippet}

{#snippet playlistSource()}
  {#if playlist && !copy}<span class="streamSource" title={sourceName(track)}>{@render sourceLabel(track)}</span>{/if}
{/snippet}

{#if copy}
  {#if copy.catalog?.license}
    <button class="minor license" title="Открыть условия лицензии" onclick={()=>void viewPage(copy.catalog!.license!).catch(e=>player.error=String(e))}>{credit(copy)}</button>
  {/if}
  {#if selected}
    <button class="minor origin pinnedSource" title="Источник звука: {sourceName(selected)} · Изменить" aria-label="Изменить источник звука: {track.title}" onclick={()=>player.audioDialog=trackInfo(track)}>
      <PlatformLogo source={sourceOf(selected)} /><span>{sourceName(selected)}</span>
    </button>
  {:else if inAlbum}<span class={['streamSource',{prepared:saved || buffered}]} title={buffered ? 'Начало трека в памяти' : sourceName(copy)}>{#if !saved && buffered}<Zap />{/if}{@render sourceLabel(copy)}</span>
  {:else}<button class={['minor','origin',{prepared:saved || buffered}]} title={saved ? 'Источник локальной копии' : buffered ? 'Начало MP3 в памяти · Открыть источник' : 'Открыть источник'} onclick={()=>void viewPage(copy.url).catch(e=>player.error=String(e))}>{#if !saved && buffered}<Zap />{/if}{@render sourceLabel(copy)}</button>{/if}
{/if}
{#if !saved && player.canUseYandex(track)}
  {#if !copy}
    {#if inAlbum}<span class="streamSource"><PlatformLogo source="yandex" />Яндекс Музыка</span>
    {:else}<button class="minor origin" title="Открыть страницу трека" onclick={()=>void viewPage(track.url).catch(e=>player.error=String(e))}><PlatformLogo source="yandex" />Яндекс Музыка</button>{/if}
  {/if}
  <YandexSave {player} {track} compact={playlist} />
  <button class="icon" aria-label="Свой файл" title="Привязать свой аудиофайл" disabled={player.saving.has(track.url)} onclick={()=>void player.save(track,'attach')}><FileMusic /></button>
{:else if player.saving.has(track.url) || player.queuedSaves.has(track.url)}
  {@render playlistSource()}
  <small class="queued" role="status"><Loader class="spin" /> {player.queuedSaves.has(track.url) ? 'В очереди' : progress === undefined ? 'Подготовка…' : progress >= 97 ? 'Проверка…' : `${progress}%`}</small>
  {#if !track.catalog && !saved && player.cancellableSaves.has(track.url)}
    {#if player.autoSaves.has(track.url)}
      <button class="icon queued" title="Скачать в первую очередь" aria-label="Скачать в первую очередь" onclick={()=>player.requestDownload([track])}><Download /></button>
    {/if}
    <button class="icon" title="Отменить загрузку" aria-label="Отменить загрузку" onclick={()=>player.cancelSave(track.url)}><X /></button>
  {/if}
{:else if saved}
  {@render playlistSource()}
  <button class="minor queued" title="Управление локальной копией" onclick={() => remove(track)}><Check /> Офлайн</button>
{:else if track.catalog}
  {#if reference(track) && linked && marked(linked)}
    <button class="minor queued" title="Скачать из Internet Archive" onclick={()=>player.requestDownload([track])}><Download /> Скачать</button>
  {:else if reference(track)}
      <button class="minor" title="Привязать свой аудиофайл" onclick={() => void player.save(track,'attach')}><FileMusic /> Свой файл</button>
  {:else if track.catalog.downloadable}
    <button class="minor queued" title="Скачать MP3 в медиатеку" onclick={() => { player.error = ''; void player.save(track); }}><Download /> Скачать</button>
  {/if}
  {#if inAlbum && !copy}<span class={['streamSource',{prepared:buffered}]} title={buffered ? 'Начало трека в памяти' : undefined}>{#if buffered}<Zap />{/if}{@render sourceLabel(reference(track) && linked ? linked : track)}</span>
  {:else if !copy}<button class={['minor','origin',{prepared:buffered}]} title={buffered ? 'Начало трека в памяти · Открыть страницу в браузере' : 'Открыть страницу в браузере'} onclick={() => void viewPage(track.url).catch(e => player.error = String(e))}>{#if buffered}<Zap />{/if}{@render sourceLabel(track)}</button>{/if}
{:else if player.usesWidget(track)}
  {#if !copy && track.access==='widget'}
    <span class="streamSource" title={prepared ? 'Плеер SoundCloud подготовлен · Нужен интернет' : 'Воспроизведение через SoundCloud'}><PlatformLogo source="soundcloud" />SoundCloud</span>
  {:else}
    {@render playlistSource()}
  {/if}
  {#if track.fromLikes}
    <button class="minor" title="Открыть на SoundCloud" onclick={officialDownload}>На сайте</button>
  {:else if copy?.catalog?.downloadable || copy && marked(copy)}
    <button class="minor queued" title="Скачать разрешённую копию с {sourceName(copy)}" onclick={()=>player.requestDownload([{...track,editionFile:copy,copies:[copy]}])}><Download /> Скачать</button>
  {:else if linked}
    <button class="minor queued" title={marked(linked) && !player.autoArchive ? 'Проверить условия на Internet Archive перед сохранением' : `Скачать с ${sourceName(linked)}`} onclick={()=>player.requestDownload([track])}><Download /> Скачать</button>
  {:else if track.officialDownload || player.online.downloads.has(track.widgetId)}
    <button class="icon queued" aria-label="Скачать на SoundCloud" title="Открыть трек в браузере: Ещё → Скачать файл" onclick={officialDownload}><Download /></button>
  {:else if track.durationMs}
    <button class="icon" aria-label="Найти и скачать" title="Найти и скачать разрешённую копию с другой площадки" onclick={()=>player.requestDownload([track])}><Download /></button>
  {/if}
  <button class="icon" aria-label="Свой файл" title="Добавить свой аудиофайл" onclick={() => { player.error = ''; void player.save(track, 'attach'); }}><FileMusic /></button>
{:else if unavailable}
  {@render playlistSource()}
  <button class="minor" title="В RSS автора нет MP3. Выберите собственный аудиофайл" onclick={() => { player.error = ''; void player.save(track, 'attach'); }}><FileMusic /> Свой файл</button>
{:else}
  {@render playlistSource()}
  {#if inAlbum && !copy}<span class={['streamSource',{prepared:buffered}]} title={buffered ? 'Начало трека в памяти' : undefined}>{#if buffered}<Zap />{/if}<PlatformLogo source="soundcloud" />SoundCloud</span>{/if}
  <button class="minor queued" title="Скачать в медиатеку" onclick={() => player.requestDownload([track])}><Download /> Скачать</button>
{/if}

<style>
  small{display:inline-flex;align-items:center;gap:.5rem;white-space:nowrap}
  small :global(svg){width:1.1rem}
  .queued{color:#317362}
  .origin{font-size:.83rem;flex:none}
  .pinnedSource{color:var(--accent-ink)}
  @media(max-width:960px){.pinnedSource span{display:none}}
  .streamSource{display:inline-flex;align-items:center;font-size:.83rem;color:var(--muted);white-space:nowrap}
  .streamSource,.origin{gap:.4rem;--logo-size:1.06rem;--cloud-width:1.6rem}
  .prepared{color:#317362;gap:4px}
  .prepared :global(.lucide){width:1rem;fill:currentColor;stroke-width:1.5}
  button{padding-block:.65rem}
</style>
