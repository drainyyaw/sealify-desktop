<script lang="ts">
  import { onDestroy, untrack } from 'svelte';
  import { cubicOut } from 'svelte/easing';
  import { prefersReducedMotion, Tween } from 'svelte/motion';
  import AudioLines from '@lucide/svelte/icons/audio-lines';
  import RotateCcw from '@lucide/svelte/icons/rotate-ccw';
  import Info from '@lucide/svelte/icons/info';
  import { frequencies, type Preferences } from './Preferences.svelte';
  import type { Session } from './Session.svelte';
  import { services } from './Catalog';
  let {player,preferences}:{player:Session;preferences:Preferences}=$props();
  const eq=$derived(preferences.value.equalizer);
  const flat=$derived(!eq.preamp && eq.bands.every(level=>level===0));
  const gain=(n:number)=>{
    const db=Math.round(n*10)/10;
    return (db>0?'+':'')+String(db).replace('.',',')+' дБ';
  };
  let drag=$state<{band:number;pointer:number;y:number;level:number;dbPerPixel:number;moved:boolean}>();
  const direct=$derived(drag?.moved ? drag.band : -1);
  const speed=$derived(preferences.ready && !prefersReducedMotion.current ? preferences.value.animationSpeed : 0);

  const levels=frequencies.map((_,i)=>new Tween(untrack(()=>eq.bands[i]),{easing:cubicOut}));
  $effect.pre(()=>{
    const targets=eq.bands,rate=speed,held=direct;
    untrack(()=>{
      for(const [i,level] of levels.entries()){
        const next=targets[i];
        if(!rate || i===held){
          void level.set(next,{duration:0});
        }else if(level.target!==next){
          const ms=Math.min(240,120+Math.abs(next-level.current)*12);
          void level.set(next,{duration:ms*100/rate});
        }
      }
    });
  });
  onDestroy(()=>{for(const level of levels)void level.set(level.target,{duration:0});});
  const shown=$derived(levels.map(level=>level.current));
  const changing=$derived(shown.map((value,i)=>!!speed && (i===direct || value!==eq.bands[i])));
  const line=$derived.by(()=>{
    const y=shown.map(n=>12-n);
    let curve=`M0 ${y[0]} H5`;
    for(let i=1;i<y.length;i++){
      const x=i*10;
      curve+=` C${x} ${y[i-1]} ${x} ${y[i]} ${x+5} ${y[i]}`;
    }
    return curve+' H100';
  });
  type PlotEvent=PointerEvent & {currentTarget:HTMLDivElement};
  function bandAt(x:number,box:DOMRect){
    return Math.max(0,Math.min(9,Math.floor((x-box.left)*10/box.width)));
  }
  function move(e:PlotEvent){
    if(!drag || drag.pointer!==e.pointerId || !e.currentTarget.hasPointerCapture(e.pointerId))return;
    const delta=(drag.y-e.clientY)*drag.dbPerPixel*(e.shiftKey ? .25 : 1);
    if(!delta)return;
    drag.moved=true;
    drag.y=e.clientY;
    drag.level=Math.max(-12,Math.min(12,drag.level+delta));
    preferences.adjust(drag.band,drag.level);
  }
  function start(e:PlotEvent){
    if(!preferences.ready || e.button!==0 || !e.isPrimary || drag)return;
    const box=e.currentTarget.getBoundingClientRect();
    const band=bandAt(e.clientX,box);
    const dbPerPixel=24/box.height;
    const point=e.target instanceof Element && e.target.classList.contains('point');
    const level=point?shown[band]:12-(e.clientY-box.top)*dbPerPixel;
    e.currentTarget.setPointerCapture(e.pointerId);
    drag={band,pointer:e.pointerId,y:e.clientY,level,dbPerPixel,moved:false};
    if(!point)preferences.adjust(band,level);
  }
  function finish(e:PlotEvent){
    if(drag?.pointer!==e.pointerId)return;
    drag=undefined;
    preferences.commit();
  }
  function reset(e:MouseEvent & {currentTarget:HTMLDivElement}){
    preferences.adjust(bandAt(e.clientX,e.currentTarget.getBoundingClientRect()),0,false);
  }
</script>

