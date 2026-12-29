<script lang="ts">
  import { getContext } from 'svelte';
  import { trackSelection,type TrackSelection } from './TrackFilters';
  import Waves from '@lucide/svelte/icons/waves';
  import Link from '@lucide/svelte/icons/link';
  import { effects,recipeFor,fadeLabel } from './Flow';
  import type { Session,Song } from './Session.svelte';
  let {player,from,to,adjacent=true}:{player:Session;from:Song;to:Song;adjacent?:boolean}=$props();
  const selection=getContext<TrackSelection|undefined>(trackSelection);
  const custom=$derived(player.flow.find(from.id,to.id));
  const r=$derived(recipeFor(player.flow.state,from,to));
  const available=$derived(!!player.flowSource(from) && !!player.flowSource(to));
  const description=$derived(r && !available ? 'Только громкость' : r ? `${effects[r.effect]} · ${fadeLabel(r)}` : custom ? 'Выключен' : 'Настроить переход');
</script>

{#if !selection?.sorted && (!selection?.ids || selection.ids.has(to.id))}
<div class={['flowLink',{linked:!!custom && adjacent}]}>
  <button class={{custom:!!custom}} onclick={()=>player.flow.open(player,from,to)} title="{from.title} → {to.title}" aria-label="Переход: {from.title} → {to.title}" aria-haspopup="dialog">
    {#if custom}<Link aria-hidden="true" />Переход · {:else}<Waves aria-hidden="true" />{/if}{description}
    {#if !adjacent}<span>→ {to.title}</span>{/if}
  </button>
</div>
{/if}

<style>
  .flowLink{display:flex;align-items:center;gap:1rem;justify-content:center;height:var(--link-height)}
  .flowLink::before,.flowLink::after{content:'';flex:1;height:1px;background:var(--rule)}
  .linked::before,.linked::after{background:linear-gradient(to right,transparent,color-mix(in srgb,var(--accent) 45%,transparent))}
  .linked::after{transform:scaleX(-1)}
  .flowLink+:global(.track){border-color:transparent}
  button{font-size:.83rem;font-weight:650;color:var(--muted);border-radius:18px;padding:.22rem .8rem}
  button:hover,.custom{background:var(--accent-soft);color:var(--accent-ink)}
  .custom{box-shadow:inset 0 0 0 1px color-mix(in srgb,var(--accent) 22%,transparent)}
  .custom:hover{background:color-mix(in srgb,var(--accent) 20%,transparent)}
  button :global(svg){width:1rem}
  span{max-width:32vw;overflow:hidden;text-overflow:ellipsis}
</style>
