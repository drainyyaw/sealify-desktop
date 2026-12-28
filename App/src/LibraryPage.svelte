<script lang="ts" module>
  export const libraryTabs=['queue','playlists'] as const;
  export type LibraryTab=typeof libraryTabs[number]|'tracks'|'favorites'|'import'|'create';
</script>

<script lang="ts">
  import {tick,type Snippet} from 'svelte';
  import FilteredTracks from './FilteredTracks.svelte';
  import AudioLines from '@lucide/svelte/icons/audio-lines';
  import ArrowLeft from '@lucide/svelte/icons/arrow-left';
  import Download from '@lucide/svelte/icons/arrow-down-to-line';
  import FolderPlus from '@lucide/svelte/icons/folder-plus';
  import Heart from '@lucide/svelte/icons/heart';
  import ListMusic from '@lucide/svelte/icons/list-music';
  import ListPlus from '@lucide/svelte/icons/list-plus';
  import LoaderCircle from '@lucide/svelte/icons/loader-circle';
  import Play from '@lucide/svelte/icons/play';
  import Plus from '@lucide/svelte/icons/plus';
  import Search from '@lucide/svelte/icons/search';
  import Shuffle from '@lucide/svelte/icons/shuffle';
  import Grid from '@lucide/svelte/icons/layout-grid';
  import List from '@lucide/svelte/icons/list';
  import PinOff from '@lucide/svelte/icons/pin-off';
  import Pin from '@lucide/svelte/icons/pin';
  import Pencil from '@lucide/svelte/icons/pencil';
  import PlaylistDetails from './PlaylistDetails.svelte';
  import PlaylistEditor from './PlaylistEditor.svelte';
  import favoriteCover from './Assets/Seals/Seal02.webp';
  import offlineCover from './Assets/Offline.webp';
  import SortIcon from '@lucide/svelte/icons/arrow-down-up';
  import Check from '@lucide/svelte/icons/check';
  import ChevronDown from '@lucide/svelte/icons/chevron-down';
  import type { Session, Song } from './Session.svelte';
  import {playlistCards,type PlaylistTab} from './PlaylistCards';
  import LibraryTabs from './LibraryTabs.svelte';
  import MixPage from './MixPage.svelte';
  import type { CloudTrack } from './SoundCloud';
  import type { Mix } from './Mixes';
  import type { MixFeed } from './MixFeed.svelte';
  import { trackCount } from './Artists';
  import { trackImage } from './Artwork';
  import { downloadsTitle, formatTime } from './Player';
  import ImportPanel from './ImportPanel.svelte';
  import PlaylistImport from './PlaylistImport.svelte';
  import PlaylistShelf from './PlaylistShelf.svelte';
  import DiscoveryPanel from './DiscoveryPanel.svelte';
  import DiscoveryPlay from './DiscoveryPlay.svelte';
  import FileCatalog from './FileCatalog.svelte';
  import Refresh from '@lucide/svelte/icons/refresh-cw';
  import QueueBanner from './QueueBanner.svelte';

  let {player,tab,select,search,offlineOnly=$bindable(true),rows,musicRow,feeds,openPlaylists,createPlaylist,revealCurrent,main}:{
    player:Session;tab:LibraryTab;select:(tab:LibraryTab)=>void;search:()=>void;offlineOnly:boolean;
    rows:Snippet<[(Song|string)[]]>;musicRow:Snippet<[CloudTrack,number]>;
    feeds:Map<Mix,MixFeed>;openPlaylists:(key?:string)=>void;revealCurrent:()=>void;main:HTMLElement;
    createPlaylist:(songs?:Song[],title?:string)=>void;
  }=$props();
  const store=$derived(player.playlists);
  const shelves=$derived(store.shelves);
  const cards=$derived(playlistCards(player,feeds,openPlaylists));
  function systemCover(favorite:boolean){
    const song=(favorite?player.favoriteCovers:player.offlineCovers)[0];
    return song?trackImage(song.id,song.artwork,'thumb').src:favorite?favoriteCover:offlineCover;
  }
  const pins=$derived.by(()=>{
    if(!shelves.data.pins.length)return [];
    const byKey=new Map<string,PlaylistTab>([...cards.mine,...cards.builtin].map(c=>[c.key,c]));
    for(const key of ['system:favorites','system:tracks']){
      if(!shelves.pins.has(key))continue;
      const favorite=key==='system:favorites';
      byKey.set(key,{key,title:favorite?'Любимые':downloadsTitle,cover:shelves.data.details[key]?.cover??systemCover(favorite)});
    }
    return shelves.data.pins.flatMap(key=>byKey.get(key)??[]);
  });
  const systemKey=$derived(tab==='favorites'||(tab==='tracks'&&offlineOnly)?'system:'+tab:'');
  const pinned=$derived(pins.findIndex(c=>c.key===(tab==='playlists'?store.selected:systemKey)));
  const active=$derived(tab==='queue'||tab==='create'?tab:pinned<0?'playlists':`pin-${pinned}`);
  const queueInfo=$derived(shelves.data.details['system:queue']);
  const queueArt=$derived(player.queueCovers[0]);
  const queueCover=$derived(queueInfo?.cover??(queueArt?trackImage(queueArt.id,queueArt.artwork,'thumb').src:undefined));
  const feed=$derived(store.builtin&&feeds.get(store.builtin));
  const index=$derived(tab==='playlists'&&!store.current&&!store.personal&&!feed);
  const songs=$derived(tab==='favorites'?player.favorites:tab==='tracks'?(offlineOnly?player.downloads:player.songs):[]);
  const localSeed=$derived(player.current?.local!==undefined && player.offline.has(player.current.id) ? player.current : songs[0]);
  let discovery=$state<ReturnType<typeof DiscoveryPanel>>();
  const views=[{id:'grid',name:'Сетка',icon:Grid},{id:'list',name:'Список',icon:List}] as const;
  const sortOptions=[['manual','Мой порядок'],['recent','Сначала новые'],['abc','По названию'],['count','По числу треков']] as const;
  const remaining=$derived.by(()=>{
    if(tab!=='queue'||player.shuffle||player.repeat)return '';
    let total=0;
    for(let i=player.currentIndex+1;i<player.queue.length;i++){
      const ms=player.songById(player.queue[i])?.durationMs;
      if(!ms)return '';
      total+=ms;
    }
    return total?formatTime(total):'';
  });
  function downloads(){offlineOnly=true;select('tracks');}
  function openTab(key?:string){
    if(key==='system:favorites')select('favorites');
    else if(key==='system:tracks'){
      if(tab==='tracks'&&!offlineOnly)main.scrollTop=0;
      downloads();
    }else openPlaylists(key);
  }
  function toggleOffline(){offlineOnly=!offlineOnly;main.scrollTop=0;}
  let queueFilters=$state<{include:(id:string)=>void}>();
  async function jump(){
    if(player.current)queueFilters?.include(player.current.id);
    await tick();
    revealCurrent();
  }
