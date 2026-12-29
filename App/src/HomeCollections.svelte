<script lang="ts">
  import type { Snippet } from 'svelte';
  import Play from '@lucide/svelte/icons/play';
  import ChevronRight from '@lucide/svelte/icons/chevron-right';
  import Plus from '@lucide/svelte/icons/plus';
  import { trackImage } from './Artwork';
  import { trackCount } from './Artists';
  import type { QueueSource } from './IntelligentQueue';
  import { recentAlbums, type RecentAlbum } from './RecentAlbums';
  import type { Session, Song, PlaybackList } from './Session.svelte';
  import { entryId } from './Shelves.svelte';
  import { playPlaylist } from './PlaylistCards';

  let {player,openPlaylists,createPlaylist,homeRow,recentSource,openLikes,openRecent}:{
    player:Session;openPlaylists:(key?:string)=>void;
    createPlaylist:()=>void;homeRow:Snippet<[Song,number,PlaybackList]>;recentSource:QueueSource;
    openLikes:()=>void;openRecent:(album?:RecentAlbum)=>void;
  }=$props();

  const store=$derived(player.playlists);
  const shelves=$derived(store.shelves);
  const limit=6;
  const lists=$derived(shelves.ordered([
    ...shelves.data.personal.filter(list=>list.tracks.length).map(list=>({list,key:list.key,title:list.title,count:list.tracks.length,first:entryId(list.tracks[0]),cover:list.albumCover})),
    ...store.lists.filter(list=>list.tracks.length).map(list=>({list,key:list.url,title:list.title,count:list.tracks.length,first:'',cover:list.tracks[0].artwork})),
  ]).slice(0,limit));
  const createLabel=$derived(shelves.draft?'Продолжить создание':'Создать плейлист');
  const history=$derived(player.recentSongs);
  const albums=$derived(lists.length ? [] : recentAlbums(history).slice(0,limit));
  const count=$derived(lists.length || albums.length);
  const likes=$derived(player.favorites);
  const canCreateHere=$derived(likes.length>0 && lists.length>0 && lists.length<limit);
  let shortage=$state<DOMRectReadOnly>();
  const showCreate=$derived(canCreateHere && shortage?.width===0);
  const likesList=$derived({songs:likes,source:{kind:'favorites',title:'Любимые'}} as const);
  const recentList=$derived({songs:history,source:recentSource});
</script>