<section class={['equalizer','glassPanel',{bypass:!eq.enabled}]} aria-labelledby="equalizer-title">
  <div class="panelTitle">
    <h2 id="equalizer-title"><AudioLines />Эквалайзер</h2>
    <button class="reset" disabled={!preferences.ready || flat} aria-label="Сбросить эквалайзер" onclick={()=>preferences.reset()}><RotateCcw />Сбросить</button>
    <button role="switch" aria-label="Эквалайзер" aria-checked={eq.enabled} disabled={!preferences.ready} onclick={()=>preferences.toggle()}><i aria-hidden="true"></i></button>
  </div>
  <div class="console">
    <div class="sections" aria-hidden="true"><span>Низкие</span><span>Средние</span><span>Высокие</span></div>
    <div class="plot" aria-hidden="true" onpointerdown={start} onpointermove={move} onpointerup={finish} onpointercancel={finish} onlostpointercapture={finish} ondblclick={reset}>
      {#each [12,6,0,-6,-12] as level}
        <div class={['guideLine',{zero:level===0}]} style:top="{(12-level)*100/24}%"><span>{level>0?'+':''}{level}</span></div>
      {/each}
      <svg viewBox="0 0 100 24" preserveAspectRatio="none">
        <defs><linearGradient id="eq-fill" x1="0" y1="0" x2="0" y2="1">
          <stop stop-color="currentColor" stop-opacity=".43"/><stop offset="1" stop-color="currentColor" stop-opacity=".025"/>
        </linearGradient></defs>
        <path d={line+' V24 H0 Z'} fill="url(#eq-fill)" />
        <path d={line} fill="none" stroke="currentColor" vector-effect="non-scaling-stroke" stroke-width="2.5" />
      </svg>
      {#each shown as level,i}
        <div class={['point',{active:drag?.band===i,changing:changing[i]}]} style:left="{i*10+5}%" style:top="{(12-level)*100/24}%"></div>
      {/each}
    </div>
    <div class="bands" role="group" aria-label="Частоты">
      {#each frequencies as hz,i}
        <label>
          {hz<1000?hz:`${hz/1000}к`}<span class={{changing:changing[i]}}>{gain(shown[i])}</span>
          <input type="range" min="-12" max="12" step="0.1" value={eq.bands[i]} disabled={!preferences.ready}
            aria-label={hz<1000?`${hz} Гц`:`${hz/1000} кГц`} aria-valuetext={gain(eq.bands[i])}
            oninput={e=>preferences.adjust(i,e.currentTarget.valueAsNumber)} onchange={()=>preferences.commit()}
            ondblclick={()=>preferences.adjust(i,0,false)} />
        </label>
      {/each}
    </div>
  </div>
  <p role="status"><Info />
    {#if player.widgetId}Сейчас играет виджет {player.service?services[player.service.player.service]:'SoundCloud'}. Эквалайзер работает с файлами и MP3 в Sealify.
    {:else}Для точной настройки удерживайте Shift и тяните точку. Двойной щелчок вернёт 0 дБ.{/if}
  </p>
</section>
<style>
  .equalizer{padding:1.35rem var(--pad);--curve:var(--accent-ink)}
  .bypass{--curve:color-mix(in srgb,var(--accent-ink) 50%,var(--muted))}
  .reset{font-size:.9rem;border-radius:.83rem;border:1px solid var(--rule);height:2.45rem;padding:0 .9rem;gap:.44rem;font-weight:660}
  .reset:hover{background:var(--tint)}.reset :global(svg),p :global(svg){width:1.08rem;height:1.08rem}
  .console{padding:1.65rem .75rem 1.15rem 3.05rem}
  .sections{display:grid;grid-template-columns:3fr 4fr 3fr;gap:1.55rem;margin-bottom:1.5rem}
  .sections span{display:flex;align-items:center;gap:.75rem;color:var(--muted);text-transform:uppercase;letter-spacing:.08em;font-size:.76rem;font-weight:720}
  .sections span::before,.sections span::after{content:'';height:1px;background:var(--rule);flex:1}
  .plot{position:relative;height:clamp(120px,calc(66vh - 300px),360px);color:var(--curve);cursor:ns-resize;touch-action:none;background:linear-gradient(to right,transparent calc(50% - .5px),var(--rule) 50%,transparent calc(50% + .5px)) 0 0/10% 100%}
  .plot svg{position:absolute;inset:0;width:100%;height:100%;pointer-events:none;overflow:visible}
  .guideLine{position:absolute;width:100%;height:1px;background:color-mix(in srgb,var(--rule) 56%,transparent);pointer-events:none}
  .guideLine.zero{background:var(--rule)}.guideLine span{position:absolute;right:calc(100% + .65rem);translate:0 -50%;color:var(--muted);font-size:.82rem}
  .point{position:absolute;translate:-50% -50%;width:1.1rem;height:1.1rem;border:2px solid #fff7f1;border-radius:50%;background:var(--accent);box-shadow:0 0 0 4px #190d0877,0 0 0 9px var(--accent-faint);transition:scale var(--quick),box-shadow var(--smooth) var(--ease)}
  .point.changing{box-shadow:0 0 0 3px #190d0866,0 0 12px 6px color-mix(in srgb,var(--accent) 36%,transparent)}
  .point:hover,.point.active{scale:1.26}.bypass .point{background:var(--curve)}
  .bands{display:grid;grid-template-columns:repeat(10,minmax(0,1fr));margin-top:1rem}
  label{display:grid;position:relative;text-align:center;gap:.35rem;font-weight:760;font-variant-numeric:tabular-nums}
  label span{justify-self:center;font-size:.83rem;font-weight:650;color:var(--accent-ink);white-space:nowrap;border-radius:.4rem;transition:translate var(--quick) var(--ease),background-color var(--quick),box-shadow var(--quick)}
  label span.changing{translate:0 -1px;background:var(--accent-soft);box-shadow:0 0 0 3px var(--accent-soft)}
  input{position:absolute;inset:0;width:100%;height:100%;margin:0;opacity:0;pointer-events:none}
  label:has(:focus-visible){outline:2px solid var(--accent-ink);border-radius:8px}
  p{display:flex;gap:.55rem;align-items:center;border-top:1px solid var(--rule);padding-top:.9rem;color:var(--muted);font-size:.86rem}
  p :global(svg){color:var(--accent-ink)}
  @media(max-height:700px){.equalizer{padding-block:.9rem}.console{padding-block:1rem}.plot{height:clamp(98px,calc(60vh - 243px),180px)}}
  @media(max-width:780px){.console{padding-inline:2.2rem 0}.bands{font-size:.88rem}label span{font-size:.76rem}.sections{gap:.6rem}}
</style>
