<script lang="ts">
  import { formatTime } from './Player';
  import { effects,fadeLabel } from './Flow';
  import { wavePath } from './Waveform';
  import type { Session } from './Session.svelte';

  let { player }: { player: Session } = $props();
  let width = $state(0);
  let hover = $state<number>();
  let preview = $state<number>();
  let dragging = $state(false);
  let path = $derived(wavePath(player.waveform, width));
  let duration = $derived(player.duration);
  let position = $derived(Math.min(duration, preview ?? player.position));
  const elapsed = $derived(formatTime(position));
  const total = $derived(formatTime(duration));
  let progress = $derived(duration ? position / duration : 0);
  const fineSteps = $derived(duration > width * 250);
  let cursor = $derived(preview ?? hover);
  let cursorPercent = $derived(duration && cursor !== undefined ? 100 * cursor / duration : 0);

  function point(event: PointerEvent & {currentTarget: HTMLInputElement}) {
    if (!duration) return;
    if (event.buttons === 1 && preview !== undefined) dragging = true;
    const bounds = event.currentTarget.getBoundingClientRect();
    const ratio = Math.max(0, Math.min(1, (event.clientX - bounds.left) / bounds.width));
    hover = Math.round(ratio * duration);
  }

  function release() {
    dragging = false;
    preview = undefined;
  }

  function keyboard(event: KeyboardEvent) {
    const direction = event.key === 'ArrowLeft' ? -1 : event.key === 'ArrowRight' ? 1 : 0;
    if (direction) {
      event.preventDefault();
      player.seek(position + direction * (event.shiftKey ? 1000 : 5000));
    }
  }
</script>

<div class="ruler" style:--time-width="{total.length}ch">
  <span>{elapsed}</span>
  <div class={['wave',{dragging,fineSteps,running:player.playing && preview === undefined}]} bind:clientWidth={width}
    style:--position="{progress * 100}%" style:--cursor="{cursorPercent}%"
    title={player.nextFlow && !player.overlap ? `Далее: ${player.upcoming[0].title} · ${effects[player.nextFlow.transition.effect]} · ${fadeLabel(player.nextFlow.transition)}` : undefined}>
    {#if player.nextFlow && duration && !player.overlap}
      <i class="mixZone" style:left="{player.nextFlow.start/duration*100}%" style:width="{player.nextFlow.transition.durationMs/duration*100}%"></i>
    {/if}
    {#if path}
      <div class="waveBars" aria-hidden="true">
        <svg viewBox="0 0 {width} 40" preserveAspectRatio="none" stroke-linecap="round" fill="none">
          <path id="wave-bars" d={path} />
        </svg>
        <div class="wavePlayed">
          <svg viewBox="0 0 {width} 40" preserveAspectRatio="none" stroke-linecap="round" fill="none">
            <defs><linearGradient id="wave-tones"><stop stop-color="var(--accent)" /><stop offset="1" stop-color="var(--material-wave,var(--accent))" /></linearGradient></defs>
            <use href="#wave-bars" />
          </svg>
        </div>
      </div>
    {:else}
      <div class="rail"></div>
    {/if}
    {#if duration}
      <div class="waveCursor" aria-hidden="true"><b class="playhead"></b></div>
      {#if cursor !== undefined}
        {#if preview === undefined}<i class="guide"></i>{/if}
        <span class="timeHint" aria-hidden="true">{formatTime(cursor)}</span>
      {/if}
    {/if}
    <input type="range" aria-label="Перемотка" aria-valuetext="{elapsed} из {total}"
      min="0" max={duration} value={position} disabled={!duration || player.busy}
      onpointermove={point} onpointerenter={point} onpointerleave={() => hover = undefined}
      onpointercancel={() => { release(); hover = undefined; }}
      onkeydown={keyboard} oninput={e => preview = e.currentTarget.valueAsNumber}
      onchange={e => { player.seek(e.currentTarget.valueAsNumber); release(); }} />
  </div>
  <span>{total}</span>
</div>

<style>
  :global(:root[data-material]:not([data-material-wave])) .wave{--accent:var(--material-wave);--accent-ink:var(--material-wave);--accent-soft:color-mix(in srgb,var(--accent) 12%,transparent)}
  :global(:root[data-material-wave]) .wave{--wave-rest:var(--material-rest);--track-rest:var(--material-rest)}
  :global(:root[data-material-wave]) .wave use{stroke:url(#wave-tones)}
  :global(:root[data-material-wave]) .rail::before{background:linear-gradient(90deg,var(--accent),var(--material-wave))}
  .mixZone{position:absolute;inset-block:0;min-width:3px;background:var(--accent-soft);border-left:1px dashed var(--accent);pointer-events:none;border-radius:2px}
</style>
