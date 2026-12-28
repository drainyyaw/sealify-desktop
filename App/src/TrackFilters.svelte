<script lang="ts">
  import { type Snippet } from 'svelte';
  import Search from '@lucide/svelte/icons/search';
  import X from '@lucide/svelte/icons/x';
  import SlidersHorizontal from '@lucide/svelte/icons/sliders-horizontal';
  import RotateCcw from '@lucide/svelte/icons/rotate-ccw';
  import { emptyFilters,filterCount,formats,invalidPlays,platforms,type Filters } from './TrackFilters';

  let {filters=$bindable(),total,found,ready,label='Поиск по трекам',changed,children}:{
    filters:Filters;total:number;found:number;ready:boolean;label?:string;changed?:()=>void;children?:Snippet;
  }=$props();
  let expanded=$state(false);
  let panel:HTMLDivElement;
  let search:HTMLInputElement;
  const id=$props.id();
  const active=$derived(filterCount(filters));
  const advanced=$derived(active-Number(!!filters.query.trim()));
  const invalid=$derived(invalidPlays(filters));

  function reset(){
    filters=emptyFilters();changed?.();search.focus({preventScroll:true});
  }
  function clear(){
    filters.query='';changed?.();search.focus({preventScroll:true});
  }
  function keys(e:KeyboardEvent){
    if(e.isComposing)return;
    if(e.key==='Tab' || e.key===' ' && e.target instanceof HTMLButtonElement)e.stopPropagation();
    if(e.key==='Enter' && e.target instanceof HTMLInputElement)e.preventDefault();
    if(e.key!=='Escape' || (!expanded&&!active&&!filters.query))return;
    e.preventDefault();e.stopPropagation();
    if(e.target===search && filters.query)clear();
    else if(active)reset();
    else {expanded=false;search.focus({preventScroll:true});}
  }
  function shortcut(e:KeyboardEvent){
    if(e.target instanceof Element && panel.contains(e.target))keys(e);
    if(!e.ctrlKey||e.altKey||e.metaKey||e.shiftKey||e.code!=='KeyF'||e.isComposing||e.defaultPrevented)return;
    if(document.querySelector(':popover-open'))return;
    const scope=document.querySelector('dialog[open]') ?? document;
    const focused=e.target instanceof Element && e.target.closest('.trackFilters');
    if((focused || scope).querySelector('.quickFilter input')!==search || search.closest('[inert]'))return;
    e.preventDefault();e.stopPropagation();
    search.scrollIntoView({block:'center'});search.select();
  }
</script>

<svelte:document onkeydown={shortcut} />

