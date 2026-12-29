<script lang="ts">
  import { untrack } from 'svelte';
  import Heart from '@lucide/svelte/icons/heart';
  import ListMusic from '@lucide/svelte/icons/list-music';
  import ListPlus from '@lucide/svelte/icons/list-plus';
  import Check from '@lucide/svelte/icons/check';
  import { entryId } from './Shelves.svelte';
  import { trackImage } from './Artwork';
  import { formatTime } from './Player';
  import LoaderCircle from '@lucide/svelte/icons/loader-circle';
  import Pause from '@lucide/svelte/icons/pause';
  import Play from '@lucide/svelte/icons/play';
  import Repeat1 from '@lucide/svelte/icons/repeat-1';
  import Shuffle from '@lucide/svelte/icons/shuffle';
  import SkipBack from '@lucide/svelte/icons/skip-back';
  import SkipForward from '@lucide/svelte/icons/skip-forward';
  import Volume1 from '@lucide/svelte/icons/volume-1';
  import Volume2 from '@lucide/svelte/icons/volume-2';
  import VolumeX from '@lucide/svelte/icons/volume-x';
  import { headTargets, onlineTargets } from './IntelligentQueue';
  import { services, sourceName, sourceOf, viewPage } from './Catalog';
  import PlatformLogo from './PlatformLogo.svelte';
  import Timeline from './Timeline.svelte';
  import TrackTitle from './TrackTitle.svelte';
  import { artistLabel } from './UploadCredit';
  import { modification } from './SearchText';
  import YandexSave from './YandexSave.svelte';
  import CloudPlayer from './CloudPlayer.svelte';
  import ServiceFrame from './ServiceFrame.svelte';
  import FlowSettings from './FlowSettings.svelte';
  import { glassLens } from './Glass';
  import Waves from '@lucide/svelte/icons/waves';
  import { effects } from './Flow';
  import type { Prediction, Session } from './Session.svelte';
  import type { CloudTrack } from './SoundCloud';

  let { player, searching, cover=$bindable(), showQueue, showArtist, showTrack, showLyrics, lyricsOpen, results, intent, queueOpen }: {
    searching:boolean;
    player: Session; showQueue: () => void; showArtist: (track:CloudTrack) => void;
    showTrack: () => void; showLyrics:()=>void; lyricsOpen:boolean; cover?:HTMLImageElement;
    results: CloudTrack[]; intent?: CloudTrack; queueOpen:boolean;
  } = $props();
  let current = $derived(player.current);
  const performer=$derived(current?.cloud ?? current?.fileMatch?.profile);
  const recording=$derived(player.playingSource ?? current?.cloud);
  const shelves=$derived(player.playlists.shelves);
  const target=$derived(player.recommendationKey && shelves.data.personal.find(list=>list.key===player.recommendationKey));
  const added=$derived(target && target.tracks.some(entry=>entryId(entry)===current?.id));
  let popup=$state<HTMLDivElement>();
  const overlap=$derived(player.overlap);
  let disabled = $derived(!player.queue.length);
  let liked = $derived(!!current && player.liked.has(current.id));
  let label = $derived(player.busy ? 'Отменить загрузку' : player.playing ? 'Пауза' : 'Воспроизвести');
  let previewDirection=$state<-1 | 1>();
  const preview=$derived(current && previewDirection ? player.skipTarget(previewDirection) : undefined);

  function hidePreview() { previewDirection=undefined; }

  async function addRecommendation(){
    const song=current,list=target;
    if(!song || added || shelves.saving || !shelves.ready)return;
    if(!list){shelves.editor={title:'',songs:[song],pick:true};return;}
    const {learning,epoch}=player.discoverySettings;
    if(await shelves.append(list.key,song)){
      if(learning && epoch===player.discoverySettings.epoch)player.discoverySettings.react(song,list.key,'add');
    }else if(shelves.error){
      player.failedPage='';
      player.error=shelves.error;
    }
  }

  $effect(() => {
    if (player.busy) return;
    const upcoming = player.repeat ? [] : player.upcoming;
    const recent = player.recentSongs.filter(song => song.local !== undefined).slice(0, 2);
    untrack(() => player.prepare(upcoming, recent));
  });

  $effect(() => {
    if (player.busy) return;
    const choices=new Map<string,Prediction>();
    function add(track?:CloudTrack,discover=false) {
      const candidate=player.prediction(track,discover);
      if (!candidate) return;
      const url=candidate.track.url;
      if (!choices.has(url) || candidate.copy) choices.set(url,candidate);
      return url;
    }
    const queue=player.repeat ? [] : player.upcoming.flatMap(song=>add(song.cloud,true) ?? []);
    const hovered=add(intent,true);
    const rows=results.slice(0,20).flatMap((t,i)=>add(t,i<3) ?? []);
    const targets=headTargets(current?.id,player.recent.slice(0,3),hovered,queue,rows,6);
    const plan=new Map([...targets].map(url=>[url,choices.get(url)!]));
    untrack(()=>player.prefetch(plan));
  });

  function online(track?: CloudTrack):track is CloudTrack & {widgetId:string} {
    return !!track && track.url!==current?.id && !player.audioOverride(track.url) && player.usesWidget(track);
  }

  $effect(() => {
    const queue=player.repeat ? [] : player.upcoming.map(song=>song.cloud).filter(online);
    const hovered=online(intent) ? intent : undefined;
    const targets=onlineTargets(player.widgetId,queue,hovered,player.repeat ? [] : results.slice(0,20).filter(online));
    const selected=player.busy && !player.recovering && current?.cloud && player.usesWidget(current.cloud) && !player.playingSource ? current.cloud.widgetId : undefined;
    const frames=window.setTimeout(()=>player.online.prepare(targets.map(track=>track.widgetId),selected),
      queue.length ? 30 : hovered ? 90 : targets.length ? 65 : 300);
    return ()=>clearTimeout(frames);
  });
