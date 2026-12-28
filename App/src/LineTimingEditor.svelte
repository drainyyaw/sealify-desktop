<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import Undo from '@lucide/svelte/icons/undo-2';
  import { lineStarts, type Page } from './Lyrics';
  import { fitDraft, formatMark, parseMark } from './LyricTiming';
  import type { Session } from './Session.svelte';

  let {player,page,initial,shift,uncertain,preview,draft,close,apply}:{player:Session;page:Page;initial:number;
    shift:number;uncertain:number[];preview:boolean;draft:boolean;close:()=>void;apply:(times:number[],fixed?:number[])=>Promise<void>}=$props();
  const original=untrack(()=>lineStarts(page));
  const offset=untrack(()=>page.offset+shift);
  const first=untrack(()=>initial);
  const pinned=untrack(()=>new Map(original.flatMap((t,i)=>draft && !uncertain.includes(i) ? [[i,t] as const] : [])));
  let fixed=$state.raw(pinned);
  let selected=$state(first);
  let starts=$state.raw(original);
  let input=$state(formatMark(Math.max(0,original[first]+offset)));
  let list:HTMLDivElement;
  let saving=$state(false), error=$state('');
  const lower=$derived.by(()=>{
    if(!draft) return Math.max(0,offset,selected ? starts[selected-1]+offset+1 : 0);
    for(let i=selected-1;i>=0;i--) if(fixed.has(i)) return starts[i]+(selected-i)*200;
    return selected*200;
  });
  const upper=$derived.by(()=>{
    if(!draft) return Math.min(86_400_000+offset,player.duration ? player.duration-1 : 86_400_000,
      selected+1<starts.length ? starts[selected+1]+offset-1 : Infinity);
    for(let i=selected+1;i<starts.length;i++) if(fixed.has(i)) return starts[i]-(i-selected)*200;
    return player.duration-(starts.length-selected)*200;
  });
  const time=$derived(parseMark(input));
  const valid=$derived(time!==undefined && time>=lower && time<=upper);
  const dirty=$derived(starts.some((t,i)=>t!==original[i]) || fixed.size!==pinned.size);
  const now=$derived(Math.round(player.position));
  const playing=$derived.by(()=>{
    const next=starts.findIndex(t=>t+offset>now);
    return (next<0 ? starts.length : next)-1;
  });

  function update(value:string) {
    input=value;
    error='';
    if(!valid || time===undefined) return;
    if(draft) {
      const pins=new Map(fixed).set(selected,time);
      const fitted=fitDraft(original,pins,player.duration);
      if(fitted) {starts=fitted;fixed=pins;}
      return;
    }
    const next=starts.slice();
    next[selected]=time-offset;
    starts=next;
  }
  function reset() {
    if(!draft) return update(formatMark(Math.max(0,original[selected]+offset)));
    const pins=new Map(fixed);
    if(pinned.has(selected)) pins.set(selected,original[selected]);
    else pins.delete(selected);
    const fitted=fitDraft(original,pins,player.duration);
    if(fitted) {starts=fitted;fixed=pins;select(selected);}
  }
  function select(i:number) {
    selected=i;
    input=formatMark(Math.max(0,starts[i]+offset));
    error='';
  }
  function nudge(by:number) {
    const base=time??(starts[selected]+offset);
    update(formatMark(Math.max(lower,Math.min(upper,base+by))));
  }
  async function save() {
    if(!dirty || !valid || saving) return;
    saving=true;
    try {await apply(starts,draft?[...fixed.keys()]:undefined);}
    catch(e) {error=e instanceof Error ? e.message : String(e);}
    finally {saving=false;}
  }
  function escape(e:KeyboardEvent) {
    if(e.key!=='Escape' || document.querySelector('dialog[open], :popover-open')) return;
    e.preventDefault();e.stopImmediatePropagation();
    if(!saving) close();
  }
  onMount(()=>{
    const row=list?.children[initial] as HTMLElement|undefined;
    if(row) list.scrollTop=row.offsetTop-(list.clientHeight-row.offsetHeight)/2;
  });
</script>

<svelte:window onkeydowncapture={escape} />