<div class="trackFilters" role="search" aria-label="Фильтрация списка" bind:this={panel} oninput={changed}>
  <div class="bar">
    <div class="quickFilter">
      <Search />
      <input type="text" aria-label={label} placeholder="Трек, исполнитель, альбом…" title="{label} · Ctrl+F" aria-keyshortcuts="Control+F"
        autocomplete="off" spellcheck="false" bind:this={search} bind:value={filters.query} maxlength="256" />
      {#if filters.query}<button type="button" title="Очистить поиск" aria-label="Очистить поиск" onclick={clear}><X /></button>{/if}
    </div>
    <button type="button" class={['filterToggle',{applied:advanced>0}]} aria-label="Фильтры треков" title="Фильтры треков" aria-expanded={expanded} aria-controls={expanded?id:undefined}
      onclick={()=>expanded=!expanded}><SlidersHorizontal /><span>Фильтры</span>{#if advanced}<b>{advanced}</b>{/if}</button>
    {#if active}
      <small role="status" aria-label="Найдено треков">{found} из {total}</small>
      <button type="button" class="reset" aria-label="Сбросить фильтры" title="Сбросить фильтры" onclick={reset}><RotateCcw /><span>Сбросить</span></button>
      {@render children?.()}
    {/if}
  </div>
  {#if expanded}
    <div class="fields" {id}>
      <label>Название<input type="text" placeholder="Любое" autocomplete="off" bind:value={filters.title} maxlength="200" /></label>
      <label>Исполнитель<input type="text" placeholder="Любой" autocomplete="off" bind:value={filters.artist} maxlength="200" /></label>
      <label>Альбом<input type="text" placeholder="Любой" autocomplete="off" bind:value={filters.album} maxlength="200" /></label>
      <label>Площадка<select aria-label="Площадка" bind:value={filters.platform}>
        <option value="">Все площадки</option>
        {#each Object.entries(platforms) as [key,name]}<option value={key}>{name}</option>{/each}
      </select></label>
      <label>Источник звука<select aria-label="Источник звука" bind:value={filters.audio}>
        <option value="">Все источники</option><option value="manual">Выбран вручную</option><option value="other">Другая запись</option>
        {#each Object.entries(platforms) as [key,name]}<option value={key}>{name}</option>{/each}
      </select></label>
      <label>Аудиофайл<select aria-label="Аудиофайл" bind:value={filters.file}>
        <option value="">Любой</option><option value="offline">Есть офлайн</option><option value="local">С компьютера</option>
        <option value="saved">Скачан с площадки</option><option value="online">Без файла</option>
      </select></label>
      <label>Формат файла<select aria-label="Формат файла" bind:value={filters.format}>
        <option value="">Все форматы</option>{#each formats as format}<option>{format}</option>{/each}<option value="unknown">Неизвестен</option>
      </select></label>
      <label>Длительность<select aria-label="Длительность" bind:value={filters.duration}>
        <option value="">Любая</option><option value="short">До 2 мин</option><option value="medium">2–4 мин</option>
        <option value="long">4–7 мин</option><option value="extended">От 7 мин</option><option value="unknown">Неизвестна</option>
      </select></label>
      <label>Доступность<select aria-label="Доступность" bind:value={filters.availability}>
        <option value="">Все</option><option value="playable">Можно слушать</option><option value="missing">Нет записи</option>
      </select></label>
      <label>Любимые<select aria-label="Любимые" bind:value={filters.favorite}>
        <option value="">Все</option><option value="yes">В любимых</option><option value="no">Не в любимых</option>
      </select></label>
      <div class="plays">
        <span>{ready?'Ваши прослушивания':'Статистика недоступна'}</span>
        <div>
          <input type="number" aria-label="Прослушивания от" min="0" step="1" placeholder="От" disabled={!ready} bind:value={filters.minPlays} />
          <input type="number" aria-label="Прослушивания до" min="0" step="1" placeholder="До" disabled={!ready} bind:value={filters.maxPlays} />
          <button type="button" aria-pressed={filters.maxPlays===0&&filters.minPlays==null} disabled={!ready}
            onclick={()=>{filters.maxPlays=filters.maxPlays===0&&filters.minPlays==null?undefined:0;filters.minPlays=undefined;changed?.();}}>Не слушал</button>
        </div>
      </div>
    </div>
  {/if}
  {#if invalid}<p role="status">Укажите целые числа от нуля. Верхняя граница должна быть не меньше нижней.</p>
  {:else if active&&!found}<p role="status">Совпадений нет. Измените запрос или сбросьте фильтры.</p>{/if}
</div>

<style>
  .trackFilters{container-type:inline-size;flex:none;margin:.2rem 0 .65rem;min-width:0;font-size:.91rem;scroll-margin-top:5rem}
  .bar,.quickFilter,.plays>div{display:flex;align-items:center;gap:.5rem;min-width:0}
  .bar{flex-wrap:wrap}.quickFilter,.filterToggle,.reset{height:2.55rem;background:var(--tint);border:1px solid var(--rule);border-radius:1.4rem}
  .quickFilter{flex:1 1 10rem;padding:0 .5rem 0 .95rem}.quickFilter input{flex:1;height:100%}.quickFilter :global(svg){color:var(--muted)}
  .quickFilter button{height:1.85rem;width:1.85rem;border-radius:50%}.quickFilter button:hover{background:var(--tint)}
  button{flex:none;font-weight:690;gap:.45rem}.filterToggle,.reset{padding:0 1rem}.reset{color:var(--muted);background:none;border-color:transparent}
  .filterToggle:is(:hover,.applied,[aria-expanded=true]),.reset:hover,.plays button:is(:hover,[aria-pressed=true]){color:var(--accent-ink);background:var(--accent-soft)}
  .bar :global(svg){width:1.12rem;height:1.12rem;flex:none}b{font-variant-numeric:tabular-nums}
  small,p{font-size:.88rem;color:var(--muted)}small{white-space:nowrap;font-variant-numeric:tabular-nums}p{text-align:center;margin:.8rem 0}
  .fields{display:grid;gap:.65rem;grid-template-columns:repeat(4,minmax(0,1fr));padding:.8rem .2rem .25rem}
  label,.plays{display:grid;gap:.28rem;min-width:0;font-size:.82rem;color:var(--muted);font-weight:650}
  input{user-select:text}.fields input,select,.plays button{min-width:0;border-radius:.72rem;border:1px solid var(--rule);background:var(--tint);padding:0 .65rem;height:2.3rem;color:inherit;font:inherit;font-size:.9rem}
  select{cursor:pointer;text-overflow:ellipsis;width:100%}option{background:var(--card);color:inherit}.plays{grid-column:span 2}.plays input{width:0;flex:1}
  input::placeholder{color:var(--muted);opacity:.86}.fields :is(input,select):focus,.quickFilter:focus-within,button:focus-visible{outline:2px solid var(--accent-ink);outline-offset:-1px}
  .quickFilter input{scroll-margin-top:5rem}.fields :is(input,select){scroll-margin-top:4.6rem}
  @container(max-width:48rem){.fields{grid-template-columns:repeat(3,minmax(0,1fr))}.filterToggle,.reset{padding:0 .7rem}.reset span{display:none}}
  @container(max-width:34rem){.fields{grid-template-columns:repeat(2,minmax(0,1fr))}.filterToggle span{display:none}.quickFilter{flex-basis:7rem}.bar{gap:.32rem}.filterToggle,.reset{padding:0 .56rem}.plays>div{gap:.32rem}}
  @container(max-width:18rem){.fields{grid-template-columns:minmax(0,1fr)}.plays{grid-column:auto}.plays>div{flex-wrap:wrap}.plays input{min-width:4rem}}
</style>
