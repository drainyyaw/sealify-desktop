<script lang="ts">
  import { services } from './Catalog';
  import type { PopularityView,PopularitySource } from './Popularity';
  import type { TrackOrder } from './TrackFilters';
  import PlatformLogo from './PlatformLogo.svelte';
  import TrendingUp from '@lucide/svelte/icons/trending-up';
  import Loader from '@lucide/svelte/icons/loader-circle';
  let {order=$bindable(),view,loading=false,changed}:{
    order?:TrackOrder;view?:PopularityView;loading?:boolean;changed?:()=>void;
  }=$props();
  function choose(source?:PopularitySource){
    if(!order || order.source===source)return;
    order={...order,source};
    changed?.();
  }
  const explanation='Чем выше трек в топах и чем больше площадок его отмечают, тем выше он в общем рейтинге. Для треков вне топов учитываются доступные счётчики и индексы. Треки без данных идут в конце.';
</script>

{#if order?.field==='popularity' && view}
  <div class="popularityBar" role="group" aria-label="Популярность на площадках">
    {#if view.sources.length || order.source}
      <button type="button" aria-pressed={!order.source} title={explanation} onclick={()=>choose()}><TrendingUp />Общий рейтинг</button>
      {#each view.sources as source (source)}
        <button type="button" aria-pressed={source===order.source} onclick={()=>choose(source)}><PlatformLogo {source}/>{services[source]}</button>
      {/each}
      {#if order.source && !view.sources.includes(order.source)}
        <button type="button" aria-pressed="true" disabled>{services[order.source]}</button>
      {/if}
    {/if}
    <span role="status" title={explanation}>
      {#if loading}<Loader class="spin" />Загружаем рейтинги…
      {:else if view.count}Есть данные: {view.count} из {view.byId.size}
      {:else}Для этих треков нет данных о популярности{/if}
    </span>
  </div>
{/if}

<style>
  .popularityBar,button,span{display:flex;align-items:center;gap:.44rem}
  .popularityBar{flex-wrap:wrap;margin:.55rem 0 .35rem;font-size:.86rem;color:var(--muted)}
  button{border-radius:2rem;background:var(--tint);font-weight:680;padding:.45rem .8rem;max-width:100%}
  button:is(:hover,[aria-pressed=true]){color:var(--accent-ink);background:var(--accent-soft)}
  button[aria-pressed=true]{box-shadow:inset 0 0 0 1px var(--accent-ink)}
  button:focus-visible{outline:2px solid var(--accent-ink);outline-offset:1px}
  span{font-size:.84rem;margin-inline:.3rem;line-height:1.45;min-height:1.9rem}
  .popularityBar :global(.lucide){width:1.1rem;height:1.1rem}
</style>