<section class="lineEditor" aria-label="Правка времени строк">
  <div class="actions">
    <h2>{draft?'Черновик':'Начало строк'}</h2>
    <button class="minor" disabled={saving} onclick={close}>Отмена</button>
    <button class="solid saveLineTimes" disabled={!valid || !dirty || saving} onclick={save}>{preview?'Применить':'Сохранить'}</button>
  </div>
  <div class="timeline" bind:this={list}>
    {#each page.lines as row,i}
      <button class={{doubt:draft?!fixed.has(i):uncertain.includes(i) && starts[i]===original[i],changed:draft?fixed.has(i):starts[i]!==original[i]}}
        aria-pressed={i===selected} aria-current={i===playing?'true':undefined} disabled={saving}
        title={row.content || 'Пауза'} onclick={()=>select(i)}>
        <time>{formatMark(Math.max(0,starts[i]+offset))}</time>
        <span dir="auto">{row.content || '··· Пауза'}</span>
      </button>
    {/each}
  </div>
  <div class="adjustments">
    <div class="actions">
      <button class="step" disabled={saving || lower>upper || time===undefined || time<=lower} onclick={()=>nudge(-100)} aria-label="Строка на 0,1 секунды раньше">−0,1 с</button>
      <input type="text" aria-label="Начало строки" aria-invalid={!valid} autocomplete="off" maxlength="12" spellcheck="false"
        title="Минуты:секунды,миллисекунды или секунды" disabled={saving} value={input}
        oninput={e=>update(e.currentTarget.value)} onfocus={e=>e.currentTarget.select()}
        onkeydown={e=>{if(e.key==='Enter' && valid) e.currentTarget.blur();}} />
      <button class="step" disabled={saving || lower>upper || time===undefined || time>=upper} onclick={()=>nudge(100)} aria-label="Строка на 0,1 секунды позже">+0,1 с</button>
      <button class="icon" title="Вернуть исходную метку" aria-label="Вернуть исходную метку" disabled={saving || (valid && (draft ? fixed.get(selected)===pinned.get(selected) : starts[selected]===original[selected]))}
        onclick={reset}><Undo /></button>
    </div>
    <div class="actions">
      <button class="minor capture" disabled={saving || player.busy} onclick={()=>update(formatMark(now))} aria-label="Поставить текущее время">Поставить сейчас · {formatMark(now)}</button>
      <button class="minor" disabled={!valid || !player.duration || player.busy || saving} onclick={()=>{if(time!==undefined) player.seek(time);}}>К метке</button>
    </div>
    <small role="status">{error || (time===undefined ? 'Введите время, например 0:12,500.' : lower>upper ? 'Сначала сдвиньте соседнюю метку.' :
      !valid ? `Допустимо от ${formatMark(lower)} до ${formatMark(upper)}` : draft ? 'Задайте начало вокала. Остальные метки подстроятся.' : `Строка ${selected+1} из ${starts.length} · Выберите строку для правки`)}</small>
  </div>
</section>

<style>
  .lineEditor{grid-row:1/-1;min-height:0;min-width:0;display:grid;grid-template-rows:auto minmax(0,1fr) auto;gap:.85rem;font-variant-numeric:tabular-nums}
  .actions{display:flex;align-items:center;justify-content:space-between;gap:.55rem;min-width:0}
  h2{font-size:1.3rem;letter-spacing:-.045em;margin-right:auto}.solid{padding-inline:1.1rem;height:2.65rem}
  .timeline{overflow:auto;overscroll-behavior:contain;position:relative;min-height:0;padding:3px}
  .timeline button{display:grid;grid-template-columns:6.2em minmax(0,1fr);text-align:left;width:100%;padding:.78rem .8rem;border-radius:13px;gap:.65rem;color:var(--muted);margin-bottom:2px}
  .timeline button:hover{background:var(--tint)}.timeline button[aria-pressed=true]{background:var(--accent-soft);color:inherit}
  .timeline button[aria-current]{box-shadow:inset 3px 0 var(--accent)}
  time{font-size:.88em;font-weight:650}.changed time,[aria-pressed=true] time,.capture{color:var(--accent-ink)}
  .doubt time::after{content:' •';color:var(--accent)}.timeline span{white-space:pre-wrap;overflow-wrap:anywhere;font-weight:700;line-height:1.4}
  .adjustments{display:grid;gap:.7rem;padding:1rem;background:var(--panel-surface);border-radius:var(--panel-radius);box-shadow:var(--panel-shadow)}
  .step,input{border-radius:12px;height:2.7rem;background:var(--tint);font-weight:700;text-align:center}.step{padding-inline:.85rem;flex:none}.step:hover:enabled{color:var(--accent-ink)}
  input{flex:1;width:7em;user-select:text;box-shadow:inset 0 0 0 1px var(--rule)}input:focus,input[aria-invalid=true]{box-shadow:inset 0 0 0 1px var(--accent)}
  small{color:var(--muted);font-size:.85rem}.adjustments:has([aria-invalid=true]) small{color:var(--accent-ink)}
  @container(max-width:30rem){.lineEditor{font-size:.91rem;gap:.5rem}.adjustments{padding:.75rem;gap:.5rem}.step{padding-inline:.65rem}.minor,.solid{font-size:.87rem}h2{font-size:1.16rem}.actions{gap:.4rem}}
  @container(max-width:22rem){.lineEditor{font-size:.85rem}.solid,.step{padding-inline:.5rem}.adjustments{padding:.5rem}h2{font-size:1rem}.timeline button{padding:.5rem}.icon{width:2rem}}
</style>
