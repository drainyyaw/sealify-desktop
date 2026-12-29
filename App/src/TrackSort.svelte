<script lang="ts">
  import Sort from '@lucide/svelte/icons/arrow-down-up';
  import ArrowDown from '@lucide/svelte/icons/arrow-down';
  import ArrowUp from '@lucide/svelte/icons/arrow-up';
  import ChevronDown from '@lucide/svelte/icons/chevron-down';
  import { initialOrder,sortFields,type SortField,type TrackOrder } from './TrackFilters';

  let {order=$bindable(),ready,changed,defaultLabel='Исходный порядок'}:{
    order?:TrackOrder;ready:boolean;changed?:()=>void;defaultLabel?:string;
  }=$props();
  const fields=Object.keys(sortFields) as SortField[];
  const directions:Record<SortField,[string,string]>={
    title:['От А до Я','От Я до А'],artist:['От А до Я','От Я до А'],album:['От А до Я','От Я до А'],
    duration:['Сначала короткие','Сначала длинные'],added:['Сначала старые','Сначала новые'],
    popularity:['Сначала менее популярные','Сначала популярные'],
    plays:['Сначала реже прослушанные','Сначала чаще прослушанные'],
    last:['Сначала давние','Сначала недавние'],bpm:['Сначала медленные','Сначала быстрые'],
  };
  const direction=$derived(order && directions[order.field][Number(order.descending)]);
  const reverse=$derived(order && directions[order.field][Number(!order.descending)]);
  function select(field:string){
    order=field ? initialOrder(field as SortField) : undefined;
    changed?.();
  }
  function flip(){
    if(order)order={...order,descending:!order.descending};
    changed?.();
  }
</script>

<div class={['trackSort',{sorted:!!order}]}>
  <label title={order?`${sortFields[order.field]} · ${direction}`:'Сортировка треков'}>
    <Sort aria-hidden="true" />
    <select aria-label="Сортировка треков" value={order?.field??''} onchange={event=>select(event.currentTarget.value)}>
      <option value="">{defaultLabel}</option>
      {#each fields as field}
        <option value={field} disabled={!ready && (field==='plays'||field==='last')}>{sortFields[field]}</option>
      {/each}
    </select>
    <ChevronDown aria-hidden="true" />
  </label>
  {#if order}
    <button type="button" aria-label="Изменить направление сортировки" aria-pressed={order.descending}
      title="{direction}. Нажмите: {reverse}" onclick={flip}>
      {#if order.descending}<ArrowDown />{:else}<ArrowUp />{/if}
    </button>
  {/if}
</div>

<style>
  .trackSort,label{display:flex;align-items:center;min-width:0}
  .trackSort{height:2.55rem;max-width:100%;border-radius:1.4rem;border:1px solid var(--rule);background:var(--tint);font:680 .9rem Manrope,sans-serif}
  .trackSort:is(.sorted,:hover,:focus-within){background:var(--accent-soft);color:var(--accent-ink)}
  label{position:relative;height:100%;font:inherit;color:inherit;border-radius:1.4rem;overflow:clip}
  label :global(svg){position:absolute;pointer-events:none;width:1rem;height:1rem;left:.85rem}
  label :global(svg:last-child){left:auto;right:.68rem;transition:rotate var(--quick)}
  label:has(select:open) :global(svg:last-child){rotate:180deg}
  select{appearance:none;cursor:pointer;color:inherit;font:inherit;background:none;border:0;border-radius:inherit;padding:0 2rem 0 2.35rem;min-width:0;max-width:17.5rem;height:100%;text-overflow:ellipsis;field-sizing:content}
  option{font:640 .93rem Manrope,sans-serif;background:var(--card);color:var(--text,#302923)}
  button{flex:none;width:2.4rem;height:100%;color:inherit;border-radius:0 1.4rem 1.4rem 0;border-left:1px solid var(--rule)}
  button:hover{background:var(--tint)}button :global(svg){width:1.1rem;height:1.1rem}
  :is(select,button):focus-visible{outline:2px solid var(--accent-ink);outline-offset:-2px}
  @supports (appearance:base-select){
    select,select::picker(select){appearance:base-select}
    select{display:flex;align-items:center;justify-content:flex-start}select::picker-icon{display:none}
    select::picker(select){margin-block:.4rem;padding:.36rem;min-width:15rem;max-height:70dvh;overflow:auto;background:var(--card);color:var(--text);box-shadow:0 10px 32px #0003;border:1px solid var(--rule);border-radius:1.1rem}
    option{min-height:2.5rem;padding:.52rem .75rem;border-radius:.75rem;cursor:pointer}
    option:checked{background:var(--accent-soft);color:var(--accent-ink)}option:disabled{opacity:.5;cursor:default}
    option:enabled:is(:hover,:focus-visible){background:var(--tint);outline:none}
  }
  @container(max-width:45rem){label :global(svg:first-child){display:none}select{padding-left:.8rem;max-width:12rem}}
  @container(max-width:29rem){
    label{width:2.5rem;flex:none}
    label :global(svg:first-child){display:block;left:.74rem}label :global(svg:last-child){display:none}
    select{position:absolute;inset:0;field-sizing:fixed;width:100%;max-width:100%;padding:0;font-size:0}
    label:focus-within{outline:2px solid var(--accent-ink);outline-offset:-2px}
  }
</style>
