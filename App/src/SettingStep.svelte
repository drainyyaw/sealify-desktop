<script lang="ts">
  import Minus from '@lucide/svelte/icons/minus';
  import Plus from '@lucide/svelte/icons/plus';
  let {name,value,min=0,max,step,disabled=false,format,change,id}:{
    name:string;value:number;min?:number;max:number;step:number;disabled?:boolean;
    format:(n:number)=>string;change:(n:number)=>void;id?:string;
  }=$props();
  const values=$derived(Array.from({length:1+Math.floor((max-min)/step)},(_,i)=>min+i*step));
</script>
<span class="stepper">
  <button aria-label="Уменьшить: {name}" disabled={disabled || value<=min} onclick={()=>change(Math.max(min,value-step))}><Minus /></button>
  <select {id} {value} {disabled} aria-label={name} onchange={e=>change(Number(e.currentTarget.value))}>
    {#if !values.includes(value)}<option {value}>{format(value)}</option>{/if}
    {#each values as n}<option value={n}>{format(n)}</option>{/each}
  </select>
  <button aria-label="Увеличить: {name}" disabled={disabled || value>=max} onclick={()=>change(Math.min(max,value+step))}><Plus /></button>
</span>
<style>
  .stepper{display:grid;grid-template-columns:2.18em 5em 2.18em;align-items:center;flex:none;padding:.18em;height:2.75em;border-radius:2em;border:1px solid var(--rule);background:var(--tint);font-size:.95em}
  .stepper:has(select:disabled){opacity:.6}
  button{height:100%;color:inherit;border-radius:50%}
  button:enabled:hover{background:var(--accent-soft);color:var(--accent-ink)}
  button :global(svg){width:1.1em;height:1.1em;stroke-width:2.3}
  select{appearance:none;min-width:0;text-align:center;font:inherit;font-weight:760;font-variant-numeric:tabular-nums;color:var(--accent-ink);background:var(--card);box-shadow:inset 0 0 0 1px var(--rule),0 1px 3px #0001;height:100%;border:0;border-radius:2em;cursor:pointer;padding:0}
  select:focus-visible{outline:2px solid var(--accent-ink);outline-offset:1px}
  select:enabled:is(:hover,:open){box-shadow:inset 0 0 0 1px var(--accent-ink)}
  select:disabled{cursor:default}
  @supports (appearance:base-select){
    select,select::picker(select){appearance:base-select}
    select{display:flex;align-items:center;justify-content:center;gap:.5em;padding-inline:.32em}
    select::picker-icon{content:'';width:.42em;height:.42em;flex:none;border:solid currentColor;border-width:0 1.6px 1.6px 0;rotate:45deg;margin:-.2em 0 0;transition:rotate var(--quick)}
    select:open::picker-icon{rotate:225deg;margin-top:.2em}
    select::picker(select){position-area:bottom span-all;justify-self:anchor-center;position-try-fallbacks:flip-block;inset:auto;margin-block:.48rem;
      width:min(20rem,95vw);max-height:min(24rem,46vh);overflow:auto;overscroll-behavior:contain;padding:.58rem;border-radius:1.35rem;
      border:1px solid var(--rule);color:var(--ink);background:var(--floating-surface,var(--card));box-shadow:0 12px 36px #0003,inset 0 1px var(--rim);
      font:680 .94rem Manrope,sans-serif;font-variant-numeric:tabular-nums;grid-template-columns:repeat(4,minmax(0,1fr));gap:.32rem}
    select:open::picker(select){display:grid}
    .stepper select option{display:flex;justify-content:center;align-items:center;padding:.52rem .1rem;min-height:2.45rem;border-radius:.78rem;cursor:pointer;color:inherit;background:var(--tint)}
    option::checkmark{display:none}
    .stepper select option:hover{background:var(--accent-soft);color:var(--accent-ink)}
    .stepper select option:checked{color:var(--on-accent,white);background:var(--accent)}
    .stepper select option:focus-visible{outline:2px solid var(--accent-ink);outline-offset:-2px}
  }
</style>
