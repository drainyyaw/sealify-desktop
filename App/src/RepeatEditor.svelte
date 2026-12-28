<script lang="ts">
  import Repeat from '@lucide/svelte/icons/repeat';
  import Undo from '@lucide/svelte/icons/undo-2';
  import { untrack } from 'svelte';
  import { sungText } from './LyricTiming';

  let {rows,initial,close,apply,autoAvailable}:{rows:string[];initial:number[];close:()=>void;
    apply:(order:number[],manual:boolean)=>void;autoAvailable:boolean}=$props();
  let order=$state.raw(untrack(()=>initial));
  let start=$state(0), end=$state(0), after=$state(0);
  let undo=$state.raw<{at:number;count:number}[]>([]);
  const count=$derived(end-start+1);
  const invalid=$derived(count<1 || after<end || order.length+count>2000);
  function insert() {
    if(invalid) return;
    const at=after+1;
    order=[...order.slice(0,at),...order.slice(start,end+1),...order.slice(at)];
    undo=[...undo,{at,count}];
    after+=count;
  }
  function revert() {
    const action=undo.at(-1);
    if(!action) return;
    order=[...order.slice(0,action.at),...order.slice(action.at+action.count)];
    undo=undo.slice(0,-1);
    after=action.at-1;
    start=end=0;
  }
</script>

<section class="repeatEditor" aria-label="Повторы строк">
  <div class="actions"><h2>Повторы строк</h2><button class="minor" onclick={close}>Отмена</button></div>
  <div class="choices">
    <p>Выберите одну строку или целый припев. Метки изменятся после подтверждения разметки.</p>
    <label>Начало повтора
      <select aria-label="Начало повтора" value={start} onchange={e=>{start=Number(e.currentTarget.value);end=start;after=start;}}>
        {#each order as row,i}<option value={i}>{i+1}. {sungText(rows[row])}</option>{/each}
      </select>
    </label>
    <label>До строки включительно
      <select aria-label="Конец повтора" value={end} onchange={e=>{end=Number(e.currentTarget.value);after=end;}}>
        {#each order as row,i}<option value={i} disabled={i<start}>{i+1}. {sungText(rows[row])}</option>{/each}
      </select>
    </label>
    <label>Вставить после строки
      <select aria-label="Вставить после строки" bind:value={after}>
        {#each order as row,i}<option value={i} disabled={i<end}>{i+1}. {sungText(rows[row])}</option>{/each}
      </select>
    </label>
    <div class="actions">
      <button class="minor add" disabled={invalid} onclick={insert}><Repeat />Добавить повтор</button>
      <button class="minor" disabled={!undo.length} onclick={revert}><Undo />Убрать последний</button>
    </div>
    <small role="status">Строк: {order.length}{#if undo.length} · Вставлено: {order.length-initial.length}{/if}{#if invalid} · Лимит — 2000 строк{/if}</small>
  </div>
  <div class="actions">
    <button class="minor" disabled={!undo.length} onclick={()=>apply(order,true)}>Разметить вручную</button>
    <button class="solid" disabled={!undo.length || !autoAvailable} onclick={()=>apply(order,false)}>Синхронизировать</button>
  </div>
</section>

<style>
  .repeatEditor{grid-row:1/-1;display:grid;grid-template-rows:auto minmax(0,1fr) auto;gap:.85rem;min-height:0;min-width:0}
  .actions{display:flex;gap:.7rem;align-items:center;justify-content:space-between;flex-wrap:wrap}
  h2{font-size:1.35rem;letter-spacing:-.035em}
  .choices{min-width:0;overflow:auto;display:grid;align-content:center;align-content:safe center;gap:.8rem;padding:.2rem .35rem .2rem 0}
  label,p,small{font-size:.9rem;color:var(--muted);line-height:1.4;min-width:0}
  select{display:block;margin-top:.24rem;max-width:100%;width:100%;color:var(--text,#302923);font:inherit;background:var(--card);padding:.55rem .75rem;border:1px solid var(--rule);border-radius:12px;text-overflow:ellipsis}
  .add{color:var(--accent-ink)}.solid{height:2.75rem;padding-inline:1rem}
  @media(max-height:650px){.choices{gap:.42rem}select{padding:.4rem .6rem}.repeatEditor{gap:.5rem}}
  @container(max-width:30rem){.minor,.solid{font-size:.85rem}.actions{gap:.4rem}.solid{padding-inline:.8rem}}
</style>