</script>

<section class={['library',{index,creating:tab==='create'}]} aria-labelledby="library-heading">
  <div class="libraryHead">
    <h1 id="library-heading">Медиатека</h1>
    <div class="headActions">
      {#if tab!=='create'}
        <button class="solid create" disabled={!shelves.ready||shelves.saving} onclick={()=>createPlaylist()}>
          {#if shelves.draft}<Pencil />Продолжить создание{:else}<Plus />Создать плейлист{/if}
        </button>
      {/if}
      <button class="addMusic" id="library-import" aria-label="Добавить музыку" title="Добавить музыку" onclick={()=>select('import')}>
        {#if player.importing}<LoaderCircle class="spin" />{:else}<FolderPlus />{/if}<span>Добавить музыку</span>
      </button>
    </div>
  </div>
  <div class={['libraryBar',{withPins:pins.length>0}]}>
    <LibraryTabs {pins} {active} {shelves} busy={store.busy} {queueCover} queue={()=>select('queue')} openPlaylists={openTab} />
    {#if tab==='queue'}
      <div class="queueTools">
        <small class="totals">{trackCount(player.queue.length)}{#if remaining}<span> · далее {remaining}</span>{/if}</small>
        {#if player.queueSource}
          <span class="queueOrigin" title={player.queueSource.title}><ListMusic /><strong dir="auto">{player.queueSource.title}</strong>
            {#if player.manual.length}<span>Вручную: {player.manual.length}</span>{/if}
          </span>
        {/if}
        <div class="queueActions">
          <button class="icon" title="Изменить оформление очереди" aria-label="Изменить оформление очереди" disabled={!shelves.ready||shelves.saving} onclick={()=>shelves.customize('system:queue','Очередь',queueArt?.artwork)}><Pencil /></button>
          {#if player.current}<button class="minor jump" aria-label="К текущему" title="К текущему" onclick={jump}><AudioLines /><span>К текущему</span></button>{/if}
          {#if player.queue.length}
            {#if !player.searchQueue}<button class="icon" aria-label="Перемешать очередь" title="Перемешать очередь" aria-pressed={player.shuffle} onclick={()=>player.shuffle=!player.shuffle}><Shuffle /></button>{/if}
            <button class="icon" aria-label={shelves.draft?'Добавить очередь в черновик':'Сохранить очередь в плейлист'} title={shelves.draft?'Добавить очередь в черновик':'Сохранить очередь в плейлист'} disabled={!shelves.ready||shelves.saving} onclick={()=>createPlaylist(player.ordered,'Из очереди')}><ListPlus /></button>
          {/if}
        </div>
      </div>
    {:else if index}
      <div class="catalogTools">
        <label class="sortField">
          <SortIcon />
          <select aria-label="Сортировка плейлистов" bind:value={shelves.sort} onchange={()=>shelves.scroll=0}>
            {#each sortOptions as [value,label]}
              <option {value}>{label}<Check class="selectionCheck" aria-hidden="true" /></option>
            {/each}
          </select>
          <ChevronDown />
        </label>
        <div class="modes" role="group" aria-label="Вид плейлистов">
          {#each views as view}
            <button title={view.name} aria-label={view.name} aria-pressed={shelves.view===view.id} onclick={()=>{shelves.view=view.id;shelves.scroll=0;}}>
              <view.icon />
            </button>
          {/each}
        </div>
      </div>
    {:else if tab==='tracks'}
      <button class="minor filter" aria-pressed={!offlineOnly} onclick={toggleOffline}>
        {#if offlineOnly}<ListMusic />Все треки · {player.songs.length}{:else}<Download />{downloadsTitle} · {player.offline.size}{/if}
      </button>
    {:else if tab==='favorites'}
      <button class="minor" onclick={()=>{player.playlistTransfer.prepare('');select('import');}}><Heart />Перенести лайки</button>
    {:else if tab==='import'}
      <button class="minor" onclick={downloads}><Download />{downloadsTitle}</button>
    {/if}
  </div>
  <div id="library-content" role="tabpanel" aria-labelledby="library-{active}" tabindex="0">
    {#key tab}
      <div class="panel">
        {#if tab==='queue'}
          <QueueBanner {player} showLists={()=>openPlaylists()} />
          {#if queueInfo}<PlaylistDetails info={queueInfo} />{/if}
          {#if shelves.error}<p role="alert">{shelves.error}</p>{/if}
          {#if player.queue.length}
            <FilteredTracks {player} items={player.ordered} bind:this={queueFilters}>
              {@render rows(player.queue)}
            </FilteredTracks>
          {:else}<div class="empty"><button class="minor" onclick={search}><Search />Найти музыку</button></div>{/if}
        {:else if tab==='create'}
          {#if shelves.draft}<PlaylistEditor {player} open={openPlaylists} {createPlaylist} inline={shelves.draft} />{/if}
        {:else if tab==='playlists'}
          {#key store.selected}
            {#if feed}
              <MixPage {feed} {main} {player} back={()=>openPlaylists()} {musicRow} from="Все плейлисты" />
            {:else}
              <PlaylistShelf {player} {cards} {openPlaylists} {rows} {musicRow} {select} />
            {/if}
          {/key}
        {:else if tab==='import'}
          <button class="minor return" onclick={()=>openPlaylists()}><ArrowLeft />Все плейлисты</button>
          <PlaylistImport {player} open={()=>openPlaylists(store.selected)} />
          <ImportPanel {player} {rows} {downloads} {openPlaylists} />
        {:else}
          {const title=$derived(tab==='favorites'?'Любимые':offlineOnly?downloadsTitle:'Все треки')}
          <div class="collectionHeading">
            <button class="icon" aria-label="Все плейлисты" title="Все плейлисты" onclick={()=>openPlaylists()}><ArrowLeft /></button>
            <h2>{title} <span class="count">{songs.length}</span></h2>
            {#if systemKey==='system:tracks' && songs.length}
              <button class="icon refreshFiles" title="Обновить теги файлов" aria-label="Обновить теги файлов" disabled={player.files.busy} onclick={()=>player.files.scan(player.offline,true)}><Refresh class={player.files.busy?'spin':''} /></button>
            {/if}
            {#if systemKey}
              <button class="icon" title={pinned>=0?'Открепить':'Закрепить'} aria-label={pinned>=0?'Открепить':'Закрепить'} aria-pressed={pinned>=0} disabled={!shelves.ready||shelves.saving} onclick={()=>shelves.pin(systemKey)}>
                {#if pinned>=0}<PinOff />{:else}<Pin />{/if}
              </button>
              <button class="icon" title="Изменить оформление" aria-label="Изменить оформление" disabled={!shelves.ready||shelves.saving} onclick={()=>shelves.customize(systemKey,title,systemCover(tab==='favorites'))}><Pencil /></button>
            {/if}
            {#if songs.length}
              <div class="listenActions">
                {#if discovery}<DiscoveryPlay {player} listKey={systemKey} {title} loading={discovery.loading()} prepare={discovery.prepare} cancel={discovery.cancel} />{/if}
                <button class="solid" onclick={()=>player.startSongs(songs,{kind:tab==='favorites'?'favorites':offlineOnly?'downloads':'library',title})}><Play />Слушать всё</button>
              </div>
            {/if}
          </div>
          {#if systemKey}
            {const info=$derived(shelves.data.details[systemKey])}
            {#if info}<div class="systemInfo">{#if info.cover}<img alt="" src={info.cover} />{/if}<div><PlaylistDetails {info} /></div></div>{/if}
            {#if shelves.error}<p role="alert">{shelves.error}</p>{/if}
            {#if systemKey==='system:tracks' && player.files.error}<p role="status">{player.files.error}</p>{/if}
            {#if systemKey==='system:tracks' && player.files.links.busy}<p class="matchingFiles" role="status"><LoaderCircle class="spin" />Ищем совпадения в каталогах…</p>{/if}
          {/if}
          {#if songs.length}
            {#key offlineOnly}
              <FilteredTracks {player} items={songs} source={{kind:'playlist',title}}>
                {#snippet children(filtered)}
                  {@render rows(songs)}
                  {#if systemKey && player.discoverySettings.enabled}
                    <div hidden={filtered}>
                      {#if systemKey==='system:tracks'}<FileCatalog {player} {songs} collection />{/if}
                      {#if tab==='favorites' || songs.some(song=>song.cloud)}
                        <DiscoveryPanel bind:this={discovery} {player} listKey={systemKey} {title} {songs} tags={shelves.data.details[systemKey]?.tags}/>
                      {:else if localSeed && songs.length>1}
                        {#key localSeed.id}
                          <DiscoveryPanel {player} listKey={systemKey} title={localSeed.title} songs={[localSeed]} single />
                        {/key}
                      {/if}
                    </div>
                  {/if}
                {/snippet}
              </FilteredTracks>
            {/key}
          {:else}
            <div class="empty">
              {#if tab==='favorites'}<Heart /><h2>Здесь будут любимые треки</h2><p>Нажмите на сердечко рядом с треком или в плеере.</p>
              {:else if offlineOnly}<Download /><h2>Здесь появятся загрузки</h2><p>Скачайте трек из поиска или импортируйте музыку с компьютера.</p>
              {:else}<ListMusic /><h2>Здесь появятся ваши треки</h2><p>Включите трек из подборки или добавьте свои файлы.</p>{/if}
              <button class="minor" onclick={search}><Search />Найти музыку</button>
            </div>
          {/if}
        {/if}
      </div>
    {/key}
  </div>
</section>

<style>
  .matchingFiles{display:flex;align-items:center;gap:.5rem;font-size:.88rem;color:var(--muted);margin:.3rem 0 .7rem}.matchingFiles :global(svg){width:1rem;height:1rem}
  .library{--library-gap:clamp(12px,min(1.7vw,2.5vh),30px);--library-ink:var(--accent-ink);--library-mark:var(--accent)}
  .library:is(.index,.creating){height:100%;display:flex;flex-direction:column}.library:is(.index,.creating) :is(#library-content,.panel){flex:1;min-height:0;display:flex;flex-direction:column}
  .libraryHead,.headActions,.libraryBar,.queueTools,.queueActions,.queueOrigin,.catalogTools,.modes,.collectionHeading{display:flex;align-items:center}
  .libraryHead{justify-content:space-between;min-height:4rem;gap:1rem;flex:none}
  h1{font-size:clamp(2.15rem,3.6vw,3.5rem);letter-spacing:-.065em;line-height:1.12;font-weight:800}
  .headActions,.catalogTools,.collectionHeading{gap:.7rem}.headActions button,.collectionHeading .solid{height:2.8rem;border-radius:4rem;padding-inline:1.2rem;font-size:.92rem;font-weight:720}
  .headActions :global(svg),.collectionHeading :global(svg){width:1.18rem}.addMusic,.queueActions .icon,.modes,.collectionHeading>.icon{background:var(--tint)}.addMusic:hover{background:var(--accent-soft)}
  .libraryBar{flex:none;position:sticky;top:0;z-index:2;container-type:scroll-state;gap:1.5rem;justify-content:space-between;height:3.7rem;margin:.5rem 0 var(--library-gap)}
  .libraryBar::before{content:'';position:absolute;inset:0;z-index:-1;pointer-events:none;border-radius:var(--panel-radius);background:var(--library-surface,var(--card));box-shadow:var(--panel-shadow);backdrop-filter:var(--library-filter,none)}
  @container scroll-state(stuck: top){.libraryBar :global(.libraryTabs){padding-left:1rem}.libraryBar> :last-child{margin-right:.65rem}}
  @container scroll-state(stuck: none){.libraryBar::before{content:none}.libraryBar::after{content:'';position:absolute;inset:100% 0 auto;height:1px;background:var(--rule);pointer-events:none}}
  .libraryBar>.minor,.catalogTools,.queueActions{flex:none}.withPins .queueTools{flex:0 1 auto;max-width:43%}.withPins .totals{display:none}
  .queueTools,.queueOrigin{min-width:0;gap:.7rem}.queueTools{flex:1}.totals,.queueOrigin{font-size:.88rem;color:var(--muted);white-space:nowrap}
  .queueOrigin{background:var(--tint);border-radius:4rem;padding:.45rem .8rem;gap:.45rem}.queueOrigin strong{overflow:hidden;text-overflow:ellipsis}.queueOrigin span{padding-left:.5rem;border-left:1px solid var(--rule)}
  .queueActions{margin-left:auto;gap:.54rem}.queueActions .icon{width:2.55rem;height:2.55rem}.queueActions .minor{padding-inline:.35rem}
  .queueActions .icon[aria-pressed=true]{color:var(--library-ink);background:var(--tint)}.queueActions :global(svg),.queueOrigin :global(svg),.catalogTools :global(svg:not(.selectionCheck)){width:1.16rem;height:1.16rem}
  .modes{border-radius:3rem;padding:.26rem;gap:.2rem}.modes button{font-size:.87rem;padding:.55rem .76rem;color:var(--muted);border-radius:3rem;font-weight:680}
  .modes button:hover{color:inherit}.modes [aria-pressed=true]{background:#292623;color:white}:global([data-tone=dark]) .modes [aria-pressed=true]{background:#fffafb;color:#1d1a20}
  .sortField{position:relative;display:flex;align-items:center}
  .sortField > :global(svg){position:absolute;left:.84rem;pointer-events:none;color:var(--muted)}.sortField > :global(svg:last-child){right:.78rem;left:auto;width:1rem;transition:rotate var(--quick)}
  .sortField:has(select:open) > :global(svg:last-child){rotate:180deg}
  select{appearance:none;cursor:pointer;height:2.7rem;padding:0 2.4rem;border:1px solid var(--rule);border-radius:1.4rem;font:680 .92rem Manrope,sans-serif;background:var(--tint);color:inherit;outline-offset:2px}
  select:is(:hover,:open){border-color:color-mix(in srgb,var(--accent) 60%,var(--rule))}select:focus-visible{outline:2px solid var(--accent-ink)}
  option{color:inherit;background:var(--card)}
  @supports (appearance:base-select){
    select,select::picker(select){appearance:base-select}
    select{align-items:center}select::picker-icon{display:none}
    select::picker(select){margin-block:.38rem;padding:.36rem;min-width:14rem;border:1px solid var(--rule);border-radius:1.1rem;background:var(--card);color:inherit;box-shadow:0 10px 32px #0003;overflow:auto}
    option{display:flex;align-items:center;justify-content:space-between;gap:.8rem;min-height:2.65rem;padding:.5rem .85rem;border-radius:.76rem;font-weight:630;cursor:pointer}
    option::checkmark{display:none}
    option:not(:checked) :global(.selectionCheck){display:none}
    option:checked{color:var(--accent-ink);background:var(--accent-soft)}option:is(:hover,:focus-visible){background:var(--tint);outline:none}
  }
  .return{margin-block:.3rem 1rem}.collectionHeading{margin-bottom:var(--library-gap)}.listenActions{display:flex;gap:.65rem;margin-left:auto}
  .systemInfo{display:flex;gap:1rem;align-items:center;margin-bottom:var(--library-gap)}.systemInfo img{width:6rem;aspect-ratio:1;border-radius:var(--round)}.systemInfo div{min-width:0}
  .library:not(.index,.creating) .panel :global(.track),.library:not(.index,.creating) .panel :global(button){scroll-margin-top:4.5rem}.panel :global(.track:first-child){border-top-color:transparent}
  .panel :global(.track.current){background:color-mix(in srgb,var(--library-mark) 13%,transparent);border-radius:var(--track-radius,12px);border-color:transparent;box-shadow:inset 3px 0 var(--library-mark)}
  .panel :global(.track.current + .track){border-top-color:transparent}.panel :global(.num){display:grid;place-items:center}
  .panel :global(.track.current :is(.trackName strong,.num,.queueState)){color:var(--library-ink)}
  .empty{margin:clamp(16px,5vh,60px) auto}.empty h2{font-size:1.45rem}.empty p{margin:6px auto 13px}
  [role=tabpanel]:focus-visible{outline:2px solid var(--library-ink);outline-offset:2px}
  @media(max-width:1100px){.totals:has(+.queueOrigin) span{display:none}.libraryBar{gap:1rem}}
  @media(max-width:940px){.totals:has(+.queueOrigin),.jump span{display:none}.queueActions .jump{width:2.1rem}.headActions button{padding-inline:1rem}.catalogTools{gap:.45rem}.modes button{padding-inline:.6rem}}
  @media(max-width:780px){.addMusic span{display:none}.headActions .addMusic{padding:0;width:2.8rem}.queueTools,.queueActions{gap:.35rem}.queueOrigin{font-size:.82rem}.totals span{display:none}}
  @media(max-width:790px){.withPins .queueOrigin span,.sortField > :global(svg:first-child){display:none}select{padding-left:.9rem}.libraryBar{gap:.7rem}}
  @media(max-height:650px){.libraryHead{min-height:3.1rem}.headActions button{height:2.55rem}.libraryBar{height:3.2rem;margin-top:.25rem}.library{--library-gap:10px}}
</style>
