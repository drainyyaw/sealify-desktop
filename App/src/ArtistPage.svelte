<script lang="ts">
  import { tick, setContext, type Snippet } from 'svelte';
  import ArrowLeft from '@lucide/svelte/icons/arrow-left';
  import ArrowRight from '@lucide/svelte/icons/arrow-right';
  import AudioLines from '@lucide/svelte/icons/audio-lines';
  import Disc from '@lucide/svelte/icons/disc-3';
  import Download from '@lucide/svelte/icons/download';
  import { services,uniqueTracks } from './Catalog';
  import AlbumFinder from './AlbumFinder.svelte';
  import AlbumPlaylistButton from './AlbumPlaylistButton.svelte';
  import { releaseAlbum } from './AlbumRef';
  import { discSources, releaseSources, type AlbumCard, type DiscSource } from './AlbumSearch';
  import PlatformLogo from './PlatformLogo.svelte';
  import type { AlbumTab } from './Editions';
  import LoaderCircle from '@lucide/svelte/icons/loader-circle';
  import Play from '@lucide/svelte/icons/play';
  import Search from '@lucide/svelte/icons/search';
  import Radio from '@lucide/svelte/icons/radio';
  import { servicePlayer } from './ServicePlayers';
  import Shuffle from '@lucide/svelte/icons/shuffle';
  import TrackFilters from './TrackFilters.svelte';
  import { listingTrack,trackView } from './TrackFilters';
  import { chartMetrics,popularityContext,type PopularityContext } from './Popularity';
  import PopularityBadge from './PopularityBadge.svelte';
  import { artistKey, releaseCount, releaseName, releaseType, trackCount, type Release, type Credit, type Listing } from './Artists';
  import type { TrackInfo } from './TrackInfo';
  import { initialColors, paintPortrait } from './ArtistColors';
  import type { ArtistProfile } from './ArtistProfile.svelte';
  import type { CloudTrack } from './SoundCloud';
  import { art, type PlaybackList, type Session, type Song } from './Session.svelte';
  import { formatTime } from './Player';
  import { coverImage, trackImage } from './Artwork';
  import TrackWindow from './TrackWindow.svelte';
  import TrackTitle from './TrackTitle.svelte';
  import { artistLabel } from './UploadCredit';

  let { profile, player, main, back, musicRow, inspect, prioritize, leaveRow, clear, from, openAlbum,artistFiles,rows }: {
    artistFiles:Song[];rows:Snippet<[Song[]]>;
    openAlbum:(card:AlbumCard)=>void;
    profile:ArtistProfile; player:Session; main:HTMLElement; back:()=>void; from:string;
    musicRow:Snippet<[CloudTrack,number,PlaybackList?,Credit?,Listing?]>; inspect:(track:TrackInfo)=>void;
    prioritize:(track?:CloudTrack)=>void; leaveRow:()=>void; clear:()=>void;
  } = $props();
  const groups = ['Альбомы и EP','Синглы','Участие'] as const;
  const labels={...services,search:'Поиск альбомов'};
  const album = $derived(profile.album);
  const portrait = $derived(album ? profile.editionArt || album.artwork : profile.avatar || profile.artist.image || profile.own[0]?.artwork);
  const performer=$derived({...profile.artist,name:profile.name});
  const playlistAlbum=$derived(album && releaseAlbum(album,performer,profile.showingSet?'soundcloud':profile.source,profile.selectedEdition));
  const base = $derived(initialColors(artistKey(profile.artist)));
  let backdrop = $state<HTMLCanvasElement>();
  let photo = $state<{canvas:HTMLCanvasElement; colors:typeof base}>();
  const current = $derived(!album && photo?.canvas===backdrop ? photo : undefined);
  const colors = $derived(current?.colors ?? base);
  const set=$derived(profile.showingSet ? album?.soundcloud : undefined);
  const title = $derived(album ? (set?.title || profile.source!=='archive' && profile.selectedEdition?.title || releaseName(album)) : profile.name);
  const count=$derived(set?.total ?? profile.selectedEdition?.tracks.length ?? (album?.guest ? album.tracks.length : album?.count));
  const metadata = $derived(album ? [artistLabel(set?.artist || profile.selectedEdition?.artist || profile.name),(set?.date || profile.selectedEdition?.date || album.date).slice(0,4),count ? trackCount(count) : ''] :
    [profile.genre,profile.own.length ? releaseCount(profile.own.length) : '',profile.library.all.length ? trackCount(profile.library.all.length) : '']);
  const heading = $derived(album ? [releaseType(album),set ? 'SoundCloud' : profile.source==='all' ? album.card && services[album.card.provider] : labels[profile.source]].filter(Boolean).join(' · ') : 'Исполнитель');
  const tracks = $derived(profile.playable);
  const platforms=$derived(profile.tabs);
  $effect(()=>{
    if (!player.autoArchive || !album || album.guest || album.count<3 || album.tracks.length!==album.count ||
        !tracks.some(t=>t.access==='widget' && !t.fromLikes && !player.offline.has(t.url))) return;
    const timer=window.setTimeout(()=>void profile.prepareArchive(),200);
    return ()=>clearTimeout(timer);
  });
  const offline=$derived(tracks.filter(t=>player.offline.has(t.url)).length);
  const saveable=$derived(profile.entries.flatMap(row=>row.track ?? profile.backup(row.credit) ?? [])
    .filter(t=>!player.offline.has(t.url) && !player.saving.has(t.url) && player.hasDownload(t)));
  const overview = $derived(!album && profile.tab==='Обзор');
  const entries = $derived(overview ? profile.entries.slice(0,5) : profile.entries);
  const filtered = $derived(!album && profile.tab==='Треки');
  const filters=$derived(album ? profile.albumFilters : filtered ? profile.trackFilters : undefined);
  const popular=$derived(filters?.order?.field==='popularity');
  $effect(()=>{if(popular)profile.loadPopularity();});
  const charts=$derived(popular ? chartMetrics(entries,profile.popular.rows) : undefined);
  const view=$derived(trackView(entries,filters,player,row=>listingTrack(row,set?'soundcloud':profile.selectedEdition?.provider ?? 'apple',charts?.get(row))));
  setContext<PopularityContext>(popularityContext,{get view(){return view.popularity;}});
  const playback=$derived(filters?.order && {
    tracks:uniqueTracks(view.items.flatMap(row=>row.track ?? [])),source:{...profile.queueSource,sorted:true}
  });
  $effect(()=>{
    if (filtered && !profile.loadingDisc && !profile.matching) void profile.loadOtherTracks();
  });
  const otherGroups=$derived.by(()=>profile.otherTracks.flatMap(group=>{
    const {items:rows,indices}=trackView(group.rows,filters,player,row=>listingTrack(row,group.source));
    const playback=filters?.order && {tracks:rows.flatMap(row=>row.track ?? []),
      source:{kind:'artist' as const,key:group.key,title:`${group.name} · ${services[group.source]}`,sorted:true}};
    return rows.length ? [{...group,rows,indices,playback}] : [];
  }));
  const otherCount=$derived(otherGroups.reduce((count,group)=>count+group.rows.length,0));
  const allCount=$derived(entries.length+profile.otherTracks.reduce((count,group)=>count+group.rows.length,0));
  const sectionTitle = $derived(album ? (profile.source==='all' ? 'Треклист' : labels[profile.source]) : filtered ? 'Все треки' : 'Слушать сейчас');
  const multiDisc = $derived(!!album && !filters?.order && entries.some(row=>(row.display ?? row.credit).disc>1));
  const total=$derived(entries.reduce((sum,row)=>sum+(row.display?.durationMs ?? row.track?.durationMs ?? row.credit.durationMs ?? 0),0));

  function chooseEdition(source:AlbumTab,refresh=false) {
    clear();
    void profile.selectSource(source,refresh);
  }

  function moveTab(event:KeyboardEvent,index:number) {
    if (event.altKey || event.ctrlKey || event.metaKey) return;
    const count=platforms.length;
    const at=event.key==='Home' ? 0 : event.key==='End' ? count-1 : event.key==='ArrowLeft' ? (index+count-1)%count :
      event.key==='ArrowRight' ? (index+1)%count : -1;
    if (at<0) return;
    event.preventDefault();
    const buttons=(event.currentTarget as HTMLElement).parentElement?.querySelectorAll('button');
    buttons?.[at]?.focus();
    chooseEdition(platforms[at].source);
  }

  function select(tab:ArtistProfile['tab']) {
    clear();
    if (profile.tab!==tab) profile.discSource='all';
    profile.tab=tab;
    if (tab==='Альбомы и EP' && !profile.albumQuery) profile.albumQuery=profile.name;
    main.scrollTop=0;
  }

  async function open(release:Release) {
    clear();
    profile.albumScroll=main.scrollTop;
    void profile.openRelease(release,profile.discSource);
    await tick();
    if (profile.albumId===release.id) main.scrollTop=0;
  }

  function showPortrait(event:Event) {
    const img=event.currentTarget as HTMLImageElement;
    if (!img.isConnected || !backdrop || album) return;
    photo={canvas:backdrop,colors:paintPortrait(backdrop,img) ?? base};
  }

  function retryPortrait(event:Event) {
    const img=event.currentTarget as HTMLImageElement;
    if (!img.isConnected) return;
    if (img.crossOrigin) {
      img.removeAttribute('crossorigin');
      img.src=img.src;
    } else photo=undefined;
  }

