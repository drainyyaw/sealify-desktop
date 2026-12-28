<script lang="ts">
  import { onMount, tick, type Snippet } from 'svelte';
  import ArrowLeft from '@lucide/svelte/icons/arrow-left';
  import AudioLines from '@lucide/svelte/icons/audio-lines';
  import Play from '@lucide/svelte/icons/play';
  import LoaderCircle from '@lucide/svelte/icons/loader-circle';
  import Shuffle from '@lucide/svelte/icons/shuffle';
  import PlaylistActions from './PlaylistActions.svelte';
  import PlaylistDetails from './PlaylistDetails.svelte';
  import DiscoveryMode from './DiscoveryMode.svelte';
  import DiscoveryPlay from './DiscoveryPlay.svelte';
  import { trackInfo } from './TrackInfo';
  import { trackCount } from './Artists';
  import { artistLabel, uploadCredit } from './UploadCredit';
  import type { MixFeed } from './MixFeed.svelte';
  import { formatTime } from './Player';
  import { art, type Session } from './Session.svelte';
  import type { CloudTrack } from './SoundCloud';
  import TrackWindow from './TrackWindow.svelte';
  import PlaylistTracks from './PlaylistTracks.svelte';
  import FilteredTracks from './FilteredTracks.svelte';

  let { feed, main, player, from, back, musicRow }: {
    feed: MixFeed; main: HTMLElement; player: Session; from: string; back: () => void;
    musicRow: Snippet<[CloudTrack, number]>;
  } = $props();
  const mix = $derived(feed.mix);
  const shelves=$derived(player.playlists.shelves);
  const key=$derived('mix:'+mix.cover);
  const info=$derived(shelves.data.details[key]);
  const cover=$derived(info?.cover??art(mix.cover));
  async function remove(){
    if(await shelves.removeMix(key)&&mounted)back();
  }
  const recommendations=$derived(feed.tracks.slice(mix.tracks.length).filter(t=>!player.discoverySettings.hidden(key,t.url)));
  const lineup=$derived(feed.tracks.slice(0,mix.tracks.length));
  const displayed=$derived(player.discoverySettings.enabled ? [...lineup,...recommendations] : lineup);
  let list=$state<{active:()=>boolean}>();
  const artists = $derived((mix.lineup ?? [...new Set(mix.tracks.map(track => uploadCredit(track)?.artist ?? track.artist))]).map(name=>artistLabel(name)).join(', '));
  const duration = $derived(feed.tracks.reduce((sum, track) => sum + (track.durationMs ?? 0), 0));
  let mounted = false;

  async function prepare(){
    const playable=()=>recommendations.filter(t=>player.canPlay(t)).map(t=>trackInfo(t));
    const songs=playable();
    if(songs.length || feed.done)return songs;
    const rows=await feed.more(player,info?.tags??[]);
    if(feed.error)throw new Error('Не удалось загрузить треки.');
    if(rows)return playable();
  }

  async function load() {
    if(list?.active())return;
    const rows = await feed.more(player,info?.tags??[]);
    if (!mounted || !rows?.length) return;
    player.extendCollection(feed.tracks, rows);
    await tick();
    if (mounted && main.scrollHeight <= main.clientHeight) void load();
  }

  onMount(() => {
    mounted = true;
    let previous = main.scrollTop;
    function scroll() {
      const down = main.scrollTop > previous;
      previous = main.scrollTop;
      if (down && main.scrollHeight - main.clientHeight - previous < 180 && !feed.error) void load();
    }
    const observer = new ResizeObserver(() => {
      if (main.scrollHeight <= main.clientHeight && !feed.error) void load();
    });
    observer.observe(main);
    main.addEventListener('scroll', scroll, {passive:true});
    return () => {
      mounted = false;
      observer.disconnect();
      main.removeEventListener('scroll', scroll);
      feed.cancel();
    };
  });
</script>