{#snippet cover(key:string,src:string|undefined,title:string,subtitle:string,action:string,open:()=>void,listen:()=>void)}
  <article class="album">
    <button class="artBox playNow" aria-label="Слушать: {title}" title="Слушать: {title}" onclick={listen}>
      <img alt="" decoding="async" referrerpolicy="no-referrer" {...trackImage(key,src,'player')} />
      <i class="playIcon" aria-hidden="true"><Play fill="currentColor" /></i>
    </button>
    <button class="open" aria-label="{action}: {title}" title="{action}: {title}" onclick={open}>
      <strong dir="auto">{title}</strong>
      <small dir="auto">{subtitle}</small>
    </button>
  </article>
{/snippet}

{#if count || likes.length}
  <div class={['homeCollections',{split:count && likes.length,few:count<4,playlists:lists.length>0}]}
    style:--count={count} style:--columns={count+Number(showCreate)}>
    {#if canCreateHere}
      <!-- Measure against the column budget, independent of the rendered row and the plus tile. -->
      <span class="measure" aria-hidden="true" bind:contentRect={shortage}></span>
    {/if}
    {#if count}
      <section class="homeLists" aria-labelledby="home-shelf-title">
        <div class="sectionHead">
          {#if lists.length}
            <h2 id="home-shelf-title">Плейлисты</h2>
            <button class="minor" aria-label="Все плейлисты" onclick={()=>openPlaylists()}>Все <ChevronRight /></button>
          {:else}
            <h2 id="home-shelf-title">Недавние альбомы</h2>
          {/if}
        </div>
        <div class="shelf">
          {#each lists as item (item.key)}
            {const info=$derived(shelves.data.details[item.key])}
            {const image=$derived(info?.cover ?? item.cover ?? player.songById(item.first)?.artwork)}
            {@render cover(item.key,image,item.title,info?.tags.join(' · ') || trackCount(item.count),'Открыть плейлист',()=>openPlaylists(item.key),()=>playPlaylist(player,item.list,openPlaylists))}
          {/each}
          {#if showCreate}
            <button class="create" type="button" aria-label={createLabel} title={createLabel}
              disabled={!shelves.ready||shelves.saving} onclick={()=>createPlaylist()}>
              <span class="artBox" aria-hidden="true"><Plus /></span>
              <strong>{shelves.draft?'Черновик':'Создать'}</strong>
            </button>
          {/if}
          {#each albums as album (album.key)}
            {@render cover(album.key,album.artwork,album.title,album.artist || trackCount(album.songs.length),'Открыть альбом',()=>openRecent(album),
              ()=>player.startSongs(album.songs,{kind:'recent',key:album.key,title:album.title}))}
          {/each}
        </div>
      </section>
    {/if}
    {#if likes.length}
      <section class="homeLikes" aria-labelledby="home-likes-title">
        <div class="sectionHead">
          <h2 id="home-likes-title">Лайки</h2>
          <button class="minor" aria-label="Все лайки" onclick={openLikes}>Все <ChevronRight /></button>
        </div>
        <div class="likeRows">
          {#each likes.slice(0,3) as song,i (song.id)}
            {@render homeRow(song,i,likesList)}
          {/each}
        </div>
      </section>
    {/if}
  </div>
{/if}
{#if history.length}
  <section class="homeRecent" aria-labelledby="home-recent-title">
    <div class="sectionHead">
      <h2 id="home-recent-title">{recentSource.title}</h2>
      <button class="minor" aria-label="Все треки" onclick={()=>openRecent()}>Все <ChevronRight /></button>
    </div>
    {#each history.slice(0,count || likes.length ? 4 : 7) as song,i (song.id)}
      {@render homeRow(song,i,recentList)}
    {/each}
  </section>
{/if}

<style>
  .homeCollections{
    --gap:clamp(8px,1.05vw,18px);--square:clamp(49px,calc(20.5cqh - 29px),198px);
    --six:calc(6 * var(--square) + 5 * var(--gap));--divider:clamp(12px,1.55vw,30px);
  }
  .split{--budget:68%;position:relative;display:grid;grid-template-columns:min(var(--budget),var(--six)) minmax(0,1fr);column-gap:var(--divider)}
  .split.few{--budget:calc((100% - var(--divider)) / 2.12);grid-template-columns:var(--budget) minmax(0,1fr)}
  .playlists{--square:clamp(60px,calc(21cqh - 16px),198px);--step:calc(var(--square) + var(--gap))}
  .playlists.few{--square:clamp(60px,calc(23cqh - 20px),198px)}
  .split.playlists{
    --row:calc(var(--columns) * var(--step) - var(--gap));
    grid-template-columns:min(var(--budget),max(12rem,var(--row))) minmax(0,1fr);
  }
  .measure{position:absolute;right:0;height:1px;visibility:hidden;width:max(0px,calc(var(--count) * var(--step) + var(--square) - var(--budget)))}
  section{min-width:0}
  .sectionHead{gap:.65rem;justify-content:start;margin-block:clamp(12px,2.8cqh,32px) clamp(6px,1.2cqh,16px)}
  .sectionHead h2{font-size:clamp(16px,min(1.8vw,3.25cqh),1.7rem);white-space:nowrap;line-height:1.4}
  .minor{margin-left:auto;gap:.22em}
  .minor :global(svg){width:1em;height:1em}
  .shelf{display:grid;grid-auto-flow:column;grid-auto-columns:minmax(0,var(--square));gap:var(--gap);justify-content:start;align-items:start}
  .artBox{width:100%;aspect-ratio:1;border-radius:clamp(8px,1vw,16px);margin-bottom:0}
  .create{display:block;text-align:left;color:var(--muted);border-radius:clamp(8px,1vw,16px)}
  .create .artBox{display:grid;place-items:center;background:var(--tint);border:1px solid var(--rule);transition:background-color var(--quick),border-color var(--quick)}
  .create :global(svg){width:40%;height:auto}
  .create strong{display:block;margin-top:1cqh;font-weight:720;letter-spacing:-.018em;overflow:hidden;text-overflow:ellipsis}
  .create:enabled:is(:hover,:focus-visible){color:var(--accent-ink)}
  .create:enabled:is(:hover,:focus-visible) .artBox{background:var(--accent-soft);border-color:var(--accent)}
  .playNow:enabled:active{transform:none}
  .album .artBox:not(:hover,:focus-visible) img{transform:none}
  .playIcon{position:absolute;inset:0;display:grid;place-items:center;pointer-events:none;background:#0004;color:white;transition:opacity var(--quick)}
  .playIcon :global(svg){width:38%;height:auto;filter:drop-shadow(0 2px 5px #0007);transition:scale var(--quick) var(--ease)}
  .playNow:active .playIcon :global(svg){scale:.9}
  @media(hover:hover) and (pointer:fine){.playNow:not(:hover,:focus-visible) .playIcon{opacity:0}}
  .open{display:block;width:100%;text-align:left;padding-top:1cqh;border-radius:.4rem}
  .open:is(:focus-visible,:hover) strong{color:var(--accent-ink);text-decoration:underline;text-underline-offset:2px}
  .album strong,.create strong{font-size:clamp(12px,2.25cqh,1.07rem);line-height:1.33}
  .album small{font-size:.86rem;line-height:1.28;margin-top:.15rem}
  .homeLikes,.homeRecent{container-type:inline-size}
  .split .homeLikes{display:flex;flex-direction:column;position:relative;padding-left:var(--divider)}
  .split .homeLikes::before{content:'';position:absolute;left:0;top:2.8cqh;bottom:0;width:1px;background:var(--rule)}
  .split .likeRows{flex:1;display:grid;grid-template-rows:repeat(3,minmax(0,1fr));min-height:0;contain:size}
  .split .likeRows :global(.homeRow){min-height:0;--thumb-size:clamp(24px,min(5.8cqh,4.4vw),62px)}
  @container home (height>660px){
    .playlists .sectionHead,.playlists+.homeRecent .sectionHead{margin-block:1.8cqh 1cqh}
    .playlists .homeLikes::before{top:1.8cqh}
    .playlists+.homeRecent{--track-height:min(6.9cqh,82px)}
  }
  @container home (max-width:1100px){
    .split{--budget:59%}
    .sectionHead{gap:.4rem}
  }
  @container home (max-height:660px){
    .sectionHead{margin-block:1.8cqh 1cqh}
    .split .homeLikes::before{top:1.8cqh}
    .album small{font-size:.8rem}
  }
  @container home (max-height:510px){
    .sectionHead{margin-block:1.35cqh .85cqh}
    .album small{display:none}
    .split .likeRows :global(.homeRow){--thumb-size:clamp(20px,4.95cqh,25px)}
  }
</style>
