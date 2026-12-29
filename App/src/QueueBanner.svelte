<script lang="ts">
  import AudioLines from '@lucide/svelte/icons/audio-lines';
  import Heart from '@lucide/svelte/icons/heart';
  import ListPlus from '@lucide/svelte/icons/list-plus';
  import Play from '@lucide/svelte/icons/play';
  import Pause from '@lucide/svelte/icons/pause';
  import X from '@lucide/svelte/icons/x';
  import { art, type Session } from './Session.svelte';
  import { trackImage } from './Artwork';
  import { artistLabel } from './UploadCredit';
  import seal from './Seal.svg';

  let {player,showLists}:{player:Session;showLists:()=>void}=$props();
  const song=$derived(player.current??player.upcoming[0]);
  const state=$derived(player.busy?'Загрузка…':player.playing?'Сейчас играет':player.paused?'На паузе':player.current?'Выбрано':'Следующий трек');
  const action=$derived(player.busy?'Отменить загрузку':player.playing?'Пауза':player.paused?'Продолжить':'Слушать');
</script>

<section class="playingCard" aria-label="Текущий трек">
  <div class="sleeve" aria-hidden="true">
    <div class="vinyl"><img alt="" src={seal} /></div>
    {#if song}
      {#key song.id}<img alt="" class="cover" referrerpolicy="no-referrer" decoding="async" {...trackImage(song.id,song.artwork,'card')} />{/key}
    {:else}<img alt="" class="cover" src={art('Fern')} />{/if}
  </div>
  <div class="info">
    <div class="status"><AudioLines />{song?state:'Очередь'}</div>
    <h2 dir="auto" title={song?.title}>{song?.title??'Очередь пуста'}</h2>
    <p dir="auto">{song ? artistLabel(song.artist,song.cloud) : 'Выберите плейлист или добавьте музыку'}</p>
  </div>
  {#if song}
    {const current=$derived(song)}
    <div class="buttons">
      <button class="listen" onclick={()=>player.toggle()} aria-label="{action}: {current.title}" title={action}>
        {#if player.busy}<X />{:else if player.playing}<Pause />{:else}<Play />{/if}<span>{action}</span>
      </button>
      <button class={['icon',{liked:player.liked.has(current.id)}]} aria-pressed={player.liked.has(current.id)} title="Любимые в Sealify" aria-label="Любимые в Sealify" onclick={()=>player.like(current.id)}><Heart /></button>
      {#if !current.cloud?.fromLikes}<button class="icon" title="Добавить в плейлист" aria-label="Добавить в плейлист" onclick={()=>player.playlists.shelves.editor={title:'',songs:[current],pick:true}}><ListPlus /></button>{/if}
    </div>
  {:else}
    <button class="listen" onclick={showLists}>Выбрать плейлист</button>
  {/if}
</section>

<style>
  .playingCard{display:flex;align-items:center;gap:clamp(1rem,3vw,4rem);position:relative;isolation:isolate;overflow:hidden;background:#0b2628 url('./Assets/Queue.webp') center/cover;color:white;border-radius:calc(var(--round) + 4px);height:clamp(116px,20vh,230px);padding:0 3.2%;margin-bottom:var(--library-gap);box-shadow:inset 0 0 0 1px #ffffff26}
  .playingCard::before{content:'';position:absolute;inset:0;z-index:-1;background:linear-gradient(108deg,#07171a18,#071a1c96 38%,#06141855)}
  :global(#app:has(> .coverBackground.active)) .playingCard::before{background:linear-gradient(105deg,#0b121832,#0b1218a6 30%,#0b12188f)}
  .info{flex:1;min-width:0}.status,.buttons{display:flex;align-items:center;gap:.7rem}.status{font-size:.89rem;font-weight:710}.status :global(svg){width:1.2rem}
  h2,p{white-space:nowrap;overflow:hidden;text-overflow:ellipsis}h2{font-size:clamp(1.55rem,2.75vw,3.1rem);letter-spacing:-.055em;margin:.25rem 0 .12rem}p{color:#ffffffdb;font-size:1.05rem}
  .sleeve{height:75%;aspect-ratio:1;position:relative;margin-right:min(4.2vw,5vh)}.cover,.vinyl{position:absolute;width:100%;aspect-ratio:1}
  .cover{border-radius:8%;rotate:-5deg;box-shadow:0 8px 17px #0005;outline:1px solid #fff5;outline-offset:-1px}
  .vinyl{right:-30%;border-radius:50%;display:grid;place-items:center;background:repeating-radial-gradient(circle,transparent 0 2px,#fff1 2.5px 3px),conic-gradient(from 36deg,#171413,#524943 10%,#1b1716 22%,#24201e 48%,#60554d 61%,#1c1816 73%,#171413);box-shadow:inset 0 0 0 3px #151312,0 7px 14px #0006}
  .vinyl img{width:34%;border-radius:50%;rotate:14deg}.buttons button,.listen{height:2.95rem;border-radius:100px;font-size:.94rem;font-weight:750}
  .buttons .icon{width:2.95rem;background:#ffffff24;box-shadow:inset 0 0 0 1px #fff4}.buttons .icon:hover{background:#ffffff42;color:white}.buttons .liked{color:#ffb0c9}
  .listen{background:var(--accent-light);color:#201b18;padding-inline:1.5rem}.listen:hover{background:white}.listen :global(svg){fill:currentColor;width:1.16rem}
  @media(max-height:650px){.playingCard{height:clamp(90px,18vh,117px)}}
  @media(max-width:810px){.playingCard{height:min(16vw,18vh);gap:1.2rem}.buttons{gap:.35rem}.buttons .icon{width:2.6rem;height:2.6rem}.listen{padding-inline:1rem}}
  @media(max-width:620px){.buttons .listen span{display:none}.buttons .listen{width:2.65rem;padding:0}.buttons .icon:last-child{display:none}.status{font-size:.79rem}.playingCard{min-height:6.3rem}.sleeve{height:auto;width:16%}}
</style>