<section aria-label="Подборка">
  <div class="mixTools">
    <button class="minor back" onclick={back} aria-label="Назад" title="Назад · Esc"><ArrowLeft /> {from}</button>
    <PlaylistActions {shelves} listKey={key} title={mix.title} {remove} edit={()=>shelves.customize(key,mix.title,art(mix.cover))} />
  </div>
  {#if shelves.error}<p role="alert">{shelves.error}</p>{/if}
  <div class="mixHero">
    <img class="wash" src={cover} alt="" />
    <img class="cover" src={cover} alt="" />
    <div>
      <div class={['eyebrow', {longGenre: mix.genre.length > 24}]}><AudioLines /> {mix.genre}</div>
      <h1>{mix.title}</h1>
      <p>{artists}</p>
      <PlaylistDetails {info} />
      <div class="heroButtons">
        <button class="solid" onclick={() => player.startCollection(feed.tracks,feed.source)}><Play /> Слушать всё</button>
        {#if player.discoverySettings.enabled}
          <DiscoveryPlay {player} listKey={key} title={mix.title} loading={feed.loading} {prepare} cancel={()=>feed.cancel()} />
        {/if}
        <button class="icon" aria-label="Включить вперемешку" title="Включить вперемешку" onclick={() => player.startCollection(feed.tracks,feed.source,true)}><Shuffle /></button>
      </div>
    </div>
  </div>
  <div class="sectionHead">
    <h2>Треклист</h2>
    <span>{trackCount(feed.tracks.length)} · {formatTime(duration)}</span>
  </div>
  <FilteredTracks {player} items={displayed} scope={feed} bind:this={list} source={feed.source}>
  {#snippet children(filtered)}
  <PlaylistTracks {player} tracks={lineup} {musicRow} />
  {#if player.discoverySettings.enabled}
  {#if !filtered}
  <div class="discoveryHead">
    <h2>Похожие треки</h2>
    <DiscoveryMode {player} disabled={feed.loading}/>
  </div>
  <p class="discoveryHint">Режим применяется к следующей порции. Нажми на значок у трека, чтобы узнать причину подбора.</p>
  {/if}
  {#if recommendations.length}
    <TrackWindow items={recommendations} keyOf={track=>track.url}>
      {#snippet children(track,i)}{@render musicRow(track,mix.tracks.length+i)}{/snippet}
    </TrackWindow>
  {/if}
  {#if !filtered}<div class="mixMore" aria-live="polite">
    {#if feed.loading}<LoaderCircle class="spin" /> Ищем похожие треки…
    {:else if feed.error}Не удалось загрузить треки. <button class="minor" onclick={load}>Повторить</button>
    {:else if feed.done}Пока больше нет похожих треков.
    {:else}<button class="minor" onclick={load}>Загрузить ещё похожие треки</button>{/if}
  </div>{/if}
  {/if}
  {/snippet}
  </FilteredTracks>
</section>

<style>
  .discoveryHead{display:flex;gap:1rem;align-items:center;justify-content:space-between;margin-top:1.8rem;flex-wrap:wrap}
  .discoveryHint{font-size:.86rem;margin:.45rem 0 1rem}
  .mixTools{display:flex;align-items:center;justify-content:space-between;gap:1rem;margin-bottom:.75rem}.back{height:2.7rem}
  .mixHero>div{min-width:0}.mixHero h1{overflow-wrap:anywhere}
  .back:hover :global(svg){transform:translateX(-3px)}
  .mixHero{display:flex;align-items:center;gap:clamp(22px,3vw,55px);padding:clamp(18px,2vw,36px);isolation:isolate;overflow:hidden;position:relative;background:#fff8f1;border-radius:calc(var(--round) + 5px)}
  .wash{position:absolute;inset:0;z-index:-1;width:100%;height:100%;opacity:.34;filter:blur(32px);transform:scale(1.15)}
  .cover{width:clamp(150px,min(20vw,24vh),265px);aspect-ratio:1;border-radius:var(--round);box-shadow:0 6px 20px #39230e24}
  .cover{transition:transform var(--reveal) var(--ease)}
  .mixHero:hover .cover{transform:rotate(-2deg) scale(1.025)}
  @starting-style{.cover{transform:rotate(-5deg) scale(.94)}}
  .longGenre{text-transform:none;letter-spacing:normal;font-size:.94rem;font-weight:650;text-wrap:balance}
  h1{font-weight:800;font-size:clamp(2.4rem,min(4.7vw,7vh),5rem);letter-spacing:-.055em;line-height:1.15;margin:.36rem 0 .42rem -.05em}
  p{color:#4a3d37;line-height:1.5}
  .heroButtons{margin-top:clamp(12px,2vh,24px)}
  .solid :global(svg){fill:currentColor}
  .sectionHead span{font-size:.94rem;color:var(--muted);font-variant-numeric:tabular-nums}
  .mixMore{display:flex;align-items:center;justify-content:center;gap:.6rem;min-height:4.5rem;border-top:1px solid var(--rule);color:var(--muted);font-size:.92rem}
  .mixMore button{padding:.9rem;color:var(--accent-ink)}
  @media(max-height:650px){.mixHero{padding:14px}.cover{width:135px}.heroButtons{margin-top:9px}}
</style>
