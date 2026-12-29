<script lang="ts">
  import Layers from '@lucide/svelte/icons/layers';
  import SlidersHorizontal from '@lucide/svelte/icons/sliders-horizontal';
  import Play from '@lucide/svelte/icons/play';
  import CircleCheck from '@lucide/svelte/icons/circle-check';
  import RotateCcw from '@lucide/svelte/icons/rotate-ccw';
  import Check from '@lucide/svelte/icons/check';
  import Palette from '@lucide/svelte/icons/palette';
  import { prefersReducedMotion } from 'svelte/motion';
  import { defaultGlass, uiScales, type Preferences } from './Preferences.svelte';
  import type { Session } from './Session.svelte';
  import LogoSettings from './LogoSettings.svelte';
  import { logoSrc } from './LogoImages';
  import { trackImage } from './Artwork';
  import { demoCard } from './NoticeDemo';
  import SettingStep from './SettingStep.svelte';
  import AccentPicker from './AccentPicker.svelte';
  import { wallpaper } from './Wallpaper';
  import { accents, coverAccentModes, defaultAccent } from './Accent';

  let {preferences,player}:{preferences:Preferences;player:Session}=$props();
  const glass=$derived(preferences.glass);
  const song=$derived(player.current ?? demoCard(0,'vinyl',glass.tone));
  const controls=[
    {key:'transparency',title:'Прозрачность',max:60,unit:'%'},
    {key:'blur',title:'Размытие фона',max:36,unit:' пкс'},
    {key:'shine',title:'Блики',max:100,unit:'%'},
    {key:'radius',title:'Углы окна',max:28,unit:' пкс'},
  ] as const;
  const presets=[
    {name:'Графит',values:{transparency:5,blur:4,shine:10,radius:14}},
    {name:'Дымка',values:{transparency:32,blur:20,shine:48,radius:22}},
    {name:'Кристалл',values:{transparency:60,blur:36,shine:100,radius:28}},
  ];
  const tones=[{key:'milk',label:'Молочный'},{key:'dark',label:'Тёмная'}] as const;
  const hints={palette:'Ближайший к обложке цвет из пяти готовых.',artwork:'Оттенок обложки, ближайший к выбранному акценту.',
    material:'Палитра меняется вместе с обложкой. Если цвета не найдены, останется базовый акцент.'};
  const material=$derived(preferences.material);
  const ranges=[
    {key:'saturation',title:'Насыщенность',max:150,step:5,unit:'%'},
    {key:'backgroundStrength',title:'Интенсивность фона',max:100,step:5,unit:'%'},
    {key:'transitionMs',title:'Длительность перехода',max:2000,step:100,unit:' мс'},
  ] as const;
  const tints=[['tintGlass','Тонировать стекло'],['tintNotifications','Цвета в уведомлениях'],['tintWaveform','Цвета на волне трека']] as const;
  const reduced=$derived(preferences.reduced);
  const changed=$derived(controls.some(({key})=>glass[key]!==defaultGlass[key]));
  const percent=(n:number)=>`${n}%`;
</script>