</script>

<svelte:window onblur={hidePreview} onkeydown={e=>{if (e.key==='Escape') hidePreview();}} />

{#snippet skipButton(direction:-1 | 1)}
  {const name=$derived(direction===1 ? 'Следующий трек' : 'Предыдущий трек')}
  <div class="skipControl">
    <button class="icon skip" aria-label={name} {disabled} onclick={()=>player.skip(direction)}
      aria-describedby={previewDirection===direction && preview ? 'skip-preview' : undefined}
      onpointerenter={e=>{if(e.pointerType!=='touch') previewDirection=direction;}}
      onpointerleave={hidePreview} onpointercancel={hidePreview}
      onfocus={e=>{if(e.currentTarget.matches(':focus-visible')) previewDirection=direction;}}
      onblur={e=>{if(previewDirection===direction && !e.currentTarget.matches(':hover')) hidePreview();}}>
      {#if direction===1}<SkipForward />{:else}<SkipBack />{/if}
    </button>
    {#if previewDirection===direction && preview}
      <div id="skip-preview" class="skipPreview" role="tooltip">
        {#key preview.id}<img alt="" referrerpolicy="no-referrer" {...trackImage(preview.id,preview.artwork,'thumb')} />{/key}
        <div class="previewInfo">
          <div class="previewLabel" aria-hidden="true">{name}{#if preview.durationMs}<time>{formatTime(preview.durationMs)}</time>{/if}</div>
          <strong dir="auto">{preview.title}</strong>
          {#if preview.artist}<span dir="auto">{artistLabel(preview.artist,preview.cloud)}</span>{/if}
        </div>
      </div>
    {/if}
  </div>
{/snippet}

{#each player.online.frames.values() as slot (slot)}
  <CloudPlayer {slot} active={player.online.active === slot} />
{/each}
{#if player.service}
  {#key player.service.key}<ServiceFrame {player} session={player.service} />{/key}
{/if}

{#if current}
  <footer aria-label="Проигрыватель">
    <button class="artwork" onclick={showLyrics} aria-label="Текст песни" aria-pressed={lyricsOpen} aria-keyshortcuts="Control+L"
      title={lyricsOpen ? 'Скрыть текст песни · Ctrl+L' : 'Показать текст песни · Ctrl+L'}>
      {#key current.id}<img bind:this={cover} class="appear" fetchpriority="high" alt="" referrerpolicy="no-referrer" {...trackImage(current.id,current.artwork,'player',current.embeddedArtwork)} />{/key}
      {#if overlap && player.outgoingProgress<1}<img class="fadingArt" alt="" style:opacity={1-player.outgoingProgress} referrerpolicy="no-referrer" {...trackImage(overlap.previous.id,overlap.previous.artwork,'player')} />{/if}
    </button>
    <div class="songInfo">
      <div class="songLabel">
        <button class="song" onclick={showTrack} aria-label="О треке: {current.title}" title={current.title}>
          {#key current.id}<TrackTitle item={current} effect={modification(current,current.cloud)} appear />{/key}
        </button>
        {#key current.id}
          <div class="byline appear">
            {#if performer && current.artist}
              <button class="artist" onclick={() => performer && showArtist(performer)} title="Профиль: {current.artist}">{artistLabel(current.artist,current.cloud)}</button>
            {:else}<span class="artist">{artistLabel(current.artist)}</span>{/if}
            {#if player.recovering}
              <span role="status" class="provider">Ищем другой источник…</span>
            {:else if player.online.active}
              <span aria-hidden="true">·</span>
              <span class="provider"><PlatformLogo source="soundcloud" />SoundCloud</span>
            {:else if player.playingSource}
              <span aria-hidden="true">·</span>
              <button class="provider" title="Открыть источник записи" onclick={() => player.playingSource && void viewPage(player.playingSource.url).catch(e => player.error = String(e))}><PlatformLogo source={sourceOf(player.playingSource)} />{sourceName(player.playingSource)}</button>
            {:else if current.cloud?.catalog}
              <span aria-hidden="true">·</span>
              <button class="provider" title="Открыть страницу трека" onclick={() => current && void viewPage(current.id).catch(e => player.error = String(e))}><PlatformLogo source={sourceOf(current.cloud)} />{sourceName(current.cloud)}</button>
            {:else if current.fileMatch?.tracks[0]}
              {const link=$derived(current.fileMatch.tracks[0])}
              <span aria-hidden="true">·</span>
              <button class="provider" title="Открыть совпадение · играет локальный файл" onclick={()=>void viewPage(link.url).catch(e=>player.error=String(e))}><PlatformLogo source={sourceOf(link)} />{sourceName(link)}</button>
            {:else if current.local!==undefined && current.fileInfo?.origin}
              {const origin=$derived(current.fileInfo.origin)}
              <span aria-hidden="true">·</span>
              <button class="provider" title="Открыть источник из тегов · играет локальный файл" onclick={()=>void viewPage(origin.url).catch(e=>player.error=String(e))}><PlatformLogo source={origin.provider} />{services[origin.provider]}</button>
            {/if}
          </div>
        {/key}
      </div>
      <button class={['icon', {liked}]} aria-pressed={liked} aria-label="В любимые"
        onclick={() => current && player.like(current.id)}><Heart /></button>
    </div>
    <div class="transport">
      {#if !searching&&!player.searchQueue}
        <button class="icon option shuffle" aria-label="Перемешать" title="Перемешать" aria-pressed={player.shuffle} onclick={() => player.shuffle = !player.shuffle}><Shuffle /></button>
      {/if}
      {@render skipButton(-1)}
      <button class="icon toggle" aria-label={label} title={label} onclick={() => player.toggle()}>
        {#if player.busy}<LoaderCircle class="spin" />{:else if player.playing}<Pause />{:else}<Play />{/if}
      </button>
      {@render skipButton(1)}
      <button class="icon option" aria-label="Повтор трека" title="Повтор трека" aria-pressed={player.repeat} onclick={() => player.repeat = !player.repeat}><Repeat1 /></button>
    </div>
    {#key current.id}<Timeline {player} />{/key}
    <div class="level">
      <button class="icon" aria-label={player.volume ? 'Выключить звук' : 'Включить звук'} onclick={() => player.mute()}>
        {#if !player.volume}<VolumeX />{:else if player.volume < 50}<Volume1 />{:else}<Volume2 />{/if}
      </button>
      <input class="volume" style:--fill="{player.volume}%" type="range" min="0" max="100" value={player.volume}
        aria-label="Громкость" aria-valuetext="{player.volume}%"
        onwheel={e => { e.preventDefault(); player.setVolume(player.volume - Math.sign(e.deltaY)); }}
        oninput={e => player.setVolume(e.currentTarget.valueAsNumber)} />
      <span aria-hidden="true">{player.volume}%</span>
    </div>
    <div class="footerTools">
      {#if recording && !player.recovering && !player.widgetId && player.canUseYandex(recording)}
        <YandexSave {player} track={recording} compact />
      {/if}
      <button class={['icon','flowButton',{enabled:player.flow.options.enabled}]} popovertarget="flow-menu" aria-label="Переходы между треками"
        title={overlap ? `${overlap.previous.title} → ${current.title} · ${effects[overlap.plan.effect]}${overlap.plan.preservePitch?' · с сохранением тональности':''}` : 'Переходы между треками'}>
        <Waves />
        {#if overlap}<svg class="progress" viewBox="0 0 40 40" aria-hidden="true"><circle cx="20" cy="20" r="18" fill="none" stroke="currentColor" pathLength="1" stroke-dasharray="{player.flowProgress} 1" /></svg>{/if}
      </button>
      <button class="icon queueLink" aria-label="Показать очередь" aria-current={queueOpen ? 'page' : undefined} title="Очередь · 4" onclick={showQueue}><ListMusic /></button>
      {#if player.recommendationKey && !current.cloud?.fromLikes && (player.playing || player.paused || player.busy)}
        {const action=$derived(added?'Уже в плейлисте':'Добавить в плейлист')}
        <button class="icon savePick" aria-label={action} title={target?`${action} «${target.title}»`:action}
          aria-haspopup={target?undefined:'dialog'} disabled={!!added||!shelves.ready||shelves.saving} onclick={addRecommendation}>
          {#if added}<Check />{:else}<ListPlus />{/if}
        </button>
      {/if}
      <div id="flow-menu" class="flowSurface glassPopup" popover="auto" bind:this={popup} {@attach glassLens}>
        <FlowSettings {player} compact close={()=>popup?.hidePopover()} />
      </div>
    </div>
  </footer>
{/if}

<style>
  .skipControl{position:relative;display:flex;flex:none}
  .skipPreview{position:absolute;z-index:1;pointer-events:none;bottom:calc(100% + 1.45rem);left:50%;translate:-50% 0;
    display:flex;align-items:center;gap:.8rem;width:19rem;padding:.75rem .9rem .75rem .75rem;
    border:1px solid var(--rim);border-radius:var(--round);background:var(--card);box-shadow:var(--panel-shadow),0 8px 24px #0002;
    transition:opacity var(--quick),translate var(--quick) var(--ease);
    @starting-style{opacity:0;translate:-50% 4px}}
  :global(:root[data-glass=on]) .skipPreview{
    background:var(--glass-glint),rgb(var(--card-rgb) / calc(.66 - .22 * var(--glass-clear)));
    backdrop-filter:var(--library-filter)}
  .skipPreview img{flex:none;width:3.8rem;aspect-ratio:1;border-radius:10px}
  .previewInfo{flex:1;min-width:0;line-height:1.4}
  .previewLabel{display:flex;align-items:center;justify-content:space-between;font-size:.78rem;font-weight:750;color:var(--accent-ink);margin-bottom:.12rem}
  .previewLabel time,.previewInfo span{color:var(--muted);font-weight:550}
  .previewLabel time{font-variant-numeric:tabular-nums}
  .previewInfo strong{display:-webkit-box;-webkit-line-clamp:2;line-clamp:2;-webkit-box-orient:vertical;overflow:hidden;overflow-wrap:anywhere;letter-spacing:-.015em}
  .previewInfo span{display:block;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;font-size:.88rem}
  .footerTools{display:flex;align-items:center;gap:2px}
  .savePick{background:var(--accent-soft);color:var(--accent-ink)}
  .savePick:disabled{opacity:.82}
  @media(max-width:920px){.footerTools:has(:global(.yandexSave)) :global(.icon){width:2.1rem;height:2.3rem}}
  .artwork{border-radius:13px}
  @media(max-width:1000px){.footerTools button{width:2.25rem;height:2.25rem}.footerTools{gap:0}}
  @media(max-width:755px){footer{padding-inline:16px;gap:7px;grid-template-columns:auto minmax(110px,1fr) auto minmax(125px,1.1fr) auto auto}.level .volume{width:54px}.artwork{width:50px}}
  :global(:root[data-motion=off]) .fadingArt{display:none}
  .flowButton{position:relative;color:var(--muted)}
  .flowButton.enabled,.flowButton:has(.progress),.footerTools:has(:popover-open) .flowButton{color:var(--accent-ink);background:var(--accent-soft)}
  .progress{position:absolute;inset:0;width:100%;height:100%;rotate:-90deg;pointer-events:none}
  #flow-menu{inset:auto var(--gutter) calc(var(--bottom) - 8px) auto;transform-origin:bottom right;width:min(31em,90vw);padding:0;max-height:calc(100dvh - var(--bottom) - 6px);--pad:1.15em}
  @media(max-width:780px){.footerTools button{width:2.15rem;height:2.15rem}.footerTools{gap:0}}
  .provider{flex:none;font-size:.94em;max-width:64%;overflow:hidden;text-overflow:ellipsis;display:block;white-space:nowrap;--logo-size:1.1em;--cloud-width:1.65em}
  .provider :global(.platformLogo){margin-right:.35em;vertical-align:-.17em}
  button.provider:focus-visible{text-decoration:underline}
</style>
