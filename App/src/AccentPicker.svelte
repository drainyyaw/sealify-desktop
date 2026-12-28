<script lang="ts">
  import { onDestroy } from 'svelte';
  import Check from '@lucide/svelte/icons/check';
  import Pipette from '@lucide/svelte/icons/pipette';
  import X from '@lucide/svelte/icons/x';
  import { accentHex, accentHSV, accents, validAccent } from './Accent';
  import type { Preferences } from './Preferences.svelte';

  let {preferences}:{preferences:Preferences}=$props();
  let dialog:HTMLDialogElement;
  let hexInput:HTMLInputElement;
  let original=$state('');
  let hex=$state('');
  let hsv=$state({hue:0,saturation:0,brightness:1});
  const chosen=$derived(!accents.some(([,color])=>color===preferences.accent));
  const color=$derived(accentHex(hsv.hue,hsv.saturation,hsv.brightness));
  const normalized=$derived('#'+hex.trim().replace(/^#/,'').toLowerCase());
  const valid=$derived(validAccent(normalized));
  const EyeDropper=(window as Window & {EyeDropper?:new()=>{open:(options:{signal:AbortSignal})=>Promise<{sRGBHex:string}>}}).EyeDropper;
  let sampling:AbortController|undefined;

  function preview(){
    hex=color;
    preferences.previewAccent=color;
  }
  function enter(value:string){
    hex=value;
    if(valid){
      hsv=accentHSV(normalized,hsv.hue);
      preferences.previewAccent=normalized;
    }
  }
  function open(){
    original=preferences.accent;
    enter(original);
    dialog.showModal();
    hexInput.select();
  }
  function clear(){
    sampling?.abort();
    preferences.previewAccent=undefined;
  }
  onDestroy(clear);
  function save(){
    if(!valid)return;
    preferences.setAccent(normalized);
    dialog.close();
  }
  async function sample(){
    if(!EyeDropper)return;
    const job=sampling=new AbortController();
    try{
      const result=await new EyeDropper().open({signal:job.signal});
      if(!job.signal.aborted && dialog.open)enter(result.sRGBHex);
    }catch{}
  }
  const clamp=(v:number)=>Math.min(1,Math.max(0,v));
  type Point=PointerEvent & {currentTarget:HTMLDivElement};
  function move(e:Point){
    if(!e.currentTarget.hasPointerCapture(e.pointerId))return;
    const box=e.currentTarget.getBoundingClientRect();
    hsv.saturation=clamp((e.clientX-box.left)/box.width);
    hsv.brightness=clamp(1-(e.clientY-box.top)/box.height);
    preview();
  }
  function start(e:Point){
    if(!e.isPrimary||e.button!==0)return;
    e.currentTarget.setPointerCapture(e.pointerId);
    move(e);
  }
  function adjust(e:KeyboardEvent){
    const delta=e.shiftKey ? .1 : .01;
    if(e.key==='ArrowLeft'||e.key==='ArrowRight')hsv.saturation=clamp(hsv.saturation+(e.key==='ArrowLeft'?-delta:delta));
    else if(e.key==='ArrowDown'||e.key==='ArrowUp')hsv.brightness=clamp(hsv.brightness+(e.key==='ArrowDown'?-delta:delta));
    else return;
    e.preventDefault();preview();
  }
</script>

<button class={['custom',{chosen}]} aria-label="Свой акцентный цвет" aria-haspopup="dialog" disabled={!preferences.ready}
  title="Свой цвет · {preferences.accent.toUpperCase()}" style:--swatch={preferences.accent} onclick={open}></button>
<dialog class="accentPicker settingsDialog" aria-labelledby="picker-title" bind:this={dialog} onclose={clear}>
  <form onsubmit={e=>{e.preventDefault();save();}}>
    <div class="dialogTitle">
      <h2 id="picker-title">Свой цвет</h2>
      <button type="button" class="icon" aria-label="Отмена" title="Отмена · Esc" onclick={()=>dialog.close()}><X /></button>
    </div>
    <div class="field" style:--hue={hsv.hue} role="slider" tabindex="0" aria-label="Насыщенность и яркость"
      aria-valuenow={Math.round(hsv.saturation*100)} aria-valuetext="Насыщенность {Math.round(hsv.saturation*100)}%, яркость {Math.round(hsv.brightness*100)}%"
      title="Влево и вправо — насыщенность, вверх и вниз — яркость" onkeydown={adjust} onpointerdown={start} onpointermove={move}>
      <span style:left="{hsv.saturation*100}%" style:top="{(1-hsv.brightness)*100}%" style:background={color}></span>
    </div>
    <input class="hue" aria-label="Оттенок" aria-valuetext="{Math.round(hsv.hue)}°" type="range" min="0" max="360" step="1" value={hsv.hue}
      oninput={e=>{hsv.hue=e.currentTarget.valueAsNumber;preview();}} />
    <div class="codes">
      <button class="sample" type="button" title="Вернуть исходный цвет" aria-label="Вернуть исходный цвет" onclick={()=>enter(original)}
        style:background="linear-gradient(90deg,{original} 50%,{color} 50%)"></button>
      <label class={['hex',{invalid:!valid}]}>HEX
        <input type="text" aria-label="Цвет HEX" aria-invalid={!valid} autocomplete="off" spellcheck="false" maxlength="7" placeholder="#RRGGBB"
          bind:this={hexInput} value={hex} oninput={e=>enter(e.currentTarget.value)} />
      </label>
      {#if EyeDropper}<button type="button" class="icon pipette" title="Взять цвет с экрана" aria-label="Взять цвет с экрана" onclick={sample}><Pipette /></button>{/if}
    </div>
    <div class="buttons">
      <button type="button" class="minor" onclick={()=>dialog.close()}>Отмена</button>
      <button class="apply" disabled={!valid}><Check />Применить</button>
    </div>
  </form>
</dialog>

<style>
  .custom{width:1.72rem;height:1.72rem;border-radius:50%;border:2px solid transparent;background:conic-gradient(#ff645a,#ffd169,#4bd4a3,#5cbcff,#9066ff,#fc6db7,#ff645a) padding-box}
  .custom::before{content:'';width:62%;height:62%;border-radius:50%;background:var(--card)}
  .custom.chosen::before{background:var(--swatch);box-shadow:0 0 0 1px var(--card)}
  .custom.chosen,.custom:hover{outline:1.5px solid var(--accent-ink)}
  dialog.accentPicker.settingsDialog{width:min(24rem,94vw);padding:1.25rem 1.4rem 1.35rem;border-radius:1.65rem;background:var(--floating-surface,var(--card));font-size:1rem}
  .dialogTitle button,.pipette,.sample{width:2.6rem;height:2.6rem;flex:none;border-radius:50%;background:var(--tint);color:var(--muted)}
  .icon:hover{color:var(--accent-ink);background:var(--accent-soft)}
  .field{height:clamp(8rem,27vh,12.6rem);margin:.2rem;position:relative;touch-action:none;cursor:crosshair;border-radius:1.08rem;
    background:linear-gradient(transparent,#000),linear-gradient(90deg,#fff,transparent),hsl(var(--hue) 100% 50%);box-shadow:inset 0 0 0 1px var(--rule)}
  .field span,.hue::-webkit-slider-thumb{width:1.24rem;height:1.24rem;border-radius:50%;box-shadow:0 1px 5px #0007,inset 0 0 1px #000a;border:2.5px solid white}
  .field span{position:absolute;translate:-50% -50%;pointer-events:none}
  .hue{appearance:none;display:block;width:100%;height:1.8rem;margin:1rem 0;cursor:pointer;touch-action:none}
  .hue::-webkit-slider-runnable-track{height:.8rem;border-radius:1rem;background:linear-gradient(90deg,#f00,#ff0,#0f0,#0ff,#00f,#f0f,#f00)}
  .hue::-webkit-slider-thumb{appearance:none;margin-top:-.22rem;background:transparent}
  .field:focus-visible,.hue:focus-visible{outline:2px solid var(--accent-ink);outline-offset:4px}
  .codes,.hex,.buttons{display:flex;align-items:center;gap:.7rem}
  .sample{box-shadow:inset 0 0 0 1px var(--rule)}
  .hex{flex:1;min-width:0;padding:.66rem .85rem;color:var(--muted);background:var(--tint);font-size:.86rem;border-radius:.95rem;border:1px solid var(--rule)}
  .hex:focus-within{border-color:var(--accent-ink)}.hex.invalid{border-color:#df6a65}
  .accentPicker.settingsDialog .hex input[type=text]{width:100%;color:var(--ink);background:none;box-shadow:none;font-weight:740;font-size:1rem;letter-spacing:.04em;text-transform:uppercase;user-select:text}
  .buttons{margin-top:1.2rem;justify-content:space-between}.minor{padding:.72rem}
  .apply{padding:.75rem 1.3rem;border-radius:2rem;background:var(--accent);color:var(--on-accent,white);font-weight:750}
  .apply :global(svg){width:1.14rem;stroke-width:2.5}
</style>
