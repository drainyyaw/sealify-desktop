<script lang="ts">
  import { logoChoices } from './LogoImages';
  import type { Preferences } from './Preferences.svelte';
  import Check from '@lucide/svelte/icons/check';
  import Palette from '@lucide/svelte/icons/palette';
  import RotateCcw from '@lucide/svelte/icons/rotate-ccw';
  let {preferences}:{preferences:Preferences}=$props();
  const logo=$derived(preferences.value.logos.taskbar);
</script>

<section class="logos glassPanel" aria-labelledby="logo-title">
  <div class="panelTitle">
    <h2 id="logo-title"><Palette />Значок приложения</h2>
    <button class="icon" aria-label="Сбросить значок" title="Вернуть классический значок"
      disabled={!preferences.ready || logo==='classic'} onclick={()=>preferences.setLogo('classic')}><RotateCcw /></button>
  </div>
    <div class="options" role="group" aria-label="Значок Windows и Discord" data-logo-target="taskbar">
      {#each logoChoices as choice (choice.key)}
        {const selected=$derived(logo===choice.key)}
        <button type="button" class="option" title={choice.name} aria-label={choice.name} aria-pressed={selected} data-logo={choice.key} disabled={!preferences.ready}
          onclick={()=>preferences.setLogo(choice.key)}>
          <span><img src={choice.src} alt="" decoding="async" />{#if selected}<i><Check /></i>{/if}</span>
        </button>
      {/each}
    </div>
  {#if preferences.logoError}<small role="alert">{preferences.logoError}</small>{/if}
</section>

<style>
  .logos{padding:1.3rem clamp(12px,1.65vw,27px)}
  .logos .panelTitle h2{font-size:1.11rem}
  small{display:block;margin-top:.22rem;line-height:1.4;font-size:.83rem;color:var(--muted)}
  .options{display:grid;grid-template-columns:repeat(4,minmax(0,1fr));gap:.48rem;margin-top:1rem;max-width:calc(22rem + 10px)}
  .option{padding:.24rem;border-radius:27%;border:1px solid var(--rule);background:var(--tint)}
  .option:hover{background:var(--tint)}
  .option[aria-pressed=true]{border-color:var(--accent);background:var(--accent-faint)}
  .option span{position:relative;width:100%}
  img{width:100%;aspect-ratio:1;border-radius:24%;box-shadow:0 2px 3px #210f0a24;transition:transform var(--smooth) var(--ease)}
  .option:hover img{transform:translateY(-2px)}
  .option i{position:absolute;right:-5px;bottom:-3px;display:grid;place-items:center;width:1.18rem;height:1.18rem;border-radius:50%;background:var(--accent);color:var(--on-accent,white);box-shadow:0 0 0 2px var(--card)}
  .option :global(svg){width:.82rem;height:.82rem;stroke-width:3}
  @media(max-width:1000px){.logos{grid-column:1/-1}.options{grid-template-columns:repeat(8,minmax(0,1fr));max-width:47rem}}
  @media(max-width:560px){.options{grid-template-columns:repeat(4,minmax(0,1fr))}}
  @media(max-height:700px){.logos{padding-block:.75rem}.options{margin-top:.6rem}}
</style>
