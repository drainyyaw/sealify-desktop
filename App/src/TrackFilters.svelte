<script lang="ts">
  import { type Snippet } from 'svelte';
  import Search from '@lucide/svelte/icons/search';
  import AudioLines from '@lucide/svelte/icons/audio-lines';
  import X from '@lucide/svelte/icons/x';
  import SlidersHorizontal from '@lucide/svelte/icons/sliders-horizontal';
  import RotateCcw from '@lucide/svelte/icons/rotate-ccw';
  import { emptyFilters,filterCount,formats,invalidDuration,invalidPlays,platforms,type Filters } from './TrackFilters';
  import TrackSort from './TrackSort.svelte';
  import PopularityBar from './PopularityBar.svelte';
  import type { PopularityView } from './Popularity';

  let {filters=$bindable(),total,found,ready,label='Поиск по трекам',changed,children,popularity,loading,playlist=false,jump}:{
    playlist?:boolean;jump?:(panel:HTMLElement)=>void;
    popularity?:PopularityView;loading?:boolean;
    filters:Filters;total:number;found:number;ready:boolean;label?:string;changed?:()=>void;children?:Snippet;
  }=$props();
  let expanded=$state(false);
  let start=$state<HTMLDivElement>();
  let panel:HTMLDivElement;
  let search:HTMLInputElement;
  const id=$props.id();
  const active=$derived(filterCount(filters));
  const advanced=$derived(active-Number(!!filters.query.trim()));
  const invalid=$derived(invalidPlays(filters));
  const invalidTime=$derived(invalidDuration(filters));

  function revealResults(){
    if(!start)return;
    const main=panel.closest('main');
    // A sticky panel's offset follows the scroll position. Its marker stays in flow.
    if(main && start.getBoundingClientRect().top<main.getBoundingClientRect().top)start.scrollIntoView({block:'start'});
  }

  function reset(){
    filters={...emptyFilters(),order:filters.order};changed?.();revealResults();search.focus({preventScroll:true});
  }
  function clear(){
    filters.query='';changed?.();revealResults();search.focus({preventScroll:true});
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
    if(e.altKey||e.metaKey||e.shiftKey||e.isComposing||e.defaultPrevented)return;
    const slash=playlist&&!e.ctrlKey&&e.code==='Slash'&&!(e.target instanceof Element&&e.target.closest('input,textarea,select,[contenteditable]'));
    if(!slash&&!(e.ctrlKey&&e.code==='KeyF'))return;
    if(document.querySelector(':popover-open'))return;
    const scope=document.querySelector('dialog[open]') ?? document;
    const focused=e.target instanceof Element && e.target.closest('.trackFilters');
    if((focused || scope).querySelector('.quickFilter input')!==search || search.closest('[inert]'))return;
    e.preventDefault();e.stopPropagation();
    search.scrollIntoView({block:'nearest'});search.select();
  }
</script>

<svelte:document onkeydown={shortcut} />

