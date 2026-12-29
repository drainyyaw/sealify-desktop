<script lang="ts">
  import Waves from '@lucide/svelte/icons/waves';
  import ArrowRight from '@lucide/svelte/icons/arrow-right';
  import RotateCcw from '@lucide/svelte/icons/rotate-ccw';
  import Trash from '@lucide/svelte/icons/trash-2';
  import Check from '@lucide/svelte/icons/check';
  import ArrowUpRight from '@lucide/svelte/icons/arrow-up-right';
  import FlowControls from './FlowControls.svelte';
  import SettingStep from './SettingStep.svelte';
  import { defaults,effects,fadeLabel,type Pair } from './Flow';
  import type { Session } from './Session.svelte';
  let {player,compact=false,close}:{player:Session;compact?:boolean;close?:()=>void}=$props();
  const flow=$derived(player.flow);
  const o=$derived(flow.options);
  const switches=[['manual','При ручном переключении'],['preserveAlbum','Не сводить треки одного альбома'],
    ['silence','Пропускать тишину'],['matchLevel','Выравнивать громкость на стыке'],['sync','Подстраивать ритм в автомиксе'],
    ['preservePitch','Сохранять тональность при смене темпа']] as const;
  const next=$derived(player.upcoming[0]);
  function edit(pair?:Pair) {
    close?.();
    flow.open(player,pair ? player.songById(pair.from) : undefined,pair ? player.songById(pair.to) : undefined);
  }
</script>

{#snippet rules()}
  <div class="switches" role="group" aria-label="Правила переходов">
    {#each switches as [key,label]}
      <button role="checkbox" aria-checked={o[key]} onclick={()=>flow.update({[key]:!o[key]})}>{label}{#if o[key]}<Check class="selectionCheck" aria-hidden="true" />{/if}</button>
    {/each}
  </div>
{/snippet}
<div class={['flowSettings',{compact}]} inert={!flow.ready}>
  <div class="flowHeader">
    <h2><Waves /> {compact?'Переходы':'Переходы между треками'}</h2>
    {#if !compact}<button class="icon" title="Сбросить настройки переходов" aria-label="Сбросить настройки переходов" onclick={()=>flow.update(defaults)}><RotateCcw /></button>{/if}
    <button class="flowSwitch" role="switch" aria-label="Переходы между треками" aria-checked={o.enabled} onclick={()=>flow.update({enabled:!o.enabled})}>
      {#if compact}{o.enabled ? 'Вкл.' : 'Выкл.'}{/if}<i aria-hidden="true"></i>
    </button>
  </div>
  <FlowControls value={o} {compact} rules={compact?undefined:rules} change={patch=>flow.update({...patch,enabled:true})} />
  {#if !compact}
    <div class="prefRow tempo">Допустимое изменение темпа
      <SettingStep name="Допустимое изменение темпа" min={1} max={8} step={1} value={o.tempoLimit} format={n=>`±${n}%`} change={tempoLimit=>flow.update({tempoLimit})} />
    </div>
  {/if}
  <div class={{bottom:!compact}}>
  {#if player.widgetId || (next && !player.flowSource(next))}
    <p>Для наложения треков и эффектов нужен файл или MP3. Виджеты площадок играют без сведения.</p>
  {:else if compact && player.repeat}<p>Отключите повтор трека, чтобы перейти к следующему.</p>
  {:else if compact && next && o.enabled}
    <p>Далее: {next.title} · {player.nextFlow ? `${effects[player.nextFlow.transition.effect]} · ${fadeLabel(player.nextFlow.transition)}` : 'Без сведения'}</p>
  {:else if !compact}<p>Сведение доступно для файлов и потоковых MP3.</p>{/if}
  <button class="open" onclick={()=>edit()}>{#if !compact}<ArrowUpRight />{/if}Редактор переходов{#if compact}<ArrowRight />{/if}</button>
  </div>
  {#if !compact && flow.pairs.length}
    <details>
      <summary>Мои переходы · {flow.pairs.length}</summary>
      {#each flow.pairs as pair}
        <div class="saved">
          <button disabled={!player.songById(pair.from) || !player.songById(pair.to)} onclick={()=>edit(pair)} title="Открыть пару из медиатеки">{pair.label}</button>
          <span>{effects[pair.effect]} · {fadeLabel(pair)}</span>
          <button class="icon" aria-label="Удалить переход: {pair.label}" onclick={()=>flow.remove(pair)}><Trash /></button>
        </div>
      {/each}
    </details>
  {/if}
  {#if flow.error}<p role="alert">{flow.error}</p>{/if}
</div>

<style>
  .flowSettings{padding:1.05em var(--pad) 1.2em}
  .tempo{margin-top:.75rem;flex-wrap:wrap;gap:.5em}
  .flowHeader,h2,.saved{display:flex;align-items:center;gap:.6rem}
  .flowHeader{margin-bottom:.85em}
  h2{margin-right:auto;font-size:1.3em;letter-spacing:-.035em}
  h2 :global(svg){color:var(--accent-ink)}
  .flowHeader .icon{width:2rem;height:2rem;color:var(--muted)}
  .flowHeader .icon :global(svg),.saved :global(svg){width:1.1rem}
  .flowSwitch{font-size:.94em;gap:.7rem;color:var(--muted);padding:.4rem 0}
  .flowSwitch[aria-checked=true]{color:var(--accent-ink)}
  .switches{display:grid;border:1px solid var(--rule);background:var(--tint);border-radius:1.05rem;overflow:hidden}
  .switches button{position:relative;white-space:normal;text-align:left;min-height:3.06em;justify-content:space-between;font-weight:625;letter-spacing:-.014em;padding:.56em 1.32em;gap:1em}
  .switches button+button::before{position:absolute;content:'';inset:0 1.32em auto;height:1px;background:var(--rule)}
  .switches button:hover{background:var(--tint)}.switches button:active{transform:none}.switches button:focus-visible{outline-offset:-3px}
  .bottom{display:flex;align-items:center;justify-content:space-between;gap:1em;border-top:1px solid var(--rule);margin-top:.72em;padding-top:.85em}
  .bottom p{margin:0;font-size:.9em}.bottom .open{gap:.55em;font-size:.94em;padding:.62em 1em}
  @media(max-height:700px){.switches button{min-height:2.72em;padding-block:.42em}.flowSettings:not(.compact){padding-block:.8em}}
  p{font-size:.94em;color:var(--muted);margin:.9em 0;line-height:1.45;overflow-wrap:anywhere}
  .open{font-weight:700;gap:1rem;background:var(--accent-soft);color:var(--accent-ink);border-radius:12px;padding:.8em 1.2em}
  .open:hover{background:color-mix(in srgb,var(--accent) 20%,transparent)}
  .compact p{margin-bottom:0}
  .compact .open{width:100%;justify-content:space-between;margin-top:1em}
  .open :global(svg){width:1.05rem}
  details{margin-top:1em;padding-top:.9em;border-top:1px solid var(--rule)}
  summary{cursor:pointer;font-weight:680}
  .saved{border-top:1px solid var(--rule);margin-top:.5rem;gap:1rem}
  .saved button:first-child{display:block;overflow:hidden;text-overflow:ellipsis;margin-right:auto;text-align:left}
  .saved span{white-space:nowrap;color:var(--muted)}
</style>
