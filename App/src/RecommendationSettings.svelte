<script lang="ts">
  import Sparkles from '@lucide/svelte/icons/sparkles';
  import Brain from '@lucide/svelte/icons/brain';
  import AudioLines from '@lucide/svelte/icons/audio-lines';
  import Music from '@lucide/svelte/icons/music';
  import Text from '@lucide/svelte/icons/text';
  import Globe from '@lucide/svelte/icons/globe';
  import SlidersHorizontal from '@lucide/svelte/icons/sliders-horizontal';
  import RotateCcw from '@lucide/svelte/icons/rotate-ccw';
  import DiscoveryMode from './DiscoveryMode.svelte';
  import type { Session } from './Session.svelte';
  import { weights, filters } from './RecommendationOptions';
  let {player}:{player:Session}=$props();
  const store=$derived(player.discoverySettings);
  const playlists=$derived(player.playlists);
  const tools=[
    {key:'learning',icon:Brain,label:'Учитывать мои реакции',hint:'Учитывать добавления в плейлист, лайки, повторы, дослушивания и быстрые пропуски. Оценки хранятся на этом компьютере.'},
    {key:'neural',icon:AudioLines,label:'Сравнение тембра',hint:'Искать похожее звучание в локальных и скачанных записях. Анализ выполняется на компьютере.'},
    {key:'harmony',icon:Music,label:'Тональность и гармония',hint:'Сравнивать ноты, бас и интервалы. Для уверенно определённых тональностей учитывать совместимость по кругу Camelot.'},
    {key:'lyrics',icon:Text,label:'Анализ текстов',hint:'для лишней дрочки лирикофилам'},
    {key:'onlineLyrics',icon:Globe,label:'Искать недостающие тексты в сети',hint:'Для публичных треков отправлять название и исполнителя в LRCLIB и поиск Genius. Для своих файлов используются только сохранённые тексты.'},
    {key:'custom',icon:SlidersHorizontal,label:'Тонкая настройка плейлистов',hint:'Установить общие веса и фильтры или изменить их для отдельного списка. При отключении действуют стандартные значения.'},
  ] as const;
  const labels:Record<keyof typeof weights,string>={sound:'Похожесть звучания',mood:'Совпадение настроения',genre:'Близость жанров',artist:'Влияние исполнителей',guests:'Фиты и продюсеры',text:'Сходство текстов',novelty:'Новые исполнители',popularity:'Популярность',experiment:'Музыкальные эксперименты'};
  const checks:Record<keyof typeof filters,string>={excludePlayed:'Исключать недавно прослушанное',excludeSaved:'Исключать уже добавленное',originals:'Предпочитать оригиналы',excludeReuploads:'Исключать перезаливы',underground:'Искать малоизвестных артистов',newOnly:'Только новые релизы'};
  const ranges=Object.keys(weights) as (keyof typeof weights)[];
  const toggles=Object.keys(filters) as (keyof typeof filters)[];
  let scope=$state('');
  let confirm=$state(false);
  const profile=$derived(store.profile(scope));
  const disabled=$derived(!store.enabled);
  const overrides=$derived(!!scope && !!store.lists[scope]);
  const entries=$derived.by(()=>{store.feedbackRevision;return store.memory.size;});
  let drag=$state<{id:keyof typeof weights;value:number}>();
  function change(id:keyof typeof weights,value:number){
    drag=undefined;
    if(profile[id]!==value)store.tune(scope,{[id]:value});
  }
</script>

