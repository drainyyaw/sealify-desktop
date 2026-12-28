<script lang="ts">
  import { labelledTitle, modification } from './SearchText';

  type Title={title:string};
  let {item,effect=modification(item),appear=false}:{item:Title;effect?:string;appear?:boolean}=$props();
</script>

{#if effect}
  <span class="versionTitle">
    <strong class={{appear}} title={item.title}>{labelledTitle(item.title)}</strong>
    <span class="modification" title="Изменённая версия: {effect}" role="img" aria-label="Изменённая версия: {effect}">
      <svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-linecap="round" stroke-width="1.6" aria-hidden="true">
        <path d="M3 6v4m3-8v12m4-10v8m3-6v4" />
      </svg>
      <span>{effect}</span>
    </span>
  </span>
{:else}
  <strong class={{appear}}>{item.title}</strong>
{/if}

<style>
  .versionTitle,.modification{display:flex;align-items:center;min-width:0}
  .versionTitle{gap:.52rem;max-width:100%}
  .versionTitle strong{min-width:0}
  .modification{flex:none;max-width:clamp(2rem,100% - 3rem,11rem);gap:.25rem;padding:.12rem .46rem;border-radius:1rem;
    color:var(--accent-ink);background:var(--accent-soft);background-image:var(--control-glint,none);box-shadow:var(--glass-edge,none);
    font-size:.76rem;line-height:1.4;font-weight:750;white-space:nowrap}
  .modification svg{width:1em;height:1em;flex:none}
  .modification span{overflow:hidden;text-overflow:ellipsis}
  :global(.song) .modification span{display:none}
  :global(.song) .modification{padding:.22rem}
  @media(forced-colors:active){.modification{outline:1px solid currentColor}}
</style>
