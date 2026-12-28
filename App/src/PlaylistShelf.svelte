<script lang="ts">
  import type { Snippet } from 'svelte';
  import ArrowLeft from '@lucide/svelte/icons/arrow-left';
  import Download from '@lucide/svelte/icons/arrow-down-to-line';
  import Play from '@lucide/svelte/icons/play';
  import Pause from '@lucide/svelte/icons/pause';
  import ListMusic from '@lucide/svelte/icons/list-music';
  import PlaylistActions from './PlaylistActions.svelte';
  import Pin from '@lucide/svelte/icons/pin';
  import PlaylistDetails from './PlaylistDetails.svelte';
  import Heart from '@lucide/svelte/icons/heart';
  import type { Session,Song } from './Session.svelte';
  import type { LibraryTab } from './LibraryPage.svelte';
  import type { CloudTrack } from './SoundCloud';
  import type { playlistCards } from './PlaylistCards';
  import { trackImage } from './Artwork';
  import { playlistLink } from './Playlists';
  import { likesLink } from './Likes';
  import { trackCount } from './Artists';
  import { downloadsTitle, formatTime } from './Player';
  import PlaylistTracks from './PlaylistTracks.svelte';
  import FilteredTracks from './FilteredTracks.svelte';
  import PlaylistGrid from './PlaylistGrid.svelte';
  import DiscoveryPanel from './DiscoveryPanel.svelte';
  import DiscoveryPlay from './DiscoveryPlay.svelte';
  import favoriteCover from './Assets/Seals/Seal02.webp';
  import offlineCover from './Assets/Offline.webp';
  import queueCover from './Assets/Seals/Seal07.webp';

  let {player,select,openPlaylists,cards,rows,musicRow}:{
    player:Session;select:(tab:LibraryTab)=>void;openPlaylists:(key?:string)=>void;
    cards:ReturnType<typeof playlistCards>;rows:Snippet<[(Song|string)[]]>;musicRow:Snippet<[CloudTrack,number]>;
  }=$props();
  const store=$derived(player.playlists);
  const shelves=$derived(store.shelves);
  const imported=$derived(store.current);
  const personal=$derived(store.personal);
  const list=$derived(imported??personal);
  const info=$derived(shelves.data.details[store.selected]);
  const likes=$derived(imported&&likesLink(imported.url));
  let discovery=$state<ReturnType<typeof DiscoveryPanel>>();
  const playable=$derived(imported?.tracks.filter(t=>player.canPlay(t)).length??player.personalTracks.filter(t=>!t.cloud||player.canPlay(t.cloud)).length);
  function transfer(url=''){
    player.playlistTransfer.prepare(url);select('import');
  }
  async function remove(){
    if(imported)await store.remove(imported.url);
    else if(personal){
      const key=personal.key;
      if(await shelves.remove(key)&&store.selected===key)store.selected='';
    }
    if(!store.selected)openPlaylists();
  }
  function listen(){
    if(imported)player.startCollection(imported.tracks,{kind:'playlist',key:imported.url,title:imported.title});
    else if(personal)player.startSongs(player.personalTracks,{kind:'playlist',key:personal.key,title:personal.title});
  }
  function edit(){
    if(personal)shelves.editor={key:personal.key,title:personal.title,songs:player.personalTracks};
    else if(imported)shelves.customize(imported.url,imported.title,imported.tracks[0]?.artwork);
  }
</script>

