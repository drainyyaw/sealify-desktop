<script lang="ts">
  import Bell from '@lucide/svelte/icons/bell';
  import RotateCcw from '@lucide/svelte/icons/rotate-ccw';
  import Monitor from '@lucide/svelte/icons/monitor';
  import Play from '@lucide/svelte/icons/play';
  import Move from '@lucide/svelte/icons/move';
  import MapPin from '@lucide/svelte/icons/map-pin';
  import ChevronRight from '@lucide/svelte/icons/chevron-right';
  import ChevronDown from '@lucide/svelte/icons/chevron-down';
  import Wind from '@lucide/svelte/icons/wind';
  import Layers from '@lucide/svelte/icons/layers';
  import PanelTop from '@lucide/svelte/icons/panel-top';
  import ArrowDownToLine from '@lucide/svelte/icons/arrow-down-to-line';
  import MoveHorizontal from '@lucide/svelte/icons/move-horizontal';
  import CircleOff from '@lucide/svelte/icons/circle-off';
  import X from '@lucide/svelte/icons/x';
  import { tick } from 'svelte';
  import { floatingPanel } from './FloatingPanel';
  import { prefersReducedMotion } from 'svelte/motion';
  import type { CoverAccent } from './Accent';
  import type { Preferences } from './Preferences.svelte';
  import type { Session } from './Session.svelte';
  import { modes, positions, designs, noticeScales, wavePositions, buttonPositions, transitions, waves, shakes, defaultNotice, pieceLabels, type Piece, type NoticeOptions, type NoticeLayout } from './Notice';
  import NoticeEditor from './NoticeEditor.svelte';
  import { moveSide, pieceOrder } from './NoticeLayout';
  import SettingStep from './SettingStep.svelte';
  let {player,preferences}:{player:Session;preferences:Preferences}=$props();
  const value=$derived(preferences.notice);
  const layout=$derived(value[value.look]);
  const reduced=$derived(prefersReducedMotion.current || !preferences.value.animationSpeed);
  const keys=<T extends object>(options:T)=>Object.keys(options) as (keyof T)[];
  const icons={mist:Wind,cascade:Layers,sleeve:PanelTop,top:ArrowDownToLine,side:MoveHorizontal,off:CircleOff};
  let phase=$state<'enter'|'exit'>('enter');
  let details:HTMLDialogElement;
  let piece=$state<Piece>();
  let panel:HTMLDivElement;
  let trigger:HTMLButtonElement|undefined;
  const position=floatingPanel(()=>trigger,'bottom',10);
  const colors:[CoverAccent|undefined,string][]=[[undefined,'Выкл.'],['palette','Из палитры'],['artwork','С обложки']];
  function dismiss(){
    if(panel?.matches(':popover-open'))panel.hidePopover();
  }
  async function configure(key:Piece,button:HTMLButtonElement){
    dismiss();
    trigger=button;
    piece=key;
    await tick();
    if(!button.isConnected || trigger!==button)return;
    panel.showPopover();
    panel.querySelector<HTMLElement>('select:enabled,button:enabled')?.focus({preventScroll:true});
  }
  function change(update:Partial<NoticeOptions>){
    preferences.setNotice(update);
    if(value.mode==='desktop')preferences.noticePreview++;
  }
  function arrange(next:NoticeLayout){change({[value.look]:next});}
  function setButtons(buttons:NoticeLayout['buttons']){
    const order=pieceOrder(layout);
    if(buttons!=='under'){
      order.splice(order.indexOf('keys'),1);
      order.splice(buttons==='right'?order.length:order.indexOf('text'),0,'keys');
    }
    arrange({...layout,buttons,order});
  }
</script>


