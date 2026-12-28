<script lang="ts">
  import type { Snippet } from 'svelte';
  import ChevronDown from '@lucide/svelte/icons/chevron-down';
  import FlowRange from './FlowRange.svelte';
  import SettingStep from './SettingStep.svelte';
  import { curves,descriptions,effects,seconds,type Effect,type Recipe } from './Flow';
  let {value,change,compact=false,times,rules}:{value:Recipe;change:(patch:Partial<Recipe>)=>void;compact?:boolean;times?:Snippet;rules?:Snippet}=$props();
  const modes=Object.keys(effects) as Effect[];
  const symbols:Record<Effect,string>={
    auto:'M1 14C12 14 12 3 23 3M1 3C12 3 12 14 23 14M19 1l4 2-2 4',
    crossfade:'M1 2C11 2 13 14 23 14M1 14C11 14 13 2 23 2',
    bass:'M2 8H5L8 2L12 15L16 5L19 8H22',
    echo:'M2 1v14M7 3v10M12 4v8M17 6v4M22 7v2',
    filter:'M1 3H11Q16 3 17 9T23 14M1 14H11',
    vinyl:'M19 8A7 7 0 1 1 5 8A7 7 0 1 1 19 8M13 8a1 1 0 1 1-2 0 1 1 0 1 1 2 0M8 8a4 4 0 0 1 4-4',
    reverb:'M1 8h2l2-6 3 12 3-10 3 8 2-6 2 4 2-2h3',
    beat:'M2 2v12M6 6v4M10 6v4M14 2v12M18 6v4M22 6v4',
  };
  const shapes={linear:'M0 20L60 0', smooth:'M0 20C20 20 40 0 60 0',power:'M0 20Q30 0 60 0'};
</script>