</script>

{#snippet platform(source:DiscSource,names?:string[])}
  <span class="platform" data-platform={source} title={names?.join(' · ')}>
    <PlatformLogo {source} />
    <span class="platformName">{services[source]}</span>
    {#if names && names.length>1}<b>+{names.length-1}</b>{/if}
  </span>
{/snippet}

{#snippet covers(group:typeof groups[number] | 'Другие издания')}
  {const all=$derived(profile.groups[group])}
  {const filters=$derived(overview || group==='Другие издания' ? [] : discSources.map(source=>({source,items:all.filter(item=>releaseSources(item).includes(source))})).filter(f=>f.items.length))}
  {const items=$derived(filters.find(f=>f.source===profile.discSource)?.items ?? all)}
  {#if items.length}
    <div class="sectionHead">
      <h2>{group} <span class="count">{items.length}</span></h2>
      {#if overview && group!=='Другие издания'}<button class="minor" onclick={()=>select(group)}>Смотреть все <ArrowRight /></button>{/if}
    </div>
    {#if filters.length>1}
      <div class="discFilters" role="group" aria-label="Площадки релизов">
        <button aria-pressed={items===all} onclick={()=>profile.discSource='all'}>Все <b>{all.length}</b></button>
        {#each filters as filter (filter.source)}
          <button data-disc={filter.source} aria-pressed={profile.discSource===filter.source}
            onclick={()=>profile.discSource=filter.source}><PlatformLogo source={filter.source} />{services[filter.source]} <b>{filter.items.length}</b></button>
        {/each}
      </div>
    {/if}
    <div class={['releases',{preview:overview}]}>
      {#each items.slice(0,overview ? 6 : undefined) as item (item.id)}
        {const first=$derived(profile.library.byRelease.get(item.id)?.find(row=>row.track)?.track)}
        {const sources=$derived(releaseSources(item))}
        {const names=$derived(sources.map(source=>services[source]))}
        {const selected=$derived(sources.find(s=>s===profile.discSource) ?? sources[0])}
        {const version=$derived(profile.discSource==='all' || profile.discSource==='apple' ? undefined : item[profile.discSource] ?? item.card)}
        {const size=$derived(version && 'total' in version ? version.total : version?.count ?? item.count)}
        {const saved=$derived(releaseAlbum(item,performer,profile.discSource))}
        <div class="releaseCard">
          <button class="album release" data-release={item.id} title={releaseName(item)}
            aria-label="Открыть релиз: {releaseName(item)}" onclick={()=>open(item)}
            onpointerenter={()=>prioritize(first)} onpointerleave={leaveRow} onfocus={()=>prioritize(first)} onblur={leaveRow}>
            <span class="artBox">
              <img alt="" loading="lazy" decoding="async" referrerpolicy="no-referrer" {...coverImage(version?.artwork || item.artwork || art('Solstice'),'card',item.artwork,art('Solstice'))} />
              <span><ArrowRight /></span>
            </span>
            <strong>{releaseName(item)}</strong>
            <small>{[(version?.date || item.date).slice(0,4),releaseType(item),size ? trackCount(size) : ''].filter(Boolean).join(' · ')}</small>
            {#if selected}{@render platform(selected,names)}{/if}
          </button>
          {#if saved}<AlbumPlaylistButton {player} item={saved} set={item.soundcloud} rows={profile.library.byRelease.get(item.id)} />{/if}
        </div>
      {/each}
    </div>
  {/if}
{/snippet}

{#snippet tracklist()}
  <div class="sectionHead listTitle">
    <h2>{sectionTitle} {#if entries.length || !profile.tabLoading}<span class="count">{overview ? tracks.length : view.items.length}</span>{/if}</h2>
    {#if overview}
      <button class="minor" onclick={()=>select('Треки')}>Все треки <ArrowRight /></button>
    {:else if filtered}
      <button class="available" aria-pressed={profile.onlyPlayable} onclick={()=>profile.onlyPlayable=!profile.onlyPlayable}>Только доступные</button>
    {:else if entries.length}
      <small class="muted" role="status">
        {#if profile.tabLoading || (profile.resolving && tracks.length<entries.length)}Ищем записи… · {/if}{#if total && profile.source!=='all'}{formatTime(total)} · {/if}Доступно в Sealify: {tracks.length} из {entries.length}
      </small>
    {/if}
  </div>
  {#if set && profile.setError}
    <p class="hint">SoundCloud вернул часть треклиста. <button class="minor" onclick={()=>profile.loadSet(true)}>Повторить</button></p>
  {:else if profile.albumError && album && !profile.selectedEdition && !set}
    <p class="hint">Не удалось загрузить весь треклист. <button class="minor" onclick={()=>album && profile.openRelease(album)}>Повторить</button></p>
  {:else if filtered && profile.incomplete.length}
    <p class="hint">{profile.batchError ? 'Не удалось загрузить треклисты.' : 'Некоторые релизы загружены частично.'}
      <button class="minor" disabled={profile.loadingBatch} onclick={()=>profile.loadMore()}>{profile.loadingBatch ? 'Загрузка…' : 'Загрузить ещё треклисты'} <ArrowRight /></button>
    </p>
  {/if}
  {#if filtered}
    <TrackFilters bind:filters={profile.trackFilters} total={allCount} found={view.items.length+otherCount} ready={player.counts.ready} popularity={view.popularity} loading={popular && profile.popular.loading} />
  {:else if album && entries.length}
    <TrackFilters bind:filters={profile.albumFilters} total={entries.length} found={view.items.length} ready={player.counts.ready} popularity={view.popularity} loading={popular && profile.popular.loading} />
  {/if}
  {#if popular && profile.popular.failed.length}
    <p class="hint" role="status">Не удалось загрузить топ: {profile.popular.failed.map(key=>services[key]).join(', ')}.
      <button class="minor" onclick={()=>profile.loadPopularity(true)}>Повторить</button>
    </p>
  {/if}
  {#if entries.length}
    <TrackWindow items={view.items} disabled={multiDisc} keyOf={row=>album ? row.credit.id : row.track?.url ?? `credit:${row.credit.id}`}>
    {#snippet children(row,i)}
    {const label=$derived(row.display ?? row.credit)}
    {const number=$derived(album && label.number || (view.indices?.[i] ?? i)+1)}
    {#if multiDisc && label.disc!==(view.items[i-1]?.display ?? view.items[i-1]?.credit)?.disc}<p class="hint">Диск {label.disc}</p>{/if}
    {#if row.track}
      {@render musicRow(row.track, number-1, playback, row.display, row)}
    {:else}
      {const backup=$derived(album && profile.backup(row.credit))}
      {const artwork=$derived(profile.editionArt || row.release?.artwork || album?.artwork)}
      <div class="track creditRow" title={backup ? 'Сначала сохраните локальную копию' : 'Для этого трека нет доступной записи в Sealify'}>
        <span class="num">{String(number).padStart(2,'0')}</span>
        <span class="thumb"><Disc /><img alt="" loading="lazy" referrerpolicy="no-referrer" {...trackImage(label.page || label.id,artwork,'thumb',row.release?.artwork,album?.artwork)} /></span>
        <button class="text" disabled={!!set} title="О треке" aria-label="О треке: {label.title}"
          onclick={()=>inspect({...label,id:label.page || label.id,credit:label,release:row.release,
            artwork,source:set ? 'SoundCloud' : profile.source==='all' ? services[profile.selectedEdition?.provider ?? 'apple'] : labels[profile.source]})}>
          {#if set && profile.loadingSet}<strong>Загружаем трек…</strong>{:else}<TrackTitle item={label} />{/if}<small>{artistLabel(label.artist)}</small>
        </button>
        {#if popular}<PopularityBadge row={view.popularity?.byId.get(label.page ?? label.id)} selected={filters?.order?.source} />{/if}
        {#if !album && row.release}
          <button class="minor recordLink" onclick={()=>row.release && open(row.release)}>{releaseName(row.release)}</button>
        {:else if backup}
          <button class="minor queued" disabled={player.saving.has(backup.url)} onclick={()=>player.requestDownload([backup])}>
            <Download /> {player.saving.has(backup.url) ? 'Загрузка…' : 'Скачать'}
          </button>
        {:else if album && !row.credit.editionOnly}
          <button class="minor checkSource" disabled={profile.resolving} aria-label="Найти запись: {row.credit.title}"
            title="Проверить другие источники" onclick={()=>profile.checkSources(row.credit)}>
            {#if profile.checkingId===row.credit.id}<LoaderCircle class="spin" />{:else}<Search />{/if}Найти запись
          </button>
        {/if}
        <time>{label.durationMs ? formatTime(label.durationMs) : '—:—'}</time>
      </div>
    {/if}
    {/snippet}
    </TrackWindow>
  {:else if !filtered || (!view.filtered && !otherCount && !profile.loadingOthers)}
    {#if album && (profile.source!=='all' || !profile.busy) && !profile.loadingAlbum}
      {#if profile.tabLoading}
        <p class="loading" role="status"><LoaderCircle class="spin" /> Загружаем треклист…</p>
      {:else}
        <p class="hint" role="status">{profile.tabError ? 'Не удалось загрузить издание.' : 'Не удалось однозначно определить издание.'}
          <button class="minor" onclick={()=>chooseEdition('search')}><Search />Найти альбом</button>
          <button class="minor" onclick={()=>profile.source==='all' && album ? profile.openRelease(album) : chooseEdition(profile.source,true)}>Повторить</button>
        </p>
      {/if}
    {:else if profile.busy}<p class="hint" role="status">Загружаем треки…</p>
    {:else}<p class="hint">Для прослушивания пока нет доступных записей.</p>{/if}
  {/if}
  {#if !album && profile.more}
    <button class="minor moreTracks" disabled={profile.loadingFeed} onclick={()=>profile.loadFeed()}>Загрузить ещё треки <ArrowRight /></button>
  {/if}
{/snippet}

<section class="artistPage" aria-label="Профиль исполнителя">
  <div class="crumbs">
    <button class="minor goBack" onclick={back} aria-label="Назад" title="Назад · Esc"><ArrowLeft /> {album && !profile.standalone ? profile.name : from}</button>
    {#if profile.busy}<LoaderCircle class="spin" aria-label="Загрузка профиля" />{/if}
  </div>
  {#key profile.albumId}
    <div class={['artistHero','appear',{albumHero:!!album,artistBanner:!album,night:colors.dark}]}
      style:--hue={colors.hue} style:--sat={colors.saturation}>
      {#if album}
        <div class="grooves" aria-hidden="true"></div>
        <div class="record" aria-hidden="true">
          <div class="vinyl"></div>
          {#key portrait}<img class="label" alt="" referrerpolicy="no-referrer" {...coverImage(portrait || art('Solstice'),'large',album.artwork,art('Solstice'))} />{/key}
        </div>
      {:else}
        {#key portrait}
          <canvas bind:this={backdrop} class={['backdrop',{ready:!!current}]} width="128" height="128" aria-hidden="true"></canvas>
          <div class="avatar" aria-hidden="true">
            {#if !current}{Array.from(title.trim())[0]?.toUpperCase()}{/if}
            {#if portrait}
              <img class={{ready:!!current}} crossorigin="anonymous" referrerpolicy="no-referrer" src={portrait} alt=""
                onload={showPortrait} onerror={retryPortrait} />
            {/if}
          </div>
        {/key}
      {/if}
      <div class="heroCopy">
        <div class="eyebrow">{#if album}<Disc />{:else}<AudioLines />{/if}{heading}</div>
        <h1 class={{long:title.length>18}} title={title}>{album ? title : artistLabel(title,profile.artist.handle)}</h1>
        <p title={metadata.filter(Boolean).join(' · ')}>{metadata.filter(Boolean).join(' · ')}</p>
        <div class="heroButtons">
          {#if tracks.length}
            <button class="solid listenAll" disabled={playback?.tracks.length===0} onclick={()=>player.startCollection(playback?.tracks ?? tracks,playback?.source ?? profile.queueSource)} onpointerenter={()=>prioritize((playback?.tracks ?? tracks)[0])} onpointerleave={leaveRow}>
              <Play />{playback ? view.filtered ? 'Слушать найденные' : 'Слушать по порядку' : album ? 'Слушать релиз' : 'Слушать всё'}
            </button>
            {#if tracks.length>1}<button class="icon" aria-label="Включить вперемешку" title="Включить вперемешку" onclick={()=>player.startCollection(tracks,profile.queueSource,true)}><Shuffle /></button>{/if}
          {:else if overview && artistFiles.length}
            <button class="solid" onclick={()=>player.startSongs(artistFiles,{kind:'artist',key:`files:${artistKey(profile.artist)}`,title:`${profile.name} · На компьютере`})}><Play />Слушать с компьютера</button>
          {:else if profile.tabLoading}
            <span class="preparing">{labels[profile.source]}</span>
          {:else if album && profile.source!=='all' && !entries.length}
            <button class="solid" onclick={()=>chooseEdition('all')}>Все источники</button>
          {:else if profile.resolving}
            <span class="preparing">Ищем доступные записи…</span>
          {:else if album && entries.length}
            <button class="solid" onclick={()=>profile.checkSources()}><Search /> Проверить ещё раз</button>
          {:else if !album && !filtered && profile.own.length}
            <button class="solid" onclick={()=>select('Треки')}><Disc /> Все треки</button>
          {:else}<span class="preparing">Нет доступных записей</span>{/if}
          {#if playlistAlbum}
            <AlbumPlaylistButton {player} item={playlistAlbum} set={album?.soundcloud} rows={profile.entries}
              tracks={profile.selectedEdition?.page===playlistAlbum.page?profile.selectedEdition.tracks:undefined} />
          {/if}
        </div>
      </div>
    </div>
  {/key}
  {#if album}
    <div class="editions">
      <div class="editionTabs" role="tablist" aria-label="Источники релиза">
        {#each platforms as tab,i (tab.source)}
          {const selected=$derived(profile.source===tab.source)}
          <button type="button" class="edition" id="edition-{tab.source}" data-edition={tab.source}
            role="tab" aria-selected={selected} tabindex={selected ? 0 : -1} aria-controls="edition-tracks"
            aria-label={labels[tab.source]} onclick={()=>chooseEdition(tab.source)} onkeydown={e=>moveTab(e,i)}>
            {#if tab.source==='search'}<Search />Поиск{:else if tab.source==='all'}Все{:else}<PlatformLogo source={tab.source} />{services[tab.source]}{/if}
            {#if selected && profile.tabLoading}<LoaderCircle class="spin" />{:else if tab.count}<b>{tab.count}</b>{/if}
          </button>
        {/each}
      </div>
      <div class="copies">
        {const official=$derived(servicePlayer(profile.selectedEdition?.page || (profile.source==='apple' && !album.card ? album.page : undefined)))}
        {#if official}<button class="minor" onclick={()=>player.showPlayers(official?.page)}><Radio />Плеер площадки</button>{/if}
        {#if offline}<small>Офлайн: {offline} из {entries.length}</small>{/if}
        {#if player.batch?.id===album.id}
          <small role="status">Загружено: {player.batch.done} из {player.batch.total}</small>
          <button class="minor" onclick={()=>player.cancelBatch()}>Остановить</button>
        {:else if saveable.length && !(profile.tabLoading && profile.source==='archive')}
          <button class="minor queued saveRelease" disabled={!!player.batch} onclick={()=>player.requestDownload(saveable,album!.id,title)}>
            <Download /> Скачать {saveable.length===entries.length ? 'релиз' : `· ${saveable.length}`}
          </button>
        {:else if profile.source==='all' && !offline && platforms.some(tab=>tab.source==='archive' && !tab.count)}
          <button class="minor" onclick={()=>chooseEdition('archive')}><Download /> Найти для загрузки</button>
        {/if}
      </div>
    </div>
  {/if}
  {#if !album}
    <div class="profileTabs" role="group" aria-label="Разделы исполнителя">
      {#each ['Обзор','Треки',...groups] as tab}
        {#if tab==='Обзор' || tab==='Треки' || tab==='Альбомы и EP' || profile.groups[tab as typeof groups[number]].length}
          <button aria-pressed={profile.tab===tab} onclick={()=>select(tab as ArtistProfile['tab'])}>{tab}</button>
        {/if}
      {/each}
    </div>
    {#if profile.discError && !profile.releases.length || ((profile.feedError || profile.soundsError) && !profile.library.playable.length && (filtered || !profile.own.length))}
      <p class="hint">{profile.discError ? 'Не удалось загрузить дискографию.' : 'Не удалось загрузить треки исполнителя.'} <button class="minor" onclick={()=>profile.load()}>Повторить</button></p>
    {/if}
    {#if profile.limited && !filtered}<p class="hint">Каталог вернул часть дискографии. Откройте релиз, чтобы загрузить его треклист.</p>{/if}
    {#if profile.tab==='Альбомы и EP' && profile.setsError}
      <p class="hint">Не удалось загрузить альбомы SoundCloud. <button class="minor" onclick={()=>profile.loadSoundAlbums(undefined,true)}>Повторить</button></p>
    {:else if profile.tab==='Альбомы и EP' && profile.setsLimited}
      <p class="hint">SoundCloud показал часть альбомов исполнителя.</p>
    {/if}
  {/if}
  {#if overview}
    {#if artistFiles.length}
      <section class="artistFiles" aria-label="На компьютере">
        <div class="sectionHead"><h2>На компьютере <span class="count">{artistFiles.length}</span></h2></div>
        {@render rows(artistFiles)}
      </section>
    {/if}
    {@render covers('Альбомы и EP')}
    {#if tracks.length || (!profile.releases.length && !artistFiles.length)}{@render tracklist()}{/if}
    {@render covers('Синглы')}
    {@render covers('Участие')}
  {:else if album}
    <div role="tabpanel" id="edition-tracks" tabindex="0" aria-labelledby="edition-{profile.source}" aria-busy={profile.tabLoading}>
      {#if profile.source==='search'}<AlbumFinder {profile} {openAlbum} {player} />{:else}{@render tracklist()}{/if}
    </div>
  {:else if filtered}
    {@render tracklist()}
    {#if otherCount}
      <section class="otherProfiles" aria-labelledby="other-profiles-heading">
        <div class="sectionHead"><h2 id="other-profiles-heading">Другие профили <span class="count">{otherCount}</span></h2></div>
        {#each otherGroups as group,i (group.key)}
          <section class="otherGroup" data-profile={group.key} aria-label="{group.name} · {services[group.source]} · {group.genre || `Профиль ${i+1}`}">
            <div class="otherHeading">
              <h3>{group.name}</h3>
              {@render platform(group.source)}
              {#if group.genre}<span>{group.genre}</span>{/if}
              <small>{trackCount(group.rows.length)}</small>
            </div>
            <TrackWindow items={group.rows} keyOf={row=>row.credit.id}>
              {#snippet children(row,i)}
                {const index=$derived(group.indices?.[i] ?? i)}
                {#if row.track}
                  {@render musicRow(row.track,index,group.playback)}
                {:else}
                  <div class="track creditRow" title="У площадки нет ссылки на запись">
                    <span class="num">{String(index+1).padStart(2,'0')}</span>
                    <span class="thumb"><Disc /><img alt="" loading="lazy" referrerpolicy="no-referrer" {...trackImage(row.credit.id,row.artwork,'thumb')} /></span>
                    <button class="text" aria-label="О треке: {row.credit.title}" onclick={()=>inspect({...row.credit,artwork:row.artwork,credit:row.credit,source:services[group.source]})}>
                      <TrackTitle item={row.credit} /><small>{artistLabel(row.credit.artist)}</small>
                    </button>
                    <time>{row.credit.durationMs ? formatTime(row.credit.durationMs) : '—:—'}</time>
                  </div>
                {/if}
              {/snippet}
            </TrackWindow>
          </section>
        {/each}
      </section>
    {/if}
    {#if profile.loadingOthers}<p class="loading" role="status"><LoaderCircle class="spin" /> Загружаем треки других профилей…</p>{/if}
  {:else}
    {@render covers(profile.tab as typeof groups[number])}
    {#if profile.tab==='Альбомы и EP' && profile.groups['Другие издания'].length}
      <details class="uncertain">
        <summary>Другие издания Яндекс Музыки · {profile.groups['Другие издания'].length}</summary>
        <p class="hint">Эти совместные релизы могут относиться к одноимённому исполнителю.</p>
        {@render covers('Другие издания')}
      </details>
    {/if}
    {#if profile.tab==='Альбомы и EP' && !profile.groups['Альбомы и EP'].length}
      {#if profile.loadingDisc || profile.matching || profile.loadingFeed || profile.loadingSounds || profile.loadingSets}
        <p class="loading" role="status"><LoaderCircle class="spin" /> Ищем альбомы…</p>
      {:else}
        <p class="hint">Пока нет подтверждённых альбомов. Можно выбрать релиз из поиска.</p>
        <AlbumFinder {profile} {openAlbum} {player} />
      {/if}
    {/if}
  {/if}
  {#if !album && !filtered && profile.moreAlbums}
    <button class="minor moreTracks" disabled={profile.loadingDisc || profile.matching} onclick={()=>profile.loadMoreAlbums()}>
      {profile.loadingDisc ? 'Загружаем релизы…' : profile.moreError ? 'Повторить загрузку релизов' : 'Загрузить ещё релизы'} <ArrowRight />
    </button>
  {/if}
</section>

<style>
  .editions,.editionTabs,.copies,.edition{display:flex;align-items:center;gap:8px;flex-wrap:wrap}
  .editions{margin:1.15rem 0 .15rem;color:var(--muted);row-gap:12px}
  .edition{border:1px solid var(--rule);border-radius:99px;padding:.5rem .86rem;font-size:.85rem;font-weight:650;gap:6px;line-height:1.35;flex-wrap:nowrap}
  .edition b{font-size:.93em;font-weight:760;font-variant-numeric:tabular-nums}
  .edition:hover{background:var(--tint);color:var(--accent-ink)}
  .edition[data-edition=search]{color:var(--accent-ink);background:var(--accent-soft)}
  .edition[data-edition=search] :global(svg){width:1rem;height:1rem}
  .edition[aria-selected=true]{color:#fffaf4;background:#352922;border-color:#352922}
  .edition[aria-selected=true] b{color:var(--accent-light)}
  .edition:focus-visible{outline:2px solid var(--accent);outline-offset:2px}
  .edition :global(.lucide){height:1em}
  .editions .copies:empty{display:none}
  #edition-tracks .loading{margin:2rem 0;justify-content:flex-start}
  @media(max-width:850px){.editionTabs{gap:5px}.edition{padding:.47rem .63rem;font-size:.78rem;gap:4px}}
  .copies{margin-left:auto;gap:14px}
  .editions :global(.lucide){width:1.05rem}
  .crumbs,.artistHero,.profileTabs{display:flex;align-items:center}
  .crumbs{height:2.65rem;padding-bottom:.6rem;justify-content:space-between;color:var(--muted)}
  .goBack{max-width:90%;overflow:hidden;text-overflow:ellipsis;height:100%;gap:.65rem}
  .goBack:hover :global(svg){transform:translateX(-3px)}
  .artistHero{--size:clamp(194px,min(23vw,31vh),340px);height:var(--size);isolation:isolate;position:relative;overflow:hidden;border-radius:calc(var(--round) + 6px);box-shadow:inset 0 1px 0 #fff9,0 1px 0 #5b301827}
  .albumHero{background:radial-gradient(ellipse at 82% 115%,#c86242 0%,transparent 49%),radial-gradient(ellipse at 66% -10%,#ffd69f 3%,transparent 58%),linear-gradient(110deg,#f5e6d6 0%,#ffdcc1 37%,#f59671 79%,#ee9f80)}
  .artistBanner{
    --paper:hsl(var(--hue) calc(56% * var(--sat)) 94%);--wash:hsl(var(--hue) calc(62% * var(--sat)) 73%);
    --ink:hsl(var(--hue) calc(25% * var(--sat)) 11%);--caption:hsl(var(--hue) calc(64% * var(--sat)) 25%);
    --glow:hsl(var(--hue) calc(71% * var(--sat)) 44%);background:var(--wash);
  }
  .artistBanner.night,:global(:root[data-tone=dark]) .artistBanner{
    --paper:hsl(var(--hue) calc(32% * var(--sat)) 11%);--wash:hsl(var(--hue) calc(49% * var(--sat)) 26%);
    --ink:white;--caption:hsl(var(--hue) calc(91% * var(--sat)) 83%);--glow:hsl(var(--hue) calc(77% * var(--sat)) 43%);
  }
  .backdrop{position:absolute;inset:-18% -7%;width:114%;height:136%;object-fit:cover;object-position:50% 45%;filter:blur(16px) saturate(1.5);z-index:-2}
  .artistBanner::before{content:'';position:absolute;inset:0;z-index:-1;background:
    linear-gradient(103deg,var(--paper),color-mix(in srgb,var(--paper) 84%,transparent) 25%,color-mix(in srgb,var(--paper) 65%,transparent) 48%,transparent 75%),
    linear-gradient(160deg,transparent 32%,color-mix(in srgb,var(--wash) 22%,transparent) 68%,color-mix(in srgb,var(--glow) 53%,transparent))}
  .avatar{position:absolute;left:79%;top:50%;transform:translate(-50%,-50%);height:78%;aspect-ratio:1;display:grid;place-items:center;
    font-size:calc(var(--size) * .34);font-weight:800;color:var(--ink);background:linear-gradient(145deg,var(--paper),var(--wash));
    border-radius:50%;box-shadow:0 0 0 2px #ffffff8c,0 10px 32px #14150124;pointer-events:none}
  .avatar::before{content:'';position:absolute;inset:-120%;z-index:-1;border-radius:50%;--gap:clamp(11px,1.55vw,19px);
    background:repeating-radial-gradient(closest-side,transparent 0 calc(var(--gap) - 1.6px),#fffb calc(var(--gap) - .85px),transparent var(--gap));
    mask-image:radial-gradient(closest-side,transparent 29%,black 33%,#0009 68%,transparent)}
  .avatar img{position:absolute;inset:0;width:100%;height:100%;border-radius:inherit}
  .avatar img,.backdrop{opacity:0;transition:opacity var(--smooth) var(--ease)}
  .avatar img.ready,.backdrop.ready{opacity:1}
  .artistBanner .heroCopy{color:var(--ink);width:64%}
  .artistBanner .eyebrow,.artistBanner .eyebrow :global(svg){color:var(--caption)}
  .artistBanner .heroCopy p,.artistBanner .preparing{color:var(--ink);opacity:.8}
  .artistBanner .solid{background:var(--ink);color:var(--paper)}
  .artistBanner .solid:hover{background:color-mix(in srgb,var(--ink) 87%,var(--paper))}
  .artistBanner .icon{color:var(--ink);background:#ffffff35;border-color:#fff8}
  .artistBanner.night .icon,:global(:root[data-tone=dark]) .artistBanner .icon{background:#ffffff1c;border-color:#ffffff50}
  .artistBanner .icon:hover{background:#ffffff4d;color:var(--ink)}
  @media(max-width:830px){.heroButtons{gap:.44rem}.heroButtons .solid{padding-inline:1rem;font-size:.89rem}}
  .grooves{position:absolute;inset:0;z-index:-1;background:repeating-radial-gradient(circle at 78% 50%,transparent 0,transparent 15px,#fffcdf52 16px,transparent 17px);mask-image:linear-gradient(90deg,transparent 31%,black 86%)}
  .heroCopy{padding-left:clamp(25px,3.5vw,66px);width:61%;color:#33221c;z-index:1}
  .eyebrow{font-size:.74rem;letter-spacing:.15em;gap:8px;color:#924527}
  h1{font-size:clamp(3rem,min(5.45vw,7.9vh),6rem);font-weight:800;letter-spacing:-.065em;line-height:1.12;margin:.36rem 0 .45rem -.045em;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
  h1.long{font-size:clamp(1.7rem,min(3.1vw,4.5vh),3.75rem);display:-webkit-box;line-clamp:2;-webkit-line-clamp:2;-webkit-box-orient:vertical;white-space:normal;overflow-wrap:anywhere}
  .heroCopy p,.preparing{color:#6a4636;font-size:.98rem;font-weight:600;letter-spacing:-.014em;white-space:nowrap;text-overflow:ellipsis;overflow:hidden;line-height:1.55}
  .heroButtons{margin-top:clamp(12px,2.3vh,26px);min-height:2.85rem}
  .listenAll :global(svg){fill:currentColor;stroke-width:1}
  .record{position:absolute;right:22%;top:50%;transform:translate(50%,-50%);height:77%;aspect-ratio:1;isolation:isolate;filter:drop-shadow(0 10px 20px #5c291e59)}
  .vinyl,.label{position:absolute;inset:0;margin:auto;aspect-ratio:1;border-radius:50%}
  .vinyl{background:repeating-radial-gradient(circle,#fff1 0px,transparent 1px,#0003 2px,transparent 3px),conic-gradient(from -50deg,#171311,#504a44 12%,#1d1a19 18%,#101010 28%,#39322e 43%,#141111 47%,#4e4542 60%,#1d1918 68%,#101010 84%,#36302d 95%,#171311);box-shadow:inset 0 0 0 3px #25201f,inset 0 0 0 4px #ffffff47,inset 0 0 0 8px #151312}
  .vinyl{transform:translateX(33%) scale(.98);transition:transform calc(520ms / var(--motion-speed)) var(--ease)}
  @starting-style{.vinyl{transform:translateX(-10%) scale(.98) rotate(-25deg)}}
  .label{height:100%;border-radius:9px;transform:translateX(-14%);box-shadow:0 5px 16px #190e0661,0 0 0 1px #ffffff52;object-fit:cover;background:#e9b597}
  .profileTabs{border-bottom:1px solid var(--rule);gap:clamp(20px,2.4vw,48px);margin-top:.65rem;overflow:auto;scrollbar-width:none}
  .uncertain{margin-top:1.5rem}
  .uncertain summary{cursor:pointer;color:var(--accent-ink);font-weight:650}
  .profileTabs button{position:relative;flex:none;padding:1.12rem 0;font-size:1rem;font-weight:680;letter-spacing:-.02em;color:var(--muted)}
  .profileTabs button[aria-pressed=true],.profileTabs button:hover{color:#2c211c}
  .profileTabs button::after{content:'';position:absolute;inset:auto 0 0;height:3px;border-radius:3px;background:var(--accent);transform:scaleX(0);transition:transform var(--smooth) var(--ease)}
  .profileTabs button[aria-pressed=true]::after{transform:scaleX(1)}
  .releases{display:grid;grid-template-columns:repeat(6,minmax(0,1fr));gap:1.7rem clamp(14px,1.7vw,34px)}
  .release .artBox{margin-bottom:.6rem;border-radius:calc(var(--round) - 3px);box-shadow:0 4px 12px #4d332514}
  .release strong{font-size:1rem}
  .release small{font-size:.85rem}
  .discFilters{display:flex;gap:.45rem;flex-wrap:wrap;margin:-.25rem 0 1.15rem}
  .discFilters button{border-radius:99px;border:1px solid var(--rule);padding:.48rem .85rem;gap:.5rem;color:var(--muted);font-size:.88rem;font-weight:650}
  .discFilters button:hover{background:var(--tint)}
  .discFilters button[aria-pressed=true]{background:var(--accent-soft);border-color:var(--accent);color:var(--accent-ink)}
  .discFilters b,.platform b{font-variant-numeric:tabular-nums;font-size:.9em;opacity:.85}
  .platform{display:flex;align-items:center;gap:.38rem;min-width:0;height:1.45rem;color:var(--muted);font-size:.82rem;font-weight:650;margin-top:.3rem;pointer-events:none;--logo-size:clamp(16px,1.18rem,20px);--cloud-width:clamp(24px,1.78rem,30px)}
  .platformName{min-width:0;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
  .platform b{flex:none;padding:.07rem .32rem;background:var(--tint);border-radius:5px}
  .available{height:2.5rem;border:1px solid var(--rule);border-radius:99px;font-size:.88rem;padding-inline:1rem;gap:.55rem;color:var(--muted)}
  .available[aria-pressed=true]{background:var(--accent-soft);border-color:var(--accent);color:var(--accent-ink)}
  .creditRow{gap:1rem;color:#786f68;padding-block:9px}
  .creditRow .thumb{opacity:.62}
  .creditRow .text{flex:1;display:block;text-align:left}
  .creditRow .text:hover{color:var(--accent-ink)}
  .recordLink{display:block;max-width:27%;overflow:hidden;text-overflow:ellipsis}
  .creditRow time{margin-right:.5rem}
  .moreTracks{margin:1.5rem auto;display:flex}
  .otherGroup+.otherGroup{margin-top:1.6rem}
  .otherHeading{display:flex;align-items:center;gap:.9rem;color:var(--muted);font-size:.87rem;margin-bottom:.75rem}
  .otherHeading h3{font-size:1.06rem;letter-spacing:-.02em;margin:0;color:var(--text, #302923)}
  .otherHeading h3,.otherHeading>span{overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
  .otherHeading .platform{margin:0;font-size:inherit;flex:none}
  .otherHeading small{margin-left:auto;font-size:inherit;white-space:nowrap}
  .muted{color:var(--muted)}
  @media(max-width:960px){.releases{grid-template-columns:repeat(4,minmax(0,1fr))}.preview .releaseCard:nth-child(n+5){display:none}.heroCopy{width:58%}.artistHero{--size:190px}.avatar{left:81%}.heroButtons{margin-top:10px}}
  @media(max-height:650px){.artistHero{--size:170px}.profileTabs{margin-top:.25rem}.profileTabs button{padding:.88rem 0}.eyebrow{font-size:.68rem}h1{font-size:2.75rem}.heroButtons{margin-top:.55rem}.crumbs{height:2.1rem}}
</style>