{#snippet toggle()}
  <button class="glassSwitch" role="switch" aria-label="Liquid Glass" aria-checked={glass.enabled && !reduced}
    disabled={!preferences.ready || reduced} onclick={()=>preferences.setGlass({enabled:!glass.enabled})}><i aria-hidden="true"></i></button>
{/snippet}
<div class="appearance">
  <section class="glassSettings glassPanel" aria-label="Оформление окна">
    <div class="panelTitle">
      <h2><Layers />Liquid Glass</h2>
      <button class="fine" popovertarget="glass-preview" popovertargetaction="show">Точная настройка <SlidersHorizontal /></button>
      {@render toggle()}
    </div>
    <div class="materials" role="group" aria-label="Материал стекла" {@attach wallpaper}>
      {#each presets as preset,i}
        {const selected=$derived(glass.enabled && !reduced && controls.every(({key})=>glass[key]===preset.values[key]))}
        <button class="material" data-preset={i} aria-label={preset.name} aria-pressed={selected} disabled={!preferences.ready || reduced}
          onclick={()=>preferences.setGlass({...preset.values,enabled:true})}>
          <span class="landscape" aria-hidden="true">
            <canvas></canvas>
            <span class="window">
              <span><img src={logoSrc(preferences.value.logos.taskbar)} alt="" />sealify</span>
              <span><img referrerpolicy="no-referrer" {...trackImage(song.id,song.artwork,'thumb')} alt="" /><b>{song.title}</b><Play /></span>
            </span>
          </span>
          <span class="captionText">{preset.name}<small>{preset.values.transparency}% · {preset.values.blur} пкс</small>{#if selected}<CircleCheck />{/if}</span>
        </button>
      {/each}
    </div>
    {#if reduced}<p role="status">Windows ограничивает эффекты прозрачности.</p>{/if}
    {#if preferences.frameError}<p role="alert">{preferences.frameError}</p>{/if}
  </section>
  <section class="glassPanel column scaleSetting" aria-label="Интерфейс">
    <div class="prefRow"><span>Тема окна</span>
      <div class="tones" role="group" aria-label="Тема окна">
        {#each tones as {key,label}}
          <button data-tone={key} aria-pressed={glass.tone===key} disabled={!preferences.ready}
            onclick={()=>preferences.setGlass({tone:key})}>{label}</button>
        {/each}
      </div>
    </div>
    <div class="prefRow">Масштаб интерфейса
      <SettingStep id="ui-scale" name="Масштаб интерфейса" min={uiScales[0]} max={uiScales.at(-1)!} step={5} value={preferences.uiScale}
        disabled={!preferences.ready} format={percent} change={n=>preferences.setUiScale(n)} />
    </div>
    <button class="prefRow" id="cover-background" role="switch" aria-checked={glass.coverBackground && !reduced} disabled={!preferences.ready || reduced}
      onclick={()=>preferences.setGlass({coverBackground:!glass.coverBackground})}>Фон в цветах обложки<i aria-hidden="true"></i></button>
    {#if glass.coverBackground}
      <div class="prefRow adaptive">
        <span id="cover-accent-title">Акцент по обложке</span>
        <div class="accentModes" role="group" aria-labelledby="cover-accent-title" aria-describedby={glass.coverAccent?'cover-accent-hint':undefined}>
          {#each coverAccentModes as [mode,label]}
            <button data-accent-mode={mode??'off'} aria-pressed={glass.coverAccent===mode} disabled={!preferences.ready || reduced}
              onclick={()=>preferences.setGlass({coverAccent:mode})}>{label}</button>
          {/each}
        </div>
        {#if glass.coverAccent}
          <small id="cover-accent-hint">{hints[glass.coverAccent]}</small>
        {/if}
      </div>
    {/if}
    <div class="prefRow accentRow"><span>{glass.coverBackground && glass.coverAccent?'Базовый акцент':'Акцентный цвет'}</span>
      <div class="swatches" role="group" aria-label="Акцентный цвет">
        {#each accents as [label,color]}
          <button class="swatch" title={color===defaultAccent?'Оранжевый по умолчанию':label} aria-label={label} aria-pressed={preferences.accent===color}
            disabled={!preferences.ready} style:--swatch={color} onclick={()=>preferences.setAccent(color)}>
            {#if preferences.accent===color}<Check aria-hidden="true" />{/if}
          </button>
        {/each}
        <AccentPicker {preferences} />
      </div>
    </div>
    {#if preferences.scaleError}<p role="alert">{preferences.scaleError}</p>
    {:else if preferences.appliedScale<preferences.uiScale}<p role="status">Сейчас {preferences.appliedScale}%. Увеличьте окно для {preferences.uiScale}%.</p>{/if}
  </section>
  {#if glass.coverBackground && glass.coverAccent==='material'}
    <section class="glassPanel column materialOptions" aria-labelledby="material-title">
      <div class="panelTitle">
        <h2 id="material-title"><Palette />Динамическая тема Material</h2>
        <button class="icon" aria-label="Сбросить настройки Material" disabled={!preferences.ready || reduced}
          onclick={()=>preferences.setGlass({material:undefined})}><RotateCcw /></button>
      </div>
      <div class="materialControls">
        <div class="materialRanges">
          {#each ranges as {key,title,max,step,unit}}
            {const value=$derived(material[key])}
            <label><span>{title}</span><strong>{value}{unit}</strong>
              <input class="settingRange" type="range" min="0" {max} {step} {value} data-material-setting={key} aria-label={title} aria-valuetext="{value}{unit}"
                style:--fill="{value/max*100}%" disabled={!preferences.ready || reduced || (key==='transitionMs' && (prefersReducedMotion.current || !preferences.value.animationSpeed))}
                oninput={e=>preferences.setMaterial({[key]:e.currentTarget.valueAsNumber},true)} onchange={()=>preferences.commit()} />
            </label>
          {/each}
        </div>
        <div>
          {#each tints as [key,title]}
            <button class="prefRow" role="switch" data-material-setting={key} aria-checked={material[key]} disabled={!preferences.ready || reduced}
              onclick={()=>preferences.setMaterial({[key]:!material[key]})}>{title}<i aria-hidden="true"></i></button>
          {/each}
        </div>
      </div>
      {#if preferences.palette}
        <div class="tonesPreview" aria-hidden="true">
          {#each [preferences.palette.base,preferences.palette.secondary,preferences.palette.rest,preferences.palette.glass,preferences.palette.card] as color}
            <i style:background={color}></i>
          {/each}
        </div>
      {:else}<p>Включите трек с цветной обложкой, чтобы увидеть палитру.</p>{/if}
    </section>
  {/if}
  <section class="glassPanel column motionSettings" aria-label="Движение и текст">
    <div class="prefRow"><span>Скорость анимаций</span>
      <SettingStep id="animation-speed" name="Скорость анимаций" max={200} step={25} value={preferences.value.animationSpeed} disabled={!preferences.ready}
        format={n=>n?`${(n/100).toLocaleString('ru-RU')}×`:'Выкл.'} change={n=>preferences.setAnimationSpeed(n)} />
    </div>
    <div class="prefRow">Движение обложки и диска
      <SettingStep id="sleeve-intensity" name="Движение обложки и диска" max={100} step={5} value={preferences.value.sleeveIntensity} disabled={!preferences.ready}
        format={percent} change={n=>preferences.setSleeveIntensity(n)} />
    </div>
    <button class="prefRow" id="lyrics-sync" role="switch" disabled={!preferences.ready} aria-checked={!preferences.value.disableLyricsSync}
      onclick={()=>preferences.toggleLyricsSync()}>Текст по строкам<i aria-hidden="true"></i></button>
    {#if preferences.value.screamer!==undefined}
      <button class="prefRow screamerSetting" role="switch" title="G (П) — показать скример" aria-checked={preferences.value.screamer}
        onclick={()=>preferences.setScreamer(!preferences.value.screamer)}>Скример со звуком<i aria-hidden="true"></i></button>
    {/if}
    {#if prefersReducedMotion.current}<p>Анимации отключены в Windows.</p>{/if}
  </section>
  <LogoSettings {preferences} />
  <div id="glass-preview" class="glassPanel" popover="auto" aria-label="Точная настройка стекла">
    <div class="panelTitle">
      <h2><SlidersHorizontal />Точная настройка стекла</h2>
      <button class="icon" aria-label="Сбросить оформление" title="Сбросить четыре параметра стекла" disabled={!changed || !preferences.ready}
        onclick={()=>preferences.setGlass({transparency:defaultGlass.transparency,blur:defaultGlass.blur,shine:defaultGlass.shine,radius:defaultGlass.radius})}><RotateCcw /></button>
      {@render toggle()}
    </div>
    <div class="controls">
      {#each controls as {key,title,max,unit}}
        {const value=$derived(glass[key])}
        <label><span>{title}</span><strong>{value}{unit}</strong>
          <input class="settingRange" type="range" min="0" {max} step="1" {value} data-glass-setting={key} aria-label={title} aria-valuetext="{value}{unit}"
            style:--fill="{value/max*100}%" disabled={!preferences.ready || (key!=='radius' && (!glass.enabled || reduced))}
            oninput={e=>preferences.setGlass({[key]:e.currentTarget.valueAsNumber},true)} onchange={()=>preferences.commit()} />
        </label>
      {/each}
    </div>
    {#if reduced}<p>Windows ограничивает эффекты прозрачности.</p>
    {:else if !glass.enabled}<p>Включите Liquid Glass, чтобы настроить эффекты.</p>
    {:else if !glass.transparency}<p>Увеличьте прозрачность, чтобы увидеть размытие.</p>{/if}
    {#if preferences.error || preferences.frameError}<p role="alert">{preferences.error || preferences.frameError}</p>{/if}
    <button class="done" popovertarget="glass-preview" popovertargetaction="hide"><Check />Готово</button>
  </div>
</div>

<style>
  .appearance{display:grid;grid-template-columns:minmax(0,1.02fr) minmax(0,1.04fr) minmax(0,.94fr);gap:var(--gap)}
  .glassSettings{grid-column:1/-1;padding:.88rem 1.45rem}
  .fine,.done{gap:.45rem;font-size:.9rem;font-weight:690;color:var(--accent-ink);border-radius:.8rem;padding:.38rem .18rem}
  .fine:hover{text-decoration:underline}.fine :global(svg),.done :global(svg){width:1.03rem;height:1.03rem}
  .materials{display:grid;grid-template-columns:repeat(3,minmax(0,1fr));gap:.88rem;margin-top:.9rem}
  .material{display:block;text-align:left;border-radius:1.08rem;overflow:hidden;border:1px solid var(--rule);background:var(--tint);width:100%}
  .material:hover{border-color:var(--accent-ink)}.material[aria-pressed=true]{background:var(--accent-soft);border-color:var(--accent)}
  .landscape{position:relative;display:grid;place-items:center;overflow:hidden;height:clamp(92px,13vh,157px);background:url('./Assets/SettingsWinter.webp') center 47%/cover}
  .landscape canvas{position:absolute;inset:0;width:100%;height:100%;object-fit:cover;opacity:0;pointer-events:none;transition:opacity var(--smooth)}
  .materials:global([data-wallpaper]) canvas{opacity:1}
  .window{position:relative;display:grid;grid-template-columns:minmax(0,1fr);align-content:space-between;width:74%;height:80%;padding:.75rem .9rem;color:white;text-shadow:0 1px 3px #0009;background:#171719d6;border:1px solid #ffffff24;border-radius:.53rem;box-shadow:0 4px 12px #0003}
  [data-preset='1'] .window{background:#30303884;backdrop-filter:blur(5px);border-color:#ffffff66;border-radius:.9rem}
  [data-preset='2'] .window{background:linear-gradient(127deg,#fff4,transparent),#191a203d;backdrop-filter:blur(12px);border-color:#ffe2d0b8;border-radius:1.4rem}
  .window span{display:flex;align-items:center;gap:.5rem;font-size:.88rem;font-weight:790;min-width:0}
  .window b{font-size:.8rem;white-space:nowrap;text-overflow:ellipsis;overflow:hidden;flex:1}
  .window img{width:1.3rem;aspect-ratio:1;border-radius:23%}.window span+span img{width:1.87rem}
  .window :global(svg){width:.74rem;fill:currentColor}
  .captionText{display:grid;align-items:center;grid-template-columns:1fr auto;gap:.25rem;padding:.8rem 1rem;font-weight:735;letter-spacing:-.02em}
  .captionText small{grid-column:1;font-size:.8rem;font-weight:550;color:var(--muted)}
  .captionText :global(svg){grid-column:2;grid-row:1/3;color:var(--accent-ink);width:1.25rem}
  .column{padding:.72rem clamp(12px,1.65vw,27px)}
  .accentRow{flex-wrap:wrap;padding-block:.36rem}
  .scaleSetting .prefRow.adaptive{flex-direction:column;align-items:stretch;padding-block:.72rem;gap:.6rem}
  .adaptive span{display:flex;align-items:center;gap:.5rem}
  .adaptive span::before{content:'';width:.77rem;aspect-ratio:1;border-radius:50%;background:var(--accent);box-shadow:0 0 0 3px var(--accent-soft)}
  .adaptive small{font-weight:520;color:var(--muted);line-height:1.4;font-size:.83rem}
  .accentModes{display:grid;grid-template-columns:.7fr 1.12fr 1.12fr;width:100%;padding:3px;gap:2px;border-radius:2rem;border:1px solid var(--rule);background:var(--tint)}
  .accentModes button{padding:.46rem .18rem;font-size:.9em;border-radius:2rem;white-space:normal}
  .accentModes button:hover{color:var(--accent-ink)}
  .accentModes [aria-pressed=true]{color:var(--accent-ink);background:var(--card);box-shadow:0 1px 4px #0002}
  .materialOptions{grid-column:span 2;display:grid;align-content:center;gap:1.1rem;padding-block:1.24rem}
  .materialOptions+.motionSettings{grid-column:span 2}
  .materialControls{display:grid;grid-template-columns:1fr 1fr;gap:2.3rem;align-items:center}
  .materialRanges{display:grid;gap:.64rem;font-size:.92rem}
  .tonesPreview{display:flex;height:1.45rem;overflow:hidden;border-radius:1rem;border:1px solid var(--rule)}
  .tonesPreview i{flex:1}
  .swatches{display:flex;align-items:center;gap:.2rem}
  .swatch{position:relative;width:1.72rem;height:1.72rem;border-radius:50%;background:var(--swatch);border:2px solid transparent;background-clip:padding-box;cursor:pointer}
  .swatch:hover{scale:1.1}
  .swatch[aria-pressed=true]{outline:1.5px solid var(--accent-ink)}
  .swatch :global(svg){color:white;stroke-width:3;width:.93rem;height:.93rem;filter:drop-shadow(0 1px 1px #0004)}
  .tones{display:flex;flex:none;gap:2px;padding:3px;background:var(--tint);border:1px solid var(--rule);border-radius:2rem}
  .tones button{border-radius:2rem;height:1.73rem;padding:0 .42rem;font-size:.83em;font-weight:655;gap:.34rem}
  .tones button::before{content:'';width:.69rem;aspect-ratio:1;border-radius:50%;background:#f3e1ce;box-shadow:inset 0 0 0 1px #51332340}
  .tones [data-tone=dark]::before{background:#1d1d1d;box-shadow:inset 0 0 0 1px #ffffff38}
  .tones button[aria-pressed=true]{background:var(--tint);color:var(--accent-ink);box-shadow:0 1px 4px #0002}
  .tones button:hover{color:var(--accent-ink)}
  #glass-preview{position:fixed;inset:auto 0 clamp(24px,6vh,70px);margin:auto;width:min(660px,93vw);max-height:83vh;padding:1.45rem 1.75rem 1.25rem;color:var(--ink);background:var(--floating-surface,var(--card));box-shadow:0 14px 60px #0003}
  #glass-preview::backdrop{background:transparent}
  .controls{display:grid;grid-template-columns:repeat(2,minmax(0,1fr));gap:1.2rem 2.2rem;margin:1.5rem 0 1rem}
  .controls label,.materialRanges label{display:grid;grid-template-columns:1fr auto;align-items:center;gap:.4rem;font-weight:650}
  label:has(:disabled){opacity:.5}strong{font-size:.94em;color:var(--accent-ink);font-variant-numeric:tabular-nums}input{grid-column:1/-1}
  .done{display:flex;margin-left:auto;padding:.65rem 1.1rem;background:var(--accent-soft)}.done:hover{background:var(--tint)}
  p{font-size:.86rem;margin:.35rem 0;color:var(--muted)}
  @media(max-width:1000px){.appearance{grid-template-columns:repeat(2,minmax(0,1fr))}.landscape .window{width:88%}.materialOptions{grid-column:auto}.materialOptions+.motionSettings{grid-column:1/-1}.materialControls{grid-template-columns:1fr;gap:.4rem}}
  @media(max-width:660px){.appearance,.controls{grid-template-columns:1fr}.landscape .window{padding:.6rem}.captionText{padding:.6rem}.materials{gap:.45rem}.glassSettings{padding:.8rem}}
  @media(max-height:700px){.glassSettings{padding-block:.65rem}.materials{margin-top:.5rem}.landscape{height:82px}.window{padding:.52rem .7rem}.captionText{padding-block:.5rem}}
</style>