<div class={['flowControls',{compact,settings:!!rules}]}>
  <div class="modes" role="group" aria-label="Эффект перехода">
    {#each modes as mode}
      <button class="mode" data-effect={mode} aria-pressed={value.effect===mode} title={descriptions[mode]}
        onclick={()=>change({effect:mode})}>
        <svg viewBox="0 0 24 16" fill="none" stroke="currentColor" aria-hidden="true"><path d={symbols[mode]}/></svg>
        {effects[mode]}
      </button>
    {/each}
  </div>
  <p>{descriptions[value.effect]}</p>
  {#if rules}
    <div class="columns">
      <div class="parameters">
        <div class="prefRow">Длительность
          <SettingStep name="Длительность перехода" min={500} max={12000} step={500} value={value.durationMs} format={seconds} change={durationMs=>change({durationMs})} />
        </div>
        <div class="prefRow">Интенсивность
          <SettingStep name="Интенсивность эффекта" max={100} step={5} value={value.intensity} format={n=>`${n}%`}
            disabled={value.effect==='crossfade' || value.effect==='beat'} change={intensity=>change({intensity})} />
        </div>
        <label class="prefRow">Кривая громкости
          <span class="curvePicker"><select class="settingsSelect" value={value.curve} aria-label="Кривая громкости" onchange={e=>change({curve:e.currentTarget.value as Recipe['curve']})}>
            {#each Object.entries(curves) as [id,label]}<option value={id}>{label}</option>{/each}
          </select><ChevronDown /></span>
        </label>
      </div>
      {@render rules()}
    </div>
  {:else}
  <div class={['params',{withTimes:!!times}]}>
    {@render times?.()}
    {#if !times}
      <FlowRange title="Длительность" name="Длительность перехода" min={500} max={12000} step={500} value={value.durationMs}
        display={seconds(value.durationMs)} adjust={durationMs=>change({durationMs})} />
    {/if}
    {#if !compact}
      <FlowRange title="Интенсивность" name="Интенсивность эффекта" max={100} step={5} value={value.intensity}
        display="{value.intensity}%" disabled={value.effect==='crossfade' || value.effect==='beat'} adjust={intensity=>change({intensity})} />
      <label class="parameter">Кривая громкости
        <span class="readout curve">
          <svg viewBox="0 0 60 20" preserveAspectRatio="none" aria-hidden="true">
            <path d="{shapes[value.curve]}V20Z" fill="var(--wash)"/>
            <path d={shapes[value.curve]} stroke="var(--mark)" fill="none" vector-effect="non-scaling-stroke"/>
          </svg>
          <select value={value.curve} aria-label="Кривая громкости" onchange={e=>change({curve:e.currentTarget.value as Recipe['curve']})}>
            {#each Object.entries(curves) as [id,label]}<option value={id}>{label}</option>{/each}
          </select>
          <ChevronDown />
        </span>
      </label>
    {/if}
  </div>
  {/if}
</div>

<style>
  .flowControls{display:flex;flex-direction:column}
  .modes{display:grid;grid-template-columns:1.08fr 1fr .78fr .78fr 1fr .9fr 1.42fr 1fr;gap:3px;padding:4px;border-radius:var(--inside);background:var(--tint)}
  .mode{flex-direction:column;gap:.36em;min-height:4.3em;font-weight:650;font-size:.9em;letter-spacing:-.01em;color:var(--muted);border-radius:calc(var(--inside) - 3px)}
  .mode svg{width:2em;height:1.36em;stroke-width:1.55;stroke-linecap:round;stroke-linejoin:round;transition:scale var(--quick) var(--ease)}
  .mode:hover{color:var(--accent-ink);background-color:var(--accent-faint)}
  .mode:hover svg{scale:1.08}
  .mode[aria-pressed=true]{background:var(--card);color:var(--accent-ink);font-weight:750;box-shadow:0 1px 5px #2918041a,inset 0 0 0 1px var(--accent-soft)}
  .mode[aria-pressed=true] svg{color:var(--accent)}
  p{text-align:center;color:var(--muted);font-size:.91em;padding:.65em 0 1.25em;line-height:1.4}
  .params{display:grid;grid-template-columns:repeat(3,minmax(0,1fr));gap:1.25em}
  .params.withTimes{grid-template-columns:repeat(3,minmax(0,1fr)) 1.25fr;gap:1em}
  .curve svg,.curve :global(.lucide){position:absolute;pointer-events:none}
  .curve>svg{inset:auto 8px 4px;width:calc(100% - 16px);height:24%;stroke-width:1.35}
  .curve :global(.lucide){right:.38em;top:39%;translate:0 -50%;width:1.14em}
  select{appearance:none;position:relative;width:100%;min-width:0;height:100%;background:transparent;border:0;outline:none;padding:0 1.5em .67em .3em;text-align:center;font:inherit;font-weight:670;color:inherit;cursor:pointer}
  option{background:var(--card);color:inherit}
  .compact .modes{grid-template-columns:repeat(4,1fr)}
  .compact .mode{min-height:3.9em;gap:.21em}
  .compact .params{grid-template-columns:1fr}
  .compact p{padding-bottom:.78em}
  .flowControls.settings .modes{padding:0;gap:.9em;background:none;box-shadow:none}
  .settings .mode{background:linear-gradient(var(--tint),transparent),var(--tint);min-height:5.15em;font-size:.95em;border-radius:1.2em;color:inherit}
  .settings .mode:hover{background-color:var(--accent-soft)}
  .settings .modes .mode[aria-pressed=true]{background:var(--accent-ink);color:var(--card);box-shadow:none}
  :global(:root[data-tone=dark]) .settings .modes .mode[aria-pressed=true]{background:var(--custom-ink,#ffa888);color:#171717}
  .settings .mode[aria-pressed=true] svg{color:inherit}
  .settings p{padding:.87em 0 1.5em}
  .columns{display:grid;grid-template-columns:minmax(0,1.15fr) minmax(0,1fr);align-items:center;gap:2.6em}
  .settings .parameters .prefRow{min-height:4.35em;font-size:1em}
  .curvePicker{position:relative}.curvePicker select{padding:.58rem 2rem .58rem .88rem}
  .curvePicker :global(svg){position:absolute;right:.74em;top:50%;translate:0 -50%;pointer-events:none;color:var(--accent-ink);width:1em}
  @media(max-width:940px){.settings .modes{gap:.46em}.columns{gap:1.2em}.settings .mode{font-size:.86em}}
  @media(max-width:790px){.settings .modes{grid-template-columns:repeat(4,1fr)}.columns{grid-template-columns:1fr}.settings .parameters .prefRow{min-height:3.2em}}
  @media(max-height:700px){.settings .mode{min-height:4.28em}.settings p{padding:.56em 0 .78em}}
  @media(max-width:795px){.params.withTimes{font-size:.93em;gap:.72em}.mode{font-size:.86em}}
  @media(max-height:700px){.mode{min-height:3.65em;gap:.22em}p{padding-block:.38em .55em}}
</style>
