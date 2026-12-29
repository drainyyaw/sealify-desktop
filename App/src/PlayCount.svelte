<script lang="ts" module>
  const number=new Intl.NumberFormat('ru-RU');
  const compact=new Intl.NumberFormat('ru-RU',{notation:'compact',maximumFractionDigits:1});
</script>

<script lang="ts">
  import Headphones from '@lucide/svelte/icons/headphones';
  import { getContext } from 'svelte';
  import PopularityBadge from './PopularityBadge.svelte';
  import { popularityContext,type PopularityContext,type PopularityView } from './Popularity';
  import type {Session} from './Session.svelte';
  import {rotationWeight} from './Rotation';
  let {player,id,popularity}:{player:Session;id:string;popularity?:PopularityView}=$props();
  const context=getContext<PopularityContext|undefined>(popularityContext);
  const ranking=$derived(popularity ?? context?.view);
  const row=$derived(player.counts.get(id));
  const count=$derived(row?.count??0);
  const reduced=$derived(player.shuffle&&count>2&&rotationWeight(row,player.rotation,player.counts.now)<1);
  const label=$derived(!player.counts.ready?'Статистика недоступна':`Ваши прослушивания: ${number.format(count)}${reduced?' · Реже в перемешивании':''}`);
</script>

{#if ranking?.byId.has(id)}
  <PopularityBadge row={ranking.byId.get(id)} selected={ranking.selected} />
{:else}
  <span class={['playCount',{reduced}]} role="img" aria-label={label} title={label}>
    <Headphones aria-hidden="true" />{player.counts.ready?(count>=10000?compact:number).format(count):'—'}
  </span>
{/if}

<style>
  .playCount{display:inline-flex;align-items:center;justify-content:end;flex:none;gap:.38rem;min-width:2.85rem;color:var(--muted);font-size:.86rem;font-weight:620;white-space:nowrap;font-variant-numeric:tabular-nums}
  .playCount :global(svg){width:1.03rem;height:1.03rem;opacity:.8}.reduced{color:var(--accent-ink)}
  @media(max-width:850px){.playCount{min-width:2.25rem;gap:.24rem;font-size:.8rem}.playCount :global(svg){width:.94rem}}
</style>