{#snippet colorModes()}
  {#if preferences.materialActive}
    <button class="prefRow" role="switch" data-notice-material aria-checked={preferences.material.tintNotifications}
      onclick={()=>{
        preferences.setMaterial({tintNotifications:!preferences.material.tintNotifications});
        if(value.mode==='desktop')preferences.noticePreview++;
      }}>Цвета темы Material<i aria-hidden="true"></i></button>
  {/if}
  {#if !preferences.noticeMaterial}
    <div class="prefRow colorRow">Цвета обложки
      <div class="switches colors" role="group" aria-label="Цвета обложки в уведомлении">
        {#each colors as [id,label]}
          <button data-notice-accent={id??'off'} aria-pressed={value.coverAccent===id} onclick={()=>change({coverAccent:id})}>{label}</button>
        {/each}
      </div>
    </div>
  {/if}
{/snippet}

<div class="noticeSettings" inert={!preferences.ready}>
  <section class="glassPanel options" aria-label="Уведомление о треке">
    <div class="prefRow"><b><Bell />Показ</b>
      <div class="switches modesList" role="group" aria-label="Показ уведомления">
        {#each keys(modes) as mode}
          <button aria-pressed={value.mode===mode} data-mode={mode} onclick={()=>preferences.setNotice({mode})}>{modes[mode]}</button>
        {/each}
      </div>
    </div>
    <div class="prefRow">Вид карточки
      <div class="switches designs" role="group" aria-label="Дизайн уведомления">
        {#each keys(designs) as look}<button data-design={look} aria-pressed={value.look===look} onclick={()=>change({look})}>{designs[look]}</button>{/each}
      </div>
    </div>
    {@render colorModes()}
    <div class="prefRow">Размер
      <div class="switches scales" role="group" aria-label="Размер уведомления">
        {#each noticeScales as scale}<button data-notice-scale={scale} aria-pressed={value.scale===scale} onclick={()=>change({scale})}>{scale}%</button>{/each}
      </div>
    </div>
    <div class="prefRow animation">Анимация
      <div class="switches" role="group" aria-label="Этап анимации">
        <button data-phase="enter" aria-pressed={phase==='enter'} onclick={()=>phase='enter'}>Появление</button>
        <button data-phase="exit" aria-pressed={phase==='exit'} onclick={()=>phase='exit'}>Скрытие</button>
      </div>
    </div>
    <div class="motions" role="group" aria-label={phase==='enter'?'Появление':'Скрытие'}>
      {#each keys(transitions) as id}
        {const Icon=$derived(icons[id])}
        <button data-motion={id} aria-pressed={value[phase]===id} onclick={()=>change({[phase]:id})}><Icon />{transitions[id]}</button>
      {/each}
    </div>
    {#if reduced}<p>Анимации отключены {prefersReducedMotion.current?'в Windows':'в разделе «Кастомизация»'}.</p>{/if}
    <div class="below">
      <button class="details" onclick={()=>details.showModal()}>Все настройки элементов<ChevronRight /></button>
      <button class="icon" aria-label="Сбросить настройки уведомлений" title="Сбросить настройки уведомлений" onclick={()=>change(defaultNotice)}><RotateCcw /></button>
    </div>
  </section>
  <section class="glassPanel editor" aria-label="Предпросмотр уведомления">
    <div class="panelTitle"><h2><Monitor />Предпросмотр</h2>
      <button class="preview" disabled={value.mode==='off'} onclick={()=>preferences.noticePreview++}><Play />Показать пример</button>
    </div>
    <NoticeEditor {preferences} {player} change={arrange} {configure} />
    <div class="hint"><Move /><span>Перетащите элемент для предпросмотра. Правый клик — настройки.</span>
      <button class="icon" title="Сбросить раскладку: {designs[value.look]}" aria-label="Вернуть исходный порядок" onclick={()=>arrange(defaultNotice[value.look])}><RotateCcw /></button>
    </div>
    <label class="anchor"><MapPin />На рабочем столе
      <select aria-label="Положение на экране" value={value.position} onchange={e=>change({position:e.currentTarget.value as NoticeOptions['position']})}>
        {#each keys(positions) as pos}<option data-anchor={pos} value={pos}>{positions[pos]}</option>{/each}
      </select><ChevronDown />
    </label>
    {#if preferences.noticeError}<p role="alert">{preferences.noticeError}</p>{/if}
  </section>
  <dialog class="settingsDialog" bind:this={details} aria-labelledby="details-heading">
    <div class="dialogTitle"><h2 id="details-heading">Элементы уведомления</h2><button class="icon" aria-label="Закрыть" onclick={()=>details.close()}><X /></button></div>
    {#if !piece}{@render controls()}{/if}
  </dialog>
  <div bind:this={panel} {@attach position} class="piecePanel glassPopup" data-settings-piece={piece} role="dialog" tabindex="-1" aria-labelledby="piece-title" popover="auto"
    ontoggle={()=>{if(!panel.matches(':popover-open')){piece=undefined;trigger=undefined;}}}
    onkeydown={e=>{if(e.key==='Escape'){e.stopPropagation();e.preventDefault();dismiss();trigger?.focus({preventScroll:true});}}}>
    {#if piece}
      {const key=$derived(piece)}
      <div class="panelTitle"><h2 id="piece-title">{pieceLabels[key]}</h2><button class="icon" aria-label="Закрыть настройки элемента" onclick={dismiss}><X /></button></div>
      {@render controls(key)}
      <div class="nudge">
        {#each [-1,1] as direction}
          {const next=$derived(moveSide(layout,value.showWave,key,direction===-1?-1:1))}
          <button disabled={!next} onclick={()=>{if(next)arrange(next);}}>{direction===-1?'← Влево':'Вправо →'}</button>
        {/each}
      </div>
    {/if}
  </div>
</div>

{#snippet controls(key?:Piece)}
  {#if !key || key==='keys'}
    <label class="prefRow">Расположение кнопок
      <select data-position="buttons" value={layout.buttons} onchange={e=>setButtons(e.currentTarget.value as NoticeLayout['buttons'])}>
        {#each keys(buttonPositions) as pos}<option value={pos}>{buttonPositions[pos]}</option>{/each}
      </select>
    </label>
    <button class="prefRow" role="switch" data-large-keys aria-checked={!!value.largeKeys} onclick={()=>change({largeKeys:!value.largeKeys})}>Крупные значки<i aria-hidden="true"></i></button>
  {/if}
  {#if !key || key==='text'}
    <button class="prefRow" role="switch" data-artist aria-checked={!value.hideArtist} onclick={()=>change({hideArtist:!value.hideArtist})}>Исполнитель<i aria-hidden="true"></i></button>
    <button class="prefRow" role="switch" data-duration aria-checked={!value.hideTime} onclick={()=>change({hideTime:!value.hideTime})}>Длительность, если помещается<i aria-hidden="true"></i></button>
    <button class="prefRow" role="switch" data-marquee aria-checked={!value.staticTitle} onclick={()=>change({staticTitle:!value.staticTitle})}>Прокрутка названия<i aria-hidden="true"></i></button>
  {/if}
  {#if !key || key==='wave'}
    <button class="prefRow" role="switch" data-show-wave aria-checked={value.showWave} onclick={()=>{change({showWave:!value.showWave});if(key)dismiss();}}>Показывать волну<i aria-hidden="true"></i></button>
    <label class="prefRow">Расположение волны
      <select data-position="wave" value={layout.wave} disabled={!value.showWave} onchange={e=>arrange({...layout,wave:e.currentTarget.value as NoticeLayout['wave']})}>
        {#each keys(wavePositions) as pos}<option value={pos}>{wavePositions[pos]}</option>{/each}
      </select>
    </label>
    <label class="prefRow">Стиль волны
      <select data-choice="wave" value={value.wave} disabled={!value.showWave} onchange={e=>change({wave:e.currentTarget.value as NoticeOptions['wave']})}>
        {#each keys(waves) as id}<option value={id}>{waves[id]}</option>{/each}
      </select>
    </label>
    <div class="prefRow">Высота волны<SettingStep name="Высота волны" min={10} max={100} value={value.height} step={5} format={n=>`${n}%`} disabled={!value.showWave} change={height=>change({height})} /></div>
  {/if}
  {#if !key || key==='art'}
    {#if key}{@render colorModes()}{/if}
    <label class="prefRow">Тряска обложки
      <select data-choice="shake" value={value.shake} onchange={e=>change({shake:e.currentTarget.value as NoticeOptions['shake']})}>
        {#each keys(shakes) as id}<option value={id}>{shakes[id]}</option>{/each}
      </select>
    </label>
    <div class="prefRow">Сила тряски<SettingStep name="Сила тряски" max={150} value={value.strength} step={5} format={n=>`${n}%`} disabled={reduced || value.shake==='off'} change={strength=>change({strength})} /></div>
  {/if}
{/snippet}
<style>
  .noticeSettings{display:grid;grid-template-columns:minmax(0,.945fr) minmax(0,1.055fr);gap:1.2rem}
  section{padding:.45rem 1.36rem .55rem}.noticeSettings .options .prefRow{min-height:4.23rem;font-size:.96rem;flex-wrap:wrap;padding-block:.47rem}
  .prefRow b,.below,.hint,.anchor{display:flex;gap:.55rem;align-items:center}
  .prefRow b :global(svg),.hint :global(svg),.anchor :global(svg){width:1.15rem;color:var(--accent-ink)}
  .switches{display:flex;align-items:center;gap:.18rem;padding:.22rem;border-radius:99px;border:1px solid var(--rule);background:var(--tint)}
  .switches button{font-size:.91rem;font-weight:650;letter-spacing:-.015em;color:var(--muted);height:2rem;border-radius:99px;padding:0 .87rem}
  .modesList button,.colors button{font-size:.81rem;padding:0 .47rem}.scales button{padding-inline:.74rem}
  .colorRow{flex-wrap:wrap}.colors{margin-left:auto}
  .piecePanel[popover]{position:fixed;inset:auto;margin:0;width:min(24rem,94vw);max-height:var(--panel-height,calc(100dvh - 20px));overflow:auto;padding:.8rem 1.1rem 1rem;overscroll-behavior:contain}
  .piecePanel .panelTitle{padding-bottom:.5rem;border-bottom:1px solid var(--rule)}
  .piecePanel .prefRow{min-height:3rem;padding-block:.45rem}
  .piecePanel .colors{margin:0;width:100%}.piecePanel .colors button{flex:1}
  .nudge{display:flex;gap:.5rem;padding-top:.7rem;border-top:1px solid var(--rule)}
  .nudge button{flex:1;font-size:.9rem;font-weight:680;background:var(--accent-soft);color:var(--accent-ink);border-radius:1rem;padding:.43rem}
  .switches button[aria-pressed=true]{color:var(--accent-ink);background:var(--accent-soft);box-shadow:inset 0 0 0 1px var(--accent-soft)}
  .switches button:hover,.motions button:hover{background:var(--tint)}
  .noticeSettings .options .animation{font-size:1.1rem;font-weight:730}
  .motions{display:grid;grid-template-columns:repeat(3,minmax(0,1fr));gap:.42rem;margin-bottom:1.1rem}
  .motions button{border-bottom:1px solid var(--rule);min-height:2.85rem;font-size:.91rem;color:var(--muted);font-weight:640}
  .motions button[aria-pressed=true]{border-color:var(--accent-ink);color:var(--accent-ink)}
  .motions :global(svg),.below :global(svg),.preview :global(svg){width:1.08rem;height:1.08rem}
  .below,.anchor{border-top:1px solid var(--rule);min-height:3.48rem;font-size:.92rem}
  .details{color:var(--accent-ink);font-weight:700;gap:.44rem}.details :global(svg){width:.9rem}
  .below .icon,.hint .icon{margin-left:auto;width:2rem;height:2rem;color:var(--muted)}.hint .icon :global(svg){color:inherit;width:1rem}
  .editor{padding-top:1.05rem}.editor .panelTitle{margin-bottom:.8rem;flex-wrap:wrap}.editor .panelTitle h2{font-size:1.1rem}
  .preview{color:var(--accent-ink);background:var(--accent-soft);border-radius:99px;font-weight:665;font-size:.9rem;padding:.63rem 1rem;gap:.5rem}
  .preview:hover{background:var(--tint)}.hint{margin:0;font-size:.88rem;min-height:3.64rem;color:var(--muted)}
  .anchor select{cursor:pointer;font:inherit;color:var(--accent-ink);font-weight:680;margin-left:auto;appearance:none;text-align:right;background:none;border:0;padding:.62rem 1.35rem .62rem 0}
  .anchor :global(svg:last-child){width:1rem;pointer-events:none;margin-left:-1.7rem}
  p{color:var(--muted);font-size:.85rem}
  .noticeSettings .settingsDialog{width:min(520px,92vw)}.prefRow select{cursor:pointer;max-width:56%;border-radius:.74rem;color:inherit;background:var(--tint);border:1px solid var(--rule);font:inherit;padding:.45rem .63rem}
  @media(max-width:960px){section{padding-inline:.94rem}.switches button{padding-inline:.45rem}.motions button{font-size:.84rem;gap:.3rem}.preview{padding:.55rem .75rem}}
  @media(max-width:800px){.noticeSettings{grid-template-columns:minmax(0,1fr)}}
  @media(max-height:700px){.noticeSettings .options .prefRow{min-height:3.5rem}.motions button{min-height:2.35rem}.editor{padding-top:.8rem}.motions{margin-bottom:.72rem}.hint{min-height:3rem}}
</style>