{#snippet special(id:'favorites'|'tracks'|'queue',title:string,cover:string,songs:Song[],recent:Song[])}
  {const key=$derived('system:'+id)}
  {const pinned=$derived(id==='queue'?shelves.queuePinned:shelves.pins.has(key))}
  {const pause=$derived(id==='queue'&&player.playing)}
  {const custom=$derived(shelves.data.details[key]?.cover)}
  {const duration=$derived(songs.reduce((ms,s)=>ms+(s.durationMs??0),0))}
  <article class={['special',{favorites:id==='favorites',queueCard:id==='queue'}]}>
    <button class="open" id={id==='queue'?'library-queue-card':'library-'+id} aria-label={title} onclick={()=>select(id)}>
      {#if custom}
        <span class="jackets" aria-hidden="true"><img alt="" src={custom} /></span>
      {:else if recent.length}
        <span class="jackets" aria-hidden="true">
          {#each recent as song (song.id)}
            <img alt="" referrerpolicy="no-referrer" decoding="async" {...trackImage(song.id,song.artwork,'player')} />
          {/each}
        </span>
      {:else}
        <img class="emptyCover" alt="" src={cover} />
      {/if}
      <i>{#if id==='favorites'}<Heart fill="currentColor" />{:else if id==='queue'}<ListMusic />{:else}<Download />{/if}</i>
      <span class="text"><strong>{title}</strong><small>{trackCount(songs.length)}{#if duration&&songs.every(s=>s.durationMs)}<span class="duration"> · {formatTime(duration)}</span>{/if}</small></span>
    </button>
    <button class="specialPin" aria-pressed={pinned} title={pinned?'Открепить':'Закрепить во вкладках'} aria-label="{pinned?'Открепить':'Закрепить'}: {title}" disabled={!shelves.ready||shelves.saving} onclick={()=>shelves.pin(key)}><Pin /></button>
    {#if songs.length}
      {const action=$derived((pause?'Пауза: ':'Слушать: ')+title)}
      <button class="quick" title={action} aria-label={action} disabled={id==='queue'&&player.busy}
        onclick={()=>id==='queue'?player.toggle():player.startSongs(songs,{kind:id==='favorites'?'favorites':'downloads',title})}>
        {#if pause}<Pause fill="currentColor" />{:else}<Play fill="currentColor" />{/if}
      </button>
    {/if}
  </article>
{/snippet}

<section class={['personal',{catalog:!list}]} aria-label="Коллекция плейлистов">
  {#if list}
    <div class="actions">
      <button class="icon back" title="Все плейлисты · Esc" aria-label="Все плейлисты" onclick={()=>openPlaylists()}><ArrowLeft /></button>
      {#if info?.cover}<img class="customCover" alt="" src={info.cover} />{/if}
      <div class="listInfo"><h2><bdi>{list.title}</bdi> <span class="count">{list.tracks.length}</span></h2><PlaylistDetails {info} /></div>
      <div class="listControls">
        {#if discovery && list.tracks.length}
          <DiscoveryPlay {player} listKey={store.selected} title={list.title} loading={discovery.loading()} prepare={discovery.prepare} cancel={discovery.cancel} />
        {/if}
        {#if playable}
          <button class="solid" onclick={listen}><Play fill="currentColor" />{playable===list.tracks.length?'Слушать всё':`Слушать доступные · ${playable}`}</button>
        {/if}
        <PlaylistActions {shelves} listKey={store.selected} title={list.title} {edit} {remove} busy={store.busy}
          refresh={imported&&(likes||playlistLink(imported.url)?.service==='soundcloud')?()=>transfer(imported?.url):undefined}
          refreshLabel={likes?'Обновить лайки':'Обновить по ссылке'} />
      </div>
    </div>
    {#if imported && !playable}<p>Выберите трек, чтобы найти доступную версию для прослушивания.</p>{/if}
    {#if personal && personal.tracks.length>player.personalTracks.length}<p>Некоторые файлы больше не доступны в медиатеке.</p>{/if}
    {#if imported || player.personalTracks.length}
      <FilteredTracks {player} items={imported?.tracks ?? player.personalTracks} source={{kind:'playlist',key:store.selected,title:list.title}}>
        {#snippet children(filtered)}
          {#if imported}<PlaylistTracks {player} tracks={imported.tracks} {musicRow} />{:else}{@render rows(player.personalTracks)}{/if}
          {#if player.discoverySettings.enabled}
            <div hidden={filtered}><DiscoveryPanel bind:this={discovery} {player} listKey={store.selected} title={list.title} tags={info?.tags}
              tracks={imported?.tracks} songs={personal ? player.personalTracks : undefined} /></div>
          {/if}
        {/snippet}
      </FilteredTracks>
    {:else}
      <div class="empty"><p>В плейлисте пока нет треков.</p><button class="minor" onclick={edit}>Добавить треки</button></div>
    {/if}
  {:else}
    <div class="fixedPair">
      {@render special('favorites','Любимые',favoriteCover,player.favorites,player.favoriteCovers)}
      {@render special('tracks',downloadsTitle,offlineCover,player.downloads,player.offlineCovers)}
      {@render special('queue','Очередь',queueCover,player.ordered,player.queueCovers)}
    </div>
    <PlaylistGrid {store} {cards} {openPlaylists} />
  {/if}
  {#if store.error||shelves.error}<p role="alert">{store.error||shelves.error}</p>{/if}
</section>

<style>
  .catalog{display:flex;flex-direction:column;flex:1;min-height:0;gap:clamp(10px,1.86vh,22px)}
  .fixedPair{display:grid;grid-template-columns:repeat(3,minmax(0,1fr));gap:var(--library-gap);flex:none}
  .special{--key:#ace9de;--shade:#203d48;position:relative;isolation:isolate;border-radius:var(--round);overflow:hidden;color:white;background:linear-gradient(108deg,var(--shade),#213238);box-shadow:var(--panel-shadow)}
  .favorites{--key:#ffb2cb;--shade:#49303d}
  .queueCard{--key:#ffcca6;--shade:#523731}
  .open{display:flex;gap:clamp(.55rem,1vw,1.1rem);justify-content:start;text-align:left;width:100%;height:clamp(6rem,12.8vh,8.2rem);padding:0 43% 0 clamp(.7rem,1.45vw,1.4rem);border-radius:inherit;box-shadow:inset 0 0 0 1px #fff2}
  .emptyCover{position:absolute;inset:0 0 0 auto;width:49%;height:100%;object-position:50% 44%;mask-image:linear-gradient(90deg,transparent,#000 49%);z-index:-1;transition:scale var(--smooth)}
  .jackets{position:absolute;inset:0 4% 0 auto;width:40%;display:flex;align-items:center;justify-content:end;z-index:-1;transition:scale var(--smooth) var(--ease)}
  .jackets img{position:relative;width:59%;aspect-ratio:1;max-height:84%;border-radius:12%;box-shadow:0 3px 14px #0007;outline:1px solid #ffffff38;outline-offset:-1px}
  .jackets img:first-child{z-index:2;rotate:6deg}.jackets img:nth-child(2){z-index:1;position:absolute;right:23%;rotate:-2deg;width:54%;max-height:78%}.jackets img:nth-child(3){position:absolute;right:47%;rotate:-10deg;width:50%;max-height:71%}
  .open:hover :is(.jackets,.emptyCover){scale:1.045}.open i,.quick{background:var(--key);color:var(--shade);display:grid;place-items:center;flex:none;border-radius:50%;width:3rem;height:3rem}
  .open strong{font-size:clamp(1.15rem,1.72vw,1.52rem);letter-spacing:-.04em}.open small{font-size:.88rem;color:#ffffffcf}
  .quick{position:absolute;top:50%;right:1.15rem;translate:0 -50%;color:white;background:#0e1928a8;border:1px solid #fffa}
  .quick:hover{background:var(--key);color:#101f21}.special button:focus-visible{outline-offset:-3px!important}
  .specialPin{position:absolute;top:50%;right:4.8rem;translate:0 -50%;border-radius:50%;width:2.4rem;height:2.4rem;color:white;background:#101b22c9;box-shadow:inset 0 0 0 1px #fff4}
  .specialPin :global(svg){width:1.15rem}.specialPin[aria-pressed=true] :global(svg){fill:currentColor}.specialPin:hover{color:var(--key)}
  .specialPin:last-child{right:1.15rem}.listInfo{flex:1;min-width:0}.customCover{width:clamp(5rem,10vw,9rem);aspect-ratio:1;flex:none;border-radius:calc(var(--round) - 3px)}
  @media(max-width:1050px){.specialPin{right:3.7rem}.open i,.quick{width:2.55rem;height:2.55rem}.open small{font-size:.81rem}.quick{right:.72rem}}
  @media(hover:hover) and (pointer:fine){.special:not(:hover,:focus-within) :is(.quick,.specialPin[aria-pressed=false]){opacity:0;pointer-events:none}}
  .minor{color:var(--accent-ink);padding:.45rem 0}
  .actions,.listControls{display:flex;align-items:center;gap:1rem}
  .actions{background:var(--accent-faint);padding:1.12rem 1.25rem;margin-bottom:.8rem;border-radius:var(--round)}
  .actions h2{overflow-wrap:anywhere;min-width:0}.actions .count{display:inline-block;white-space:nowrap;vertical-align:middle}
  .back{background:var(--tint);box-shadow:inset 0 0 0 1px var(--rule);width:2.7rem;height:2.7rem}
  .back:hover{background:var(--accent-soft);color:var(--accent-ink)}
  .listControls{flex:none;gap:.65rem}.solid{height:2.8rem;padding-inline:1.3rem}
  .solid::after{content:'';position:absolute;right:-.8rem;width:1px;height:1.5rem;background:var(--rule)}
  .solid{position:relative;margin-right:.9rem}p{font-size:.9rem;color:var(--muted)}
  @media(max-width:850px){.actions{padding:.85rem;gap:.7rem;flex-wrap:wrap}.listInfo{flex-basis:11rem}.listControls{margin-left:auto}.solid{padding-inline:1rem;font-size:.9rem}}
  @media(max-width:960px){.duration{display:none}.open{padding-right:40%}.jackets{width:36%}.open i,.quick,.specialPin{width:2.2rem;height:2.2rem}.specialPin{right:3.1rem}.open :global(svg),.quick :global(svg){width:1.15rem}}
  @media(max-height:650px){.open{height:5.1rem}}
  @media(max-width:800px){.open{gap:.42rem;padding-left:.65rem}.open strong{font-size:1.04rem}.jackets img{width:71%}.jackets img:nth-child(2){right:18%;width:65%}.jackets img:nth-child(3){right:37%;width:59%}.specialPin{right:2.88rem}.quick{right:.45rem}}
  @media(forced-colors:active){.special{border:1px solid ButtonText}.open img{display:none}}
</style>
