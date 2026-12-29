<script lang="ts" module>
  const bleood = { name: 'bleood', handle: 'bleoodbath', id: '1744999836' };
  const yuke = { name: 'yuke', handle: 'yuke', id: '1578105206' };

  const lines = [
    { artist: bleood, song: 'i <3 seals', text: 'i love sealify bitch' },
    { artist: yuke, song: 'Ruthless Fun', text: 'Rock out too hard, my metal heavy' },
    { artist: bleood, song: 'cryn innis coupe', text: 'Need-need a thick ho, big titties like Rias' },
    { artist: yuke, song: 'malware exe', text: 'This bitch left me hurt, yeah, I need a hug' },
  ];
</script>

<script lang="ts">
  import AudioLines from '@lucide/svelte/icons/audio-lines';
  import FolderPlus from '@lucide/svelte/icons/folder-plus';
  import RefreshCw from '@lucide/svelte/icons/refresh-cw';
  import Search from '@lucide/svelte/icons/search';
  import { artistOf } from './Artists';
  import { artistLabel } from './UploadCredit';
  import type { HomeQuotes } from './HomeQuotes.svelte';
  import { lyricsQuery } from './Lyrics';
  import { art, type Session } from './Session.svelte';

  let { player, openSearch, quotes }: {
    player: Session; openSearch: () => void; quotes: HomeQuotes;
  } = $props();
  const line = $derived.by(()=>{
    const current=quotes.current;
    const song=current && player.liked.has(current.id) && player.songById(current.id);
    if(!song) return lines[quotes.fallback % lines.length];
    const query=lyricsQuery(song);
    const artist=song.cloud ? artistOf(song.cloud) : {name:song.artist};
    return {artist,song:query?.title || song.title,text:current.text};
  });
  let hidden = $state(document.hidden);
  let hovered = $state(false);
  let focused = $state(false);
  let labelWidth = $state(0);
  let lyricWidth = $state(0);
  let controlsWidth = $state(0);

  $effect(() => {
    if (hidden || hovered || focused) return;
    line;
    const timer = window.setTimeout(() => quotes.next(), 12_000);
    return () => clearTimeout(timer);
  });
</script>

<svelte:document onvisibilitychange={() => hidden = document.hidden} />

<section class="hero" aria-label="Строчки из треков"
  onpointerenter={() => hovered = true} onpointerleave={() => hovered = false}
  onfocusin={e => focused = e.target instanceof HTMLElement && e.target.matches(':focus-visible')}
  onfocusout={() => focused = false}>
  <img class={['heroBg', {moving: player.playing && !hidden}]} src={art('HomeBubbles')} alt=""
    style:--copy-width="{Math.max(labelWidth,lyricWidth,controlsWidth)}px" />
  <div class="eyebrow" bind:clientWidth={labelWidth}>
    <AudioLines />
    {#key line}<span class="appear" title="{line.artist.name} · {line.song}">{artistLabel(line.artist.name,line.artist.handle)} <span class="dot">·</span> {line.song}</span>{/key}
  </div>
  <h1>sealify</h1>
  <p class="lyric" bind:clientWidth={lyricWidth}>
    {#key line}<span class="appear" dir="auto" lang={quotes.current ? undefined : 'en'}>{line.text}</span>{/key}
  </p>
  <div class="heroButtons" bind:clientWidth={controlsWidth}>
    <button class="solid" title="Поиск · Ctrl+K" onclick={openSearch}><Search /> Найти треки</button>
    <button class="icon refresh" title="Следующая строчка" aria-label="Следующая строчка" onclick={() => quotes.next()}>{#key line}<RefreshCw />{/key}</button>
    <button class="icon" title="Добавить файлы · Ctrl+O" aria-label="Выбрать музыку с компьютера" onclick={() => player.addFiles()}><FolderPlus /></button>
  </div>
</section>

<style>
  .dot{color:var(--accent);margin-inline:.18em}
  .eyebrow{max-width:53%}
  .eyebrow>span{overflow:hidden;white-space:nowrap;text-overflow:ellipsis}
  .lyric{max-width:min(49%,32em);text-wrap:balance;font-weight:600}
  .lyric span{display:-webkit-box;-webkit-box-orient:vertical;-webkit-line-clamp:2;line-clamp:2;overflow:hidden;overflow-wrap:anywhere}
  .heroButtons .icon :global(svg){width:1.2rem}
  .refresh :global(svg){animation:turn var(--reveal) var(--ease)}
  @keyframes turn{from{rotate:-135deg}}
  @media(max-width:900px){
    .lyric{max-width:53%;height:3em;display:flex;align-items:center}
  }
</style>
