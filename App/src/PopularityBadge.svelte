<script lang="ts" module>
  import { services } from './Catalog';
  import type { Metric,PopularityRow,PopularitySource } from './Popularity';
  const number=new Intl.NumberFormat('ru-RU');
  const compact=new Intl.NumberFormat('ru-RU',{notation:'compact',maximumFractionDigits:1});
  const names={top:'место в топе исполнителя',views:'просмотры',plays:'прослушивания',index:'индекс популярности'};
  function description(m:Metric){
    const plays=m.plays!=null ? ` · прослушивания: ${number.format(m.plays)}` : '';
    return `${services[m.source]} · ${names[m.kind]}: ${number.format(m.value)}${plays}`;
  }
</script>

<script lang="ts">
  import PlatformLogo from './PlatformLogo.svelte';
  let {row,selected}:{row?:PopularityRow;selected?:PopularitySource}=$props();
  const metrics=$derived(row?.metrics.filter(m=>!selected || m.source===selected) ?? []);
  const label=$derived(metrics.map(description).join('\n') || 'Нет данных о популярности');
</script>

<span class="popularityBadge" role="img" aria-label={label} title={label}>
  {#each metrics.slice(0,3) as m (m.source)}
    <span class="metric"><PlatformLogo source={m.source} />{m.kind==='top'?`№${m.value}`:m.value>=10000?compact.format(m.value):number.format(m.value)}{#if selected && m.plays!=null} · {compact.format(m.plays)}{/if}</span>
  {:else}—{/each}
  {#if metrics.length>3}+{metrics.length-3}{/if}
</span>

<style>
  .popularityBadge,.metric{display:inline-flex;align-items:center;justify-content:end;gap:.7rem;font-variant-numeric:tabular-nums;white-space:nowrap}
  .popularityBadge{flex:none;font-size:.84rem;font-weight:650;color:var(--muted);--logo-size:1rem;--cloud-width:1.44rem}
  .metric{gap:.32rem}
  @media(max-width:900px){.popularityBadge{gap:.46rem;font-size:.79rem}}
  @container(max-width:32rem){.metric:nth-child(n+2){display:none}}
</style>