{#if playlist}<div bind:this={start} aria-hidden="true"></div>{/if}
<div class={['trackFilters',{playlistSearch:playlist,expanded}]} role="search" aria-label="Фильтрация списка" bind:this={panel}>
  <div class={['bar',{searchSurface:playlist,glassTile:playlist}]}>
    <div class="quickFilter" oninput={playlist?revealResults:changed}>
      <Search />
      <input type="text" aria-label={label} placeholder={playlist?'Трек, исполнитель или альбом':'Трек, исполнитель, альбом…'} title="{label} · Ctrl+F" aria-keyshortcuts={playlist?'Control+F /':'Control+F'}
        autocomplete="off" spellcheck="false" bind:this={search} bind:value={filters.query} maxlength="256" />
      {#if filters.query}<button type="button" title="Очистить поиск" aria-label="Очистить поиск" onclick={clear}><X /></button>
      {:else if playlist}<kbd>Ctrl F</kbd>{/if}
    </div>
    {#if playlist&&active}<small role="status" aria-label="Найдено треков">{found} из {total}</small>{/if}
    <TrackSort bind:order={filters.order} {ready} changed={playlist?revealResults:changed} defaultLabel={playlist?'Мой порядок':undefined} />
    <button type="button" class={['filterToggle',{applied:advanced>0}]} aria-label="Фильтры треков" title="Фильтры треков" aria-expanded={expanded} aria-controls={expanded?id:undefined}
      onclick={()=>{revealResults();expanded=!expanded;}}><SlidersHorizontal /><span>Фильтры</span>{#if advanced}<b>{advanced}</b>{/if}</button>
    {#if playlist&&jump}<button class="jump" type="button" aria-label="К текущему треку" title="К текущему треку" onclick={()=>{expanded=false;jump?.(panel);}}><AudioLines /></button>{/if}
    {#if active}
      {#if !playlist}<small role="status" aria-label="Найдено треков">{found} из {total}</small>{/if}
      <button type="button" class="reset" aria-label="Сбросить фильтры" title="Сбросить фильтры" onclick={reset}><RotateCcw /><span>Сбросить</span></button>
    {/if}
    {#if active || filters.order}{@render children?.()}{/if}
  </div>
  <PopularityBar bind:order={filters.order} view={popularity} {loading} {changed} />
  {#if expanded}
    <div class="fields" {id} oninput={changed}>
      <label>Название<input type="text" placeholder="Любое" autocomplete="off" bind:value={filters.title} maxlength="200" /></label>
      <label>Исполнитель<input type="text" placeholder="Любой" autocomplete="off" bind:value={filters.artist} maxlength="200" /></label>
      <label>Альбом<input type="text" placeholder="Любой" autocomplete="off" bind:value={filters.album} maxlength="200" /></label>
      <label>Жанр<input type="text" placeholder="Любой" autocomplete="off" bind:value={filters.genre} maxlength="100" /></label>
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
        <option value="long">4–7 мин</option><option value="extended">От 7 мин</option><option value="range">Свой диапазон</option><option value="unknown">Неизвестна</option>
      </select></label>
      {#if filters.duration==='range'}
        <div class="plays timeRange">
          <span>Длительность · мин:сек</span>
          <div>
            <input type="text" aria-label="Длительность от" aria-invalid={invalidTime} maxlength="7" placeholder="От 2:30" bind:value={filters.fromTime} />
            <input type="text" aria-label="Длительность до" aria-invalid={invalidTime} maxlength="7" placeholder="До 5:00" bind:value={filters.toTime} />
          </div>
        </div>
      {/if}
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
  {#if invalidTime}<p role="status">Укажите минуты или мин:сек, например 3:30. Время «до» должно быть не меньше времени «от».</p>
  {:else if invalid}<p role="status">Укажите целые числа от нуля. Верхняя граница должна быть не меньше нижней.</p>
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
  @container(max-width:68rem){.reset span{display:none}.reset{padding:0 .6rem}}
  @container(max-width:49rem){.fields{grid-template-columns:repeat(3,minmax(0,1fr))}.filterToggle{padding:0 .7rem}.bar:has(small) .filterToggle span{display:none}}
  @container(max-width:34rem){.fields{grid-template-columns:repeat(2,minmax(0,1fr))}.filterToggle span{display:none}.quickFilter{flex-basis:7rem}.bar{gap:.32rem}.filterToggle,.reset{padding:0 .56rem}.plays>div{gap:.32rem}}
  @container(max-width:18rem){.fields{grid-template-columns:minmax(0,1fr)}.plays{grid-column:auto}.plays>div{flex-wrap:wrap}.plays input{min-width:4rem}}
  .playlistSearch{margin:0 0 .55rem;top:0;z-index:2;scroll-margin-top:0}
  .playlistSearch:not(.expanded){position:sticky;container-type:inline-size scroll-state}
  @container scroll-state(stuck: top){
    .playlistSearch .bar.glassTile{backdrop-filter:var(--library-filter,none)}
    :global([data-glass=off]) .playlistSearch .bar{background:var(--card)}
  }
  .playlistSearch .bar{gap:.42rem;padding:.36rem .55rem .36rem .95rem}
  .playlistSearch .bar:has(.quickFilter:focus-within){outline:1px solid var(--accent-ink);outline-offset:-1px}
  .playlistSearch .quickFilter{background:none;border:0;padding:0 .6rem 0 0;gap:.65rem;border-radius:0}
  .playlistSearch .quickFilter> :global(svg){width:1.16rem}
  .playlistSearch .quickFilter:focus-within{outline:none}
  .playlistSearch .quickFilter:focus-within :global(svg),.jump:hover{color:var(--accent-ink)}
  .playlistSearch .quickFilter input{width:100%;scroll-margin-top:0;color:var(--text,#302923)}
  .playlistSearch .quickFilter input::placeholder{color:var(--muted);opacity:1}
  .playlistSearch kbd{white-space:nowrap;margin:0;pointer-events:none}
  .playlistSearch .quickFilter:focus-within kbd{visibility:hidden}
  .playlistSearch .bar :global(.trackSort){position:relative;margin-left:.55rem;border-color:transparent;border-radius:.85rem}
  .playlistSearch .bar :global(.trackSort)::before{content:'';position:absolute;left:-.55rem;height:1.6rem;width:1px;background:var(--rule)}
  .playlistSearch .bar :global(.trackSort:not(.sorted,:hover,:focus-within)),.playlistSearch .filterToggle:not(:hover,.applied,[aria-expanded=true]){background:none}
  .playlistSearch .filterToggle{border-color:transparent;border-radius:.85rem}
  .playlistSearch .jump{height:2.5rem;width:2.5rem;border-radius:50%;color:var(--muted)}
  .playlistSearch .jump:hover{background:var(--tint)}
  .playlistSearch .reset span{display:none}
  .playlistSearch .reset{padding:0;width:2.5rem}
  .playlistSearch p[role=status]{background:var(--card);padding:.8rem;border-radius:.8rem;margin-top:.5rem}
  @container(max-width:56rem){.playlistSearch .quickFilter kbd{display:none}.playlistSearch .filterToggle span{display:none}.playlistSearch .filterToggle{padding:0 .74rem}.playlistSearch .bar{gap:.3rem}}
  @container(max-width:43rem){.playlistSearch .bar{padding:.28rem .35rem .28rem .72rem}.playlistSearch .quickFilter{padding:0;gap:.42rem}.playlistSearch .quickFilter input::placeholder{text-overflow:ellipsis}}
  @container(max-width:35rem){.playlistSearch .quickFilter{flex-basis:100%}.playlistSearch .bar :global(.trackSort){margin-left:0}.playlistSearch .bar :global(.trackSort)::before{display:none}.playlistSearch small{margin-right:auto}}
</style>