<div class="recommendationSettings">
  <section class="glassPanel overview">
    <button class="switch master" role="switch" aria-label="Рекомендации треков" disabled={!store.ready} aria-checked={store.flags.enabled} onclick={()=>store.toggle('enabled')}>
      <Sparkles /><span>Рекомендации треков<small>Похожие песни в плейлистах, «Любимых» и встроенных подборках.</small></span><i aria-hidden="true"></i>
    </button>
    <div class="presets"><strong>Режим подбора</strong><DiscoveryMode {player} {disabled} /></div>
  </section>
  <section class="glassPanel">
    <h2>Как подбирать музыку</h2>
    {#each tools as tool (tool.key)}
      <button class={['switch',{sub:tool.key==='onlineLyrics'}]} role="switch" aria-label={tool.label} aria-checked={store.flags[tool.key]}
        disabled={disabled || (tool.key==='onlineLyrics' && !store.flags.lyrics)} onclick={()=>store.toggle(tool.key)}>
        <tool.icon /><span>{tool.label}<small>{tool.hint}</small>
          {#if tool.key==='lyrics'}<small>Сопоставлять темы по словам в русских и английских текстах: отношения, одиночество, ностальгия и другие.</small>{/if}
        </span><i aria-hidden="true"></i>
      </button>
      {#if tool.key==='learning' && entries}
        <div class="forget">
          {#if confirm}Стереть оценки и скрытые рекомендации?
            <button class="minor" onclick={()=>{store.clear();confirm=false;}}>Удалить оценки</button>
            <button class="minor" onclick={()=>confirm=false}>Отмена</button>
          {:else}<button class="minor" onclick={()=>confirm=true}><RotateCcw /> Сбросить оценки</button>{/if}
        </div>
      {/if}
      {#if tool.key==='harmony'}
        <div class="analysis">
          <label>Качество анализа звука
            <select aria-label="Качество анализа звука" value={store.quality}
              disabled={disabled || (!store.flags.neural && !store.flags.harmony)} onchange={e=>store.setQuality(e.currentTarget.value)}>
              <option value="fast">Быстрое</option>
              <option value="balanced">Сбалансированное</option>
              <option value="maximum">Максимальное</option>
            </select>
          </label>
          <p>Для сравнения тембра и гармонии в локальных и скачанных треках. Чем выше качество, тем дольше анализ. На воспроизведение не влияет.</p>
        </div>
      {/if}
    {/each}
  </section>
  {#if store.flags.custom}
    <section class="glassPanel tuning">
      <div class="top"><h2>Веса и фильтры</h2>
        <button class="minor" disabled={disabled || !!scope&&!overrides} onclick={()=>store.reset(scope)}><RotateCcw />{scope?'Вернуть общие':'Сбросить'}</button>
      </div>
      <label class="scope">Применить к
        <select aria-label="Плейлист для настройки" bind:value={scope} {disabled} onchange={()=>drag=undefined}>
          <option value="">Все плейлисты</option><option value="system:favorites">Любимые</option>
          {#each playlists.shelves.data.personal as list}<option value={list.key}>{list.title}</option>{/each}
          {#each playlists.lists as list}<option value={list.url}>{list.title}</option>{/each}
        </select>
      </label>
      <p>{scope ? 'Неизменённые параметры наследуются из общих настроек.' : 'Каждый ползунок задаёт силу одного признака. Сумма может превышать 100%.'}</p>
      <div class="sliders">
        {#each ranges as id}
          {const value=$derived(drag?.id===id?drag.value:profile[id])}
          <label>
            <span>{labels[id]}<b>{value}%</b></span>
            <input type="range" min="0" max="100" step="1" {value} aria-label={labels[id]} aria-valuetext="{value}%" class="settingRange" style:--fill="{value}%"
              disabled={disabled || id==='text'&&!store.flags.lyrics} oninput={e=>drag={id,value:e.currentTarget.valueAsNumber}}
              onchange={e=>change(id,e.currentTarget.valueAsNumber)} onblur={()=>{if(drag?.id===id)change(id,drag.value);}} />
          </label>
        {/each}
      </div>
      <div class="filters">
        {#each toggles as id}
          <button class="switch" role="switch" {disabled} aria-label={checks[id]} aria-checked={profile[id]} onclick={()=>store.tune(scope,{[id]:!profile[id]})}>
            <span>{checks[id]}
              {#if id==='excludePlayed'}<small>По сохранённой истории</small>
              {:else if id==='excludeSaved'}<small>Медиатека, любимые и импортированные списки</small>
              {:else if id==='excludeReuploads'}<small>Скрывать треки SoundCloud, где исполнитель до тире отличается от имени загрузившего.</small>
              {:else if id==='underground'}<small>По числу прослушиваний трека</small>
              {:else if id==='newOnly'}<small>Последние 90 дней. Без известной даты песня не попадёт в выдачу.</small>{/if}
            </span><i aria-hidden="true"></i>
          </button>
        {/each}
      </div>
    </section>
  {/if}
</div>

<style>
  .recommendationSettings{display:grid;gap:var(--gap);min-width:0;grid-template-columns:minmax(0,1fr)}
  section{min-width:0;padding:1.1rem clamp(16px,2vw,32px)}
  h2,.master span{font-size:1.25rem;font-weight:780;letter-spacing:-.03em;color:var(--ink)}
  h2{margin:0 0 .55rem}.master{border:0!important;padding-top:0!important}
  .switch{display:flex;align-items:center;justify-content:flex-start;gap:1rem;width:100%;border-top:1px solid var(--rule);padding:1rem 0;text-align:left;white-space:normal;font-weight:690;line-height:1.4}
  .switch:enabled:active{transform:none}.switch:enabled:hover,.minor:enabled:hover,.switch :global(svg),b{color:var(--accent-ink)}
  .switch :global(svg){width:1.4rem;height:1.4rem;flex:none}.switch small,p,.forget{display:block;color:var(--muted);font-size:.88rem;line-height:1.5;letter-spacing:normal;font-weight:520;margin:.16rem 0 0}
  .switch.sub{padding-left:2.4rem}.switch:last-child{padding-bottom:.3rem}
  .presets,.top,.scope,.forget,.sliders span{display:flex;align-items:center;justify-content:space-between;gap:.8rem}
  .presets{border-top:1px solid var(--rule);padding-top:1rem;flex-wrap:wrap}.top h2{margin:0}.forget{justify-content:flex-start;flex-wrap:wrap;padding:0 0 1rem 2.4rem}.minor{color:var(--accent-ink)}
  .scope{justify-content:flex-start;font-weight:650;margin:1.2rem 0 .6rem}select{background:var(--card);color:var(--ink);font:inherit;border:1px solid var(--rule);border-radius:.9rem;padding:.65rem 1rem;max-width:70%;text-overflow:ellipsis;min-width:0}
  .analysis{padding:0 0 1rem 2.4rem}.analysis label{display:flex;align-items:center;justify-content:space-between;flex-wrap:wrap;gap:.6rem;font-weight:650}.analysis select{max-width:100%}
  .sliders,.filters{display:grid;grid-template-columns:repeat(2,minmax(0,1fr));column-gap:2.5rem}.sliders{row-gap:.8rem;padding:1.3rem 0}.sliders span{font-size:.94rem;font-weight:660}.sliders b{font-variant-numeric:tabular-nums}.sliders label:has(:disabled){opacity:.5}
  @media(max-width:850px){.sliders,.filters{column-gap:1.4rem}.switch{gap:.7rem}.switch.sub{padding-left:1.8rem}.sliders span{font-size:.89rem}}
  @media(max-width:740px){.filters{grid-template-columns:1fr}.sliders span{align-items:start}.sliders label{display:flex;flex-direction:column;justify-content:space-between}}
</style>
