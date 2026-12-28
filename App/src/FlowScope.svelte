<script lang="ts">
  import ZoomIn from '@lucide/svelte/icons/zoom-in';
  import ZoomOut from '@lucide/svelte/icons/zoom-out';
  import { type Analysis, type Plan, seconds } from './Flow';
  import { gains, plot } from './FlowPlot';
  import { formatTime } from './Player';

  let {clips,plan,loading,cut,cue,setCut,setCue,setFade,dragging=$bindable(),progress}:{
    clips?:{left:Analysis;right:Analysis};plan?:Plan;loading:boolean;cut:number;cue:number;
    setCut:(ms:number)=>void;setCue:(ms:number)=>void;setFade:(first:boolean,ms:number)=>void;dragging:boolean;progress?:number;
  }=$props();
  let focus=$state(true);
  let hover=$state<number>();
  let lines=$state.raw<ReturnType<typeof plot>>();
  let drag=$state.raw<{id:number;first:boolean;from:number;span:number;x:number;ms:number;width:number}>();
  $effect(()=>{
    if (!clips) lines=undefined;
    else if (!loading && !dragging) lines=plot(clips.left,clips.right,plan,focus,drag);
  });
  const axis=$derived(lines?.axis);
  const cursor=$derived(axis && progress!==undefined ? axis.begin+(axis.end-axis.begin)*progress : hover);
  const time=$derived(axis && cursor!==undefined ? axis.from+axis.span*cursor/100 : undefined);
  const levels=$derived(plan && time!==undefined && !loading ? gains(time,plan.transition) : undefined);
  const bpm=(clip:Analysis)=>clip.period ? `${Math.round(60000/clip.period)} BPM` : 'Темп не определён';
  const stamp=(ms:number)=>`${formatTime(ms)},${Math.floor(ms%1000/100)}`;
  const tickText=(s:number)=>(s>0 ? '+' : '')+String(s).replace('.',',');
  const zoomText=$derived(focus?'Показать фрагменты целиком':'Приблизить переход');
  function point(e:PointerEvent & {currentTarget:HTMLDivElement}){
    const box=e.currentTarget.getBoundingClientRect();
    hover=Math.max(0,Math.min(100,(e.clientX-box.left)/box.width*100));
    if(drag && drag.id===e.pointerId){
      const ms=drag.ms+(e.clientX-drag.x)*drag.span/drag.width;
      setFade(drag.first,Math.min(ms,Math.floor((drag.from+drag.span)/100)*100));
    }
  }
  function startFade(e:PointerEvent & {currentTarget:HTMLElement},first:boolean){
    if(!axis || !e.isPrimary || e.button!==0 || loading || dragging || drag)return;
    const width=e.currentTarget.parentElement?.getBoundingClientRect().width;
    if(!width)return;
    e.preventDefault();
    e.currentTarget.focus({preventScroll:true});
    e.currentTarget.setPointerCapture(e.pointerId);
    drag={id:e.pointerId,first,x:e.clientX,ms:first?axis.out:axis.intro,width,from:axis.from,span:axis.span};
  }
  function endFade(e?:PointerEvent){
    if(drag && (!e || e.pointerId===drag.id)){
      drag=undefined;
      hover=undefined;
    }
  }
  function keyboard(e:KeyboardEvent,first:boolean,ms:number){
    const step=e.shiftKey ? 1000 : 100;
    const value=({ArrowLeft:ms-step,ArrowDown:ms-step,ArrowRight:ms+step,ArrowUp:ms+step,Home:500,End:12000} as Record<string,number>)[e.key];
    if(!Number.isFinite(value) || loading)return;
    e.preventDefault();e.stopPropagation();
    setFade(first,value);
  }
</script>

<svelte:window onblur={()=>{endFade();dragging=false;hover=undefined;}} />

{#snippet endpoint(first:boolean,position:number,ms:number)}
  {const text=$derived(first ? 'Затухание A на графике' : 'Нарастание B на графике')}
  <div class={['end',{out:first,in:!first,held:drag?.first===first}]} style:left="{position}%"
    title="{text} · {seconds(ms)} · Потяните по горизонтали" role="slider" tabindex="0"
    aria-label={text} aria-valuemin={Math.min(500,ms)} aria-valuemax="12000" aria-valuenow={ms} aria-valuetext={seconds(ms)}
    aria-disabled={loading} onkeydown={e=>keyboard(e,first,ms)} onpointerdown={e=>startFade(e,first)}
    onpointerup={endFade} onlostpointercapture={endFade} onpointercancel={endFade}></div>
{/snippet}

{#snippet strip(first:boolean,clip:Analysis,range:{offset:number;width:number},value:number)}
  {const position=$derived(Math.max(0,Math.min(100,(value-clip.offsetMs)/(clip.levels.length*10)*100)))}
  <div class={['strip',{first}]} style:left="{range.offset}%" style:width="{range.width}%">
    <input type="range" min={clip.offsetMs} max={clip.offsetMs+clip.levels.length*10} step="10" {value}
      aria-label={first ? 'Конец первого трека на волне' : 'Начало второго трека на волне'} aria-valuetext={stamp(value)}
      title={first ? 'Потяните по волне, чтобы выбрать конец A' : 'Потяните по волне, чтобы выбрать начало B'}
      onpointerdown={()=>dragging=true} onlostpointercapture={()=>dragging=false}
      oninput={e=>(first ? setCut : setCue)(e.currentTarget.valueAsNumber)} />
    <i class="marker" style:left="{position}%"></i>
  </div>
{/snippet}

<div class="waves" role="group" aria-label="Сведение дорожек" aria-busy={loading}>
  {#if clips && axis && lines}
    <div class="scope">
      <div class="legend">
        <span class="channel a">{bpm(clips.left)}{#if levels}<em>{Math.round(levels.a*100)}%</em>{/if}</span>
        <span class="duration" title="От начала сведения до завершения обеих кривых">
          {#if loading}{dragging ? `${stamp(cut)} → ${stamp(cue)}` : 'Обновляем…'}
          {:else if axis.duration}{progress!==undefined ? seconds(Math.round(axis.duration*progress/100)*100)+' / ' : 'Переход · '}{seconds(axis.duration)}
          {:else}Выберите точки{/if}
        </span>
        <span class="channel b">{#if levels}<em>{Math.round(levels.b*100)}%</em>{/if}{bpm(clips.right)}</span>
        <button class="zoom" title={zoomText} aria-label={zoomText} disabled={loading || !axis.duration} onclick={()=>{hover=undefined;focus=!focus;}}>
          {#if focus}<ZoomOut />{:else}<ZoomIn />{/if}
        </button>
      </div>
      <div class="chart" role="group" aria-label="Волны и кривые громкости A и B"
        onpointermove={point} onpointerleave={()=>hover=undefined} onpointercancel={()=>hover=undefined}
        onpointerup={e=>{if(e.pointerType==='touch')hover=undefined;}}>
        {#each axis.ticks as tick}
          <div class={['tick',{zero:tick.seconds===0}]} style:left="{tick.position}%" aria-hidden="true">
            {#if tick.position>2 && tick.position<98}<span>{tickText(tick.seconds)}</span>{/if}
          </div>
        {/each}
        <div class="lanes">
          {#if axis.duration}
            <div class="bounds" style:left="{axis.begin}%" style:width="{axis.end-axis.begin}%"></div>
          {/if}
          <svg viewBox="0 0 1000 200" preserveAspectRatio="none" fill="none" aria-hidden="true">
            <path class="baseline" d="M0 34H1000M0 166H1000"/>
            <path class="raw" d={lines.a} stroke="var(--deck-a)" />
            <path class="raw" d={lines.b} stroke="var(--deck-b)" />
            <path class="signal" d={lines.audibleA} stroke="var(--deck-a)" />
            <path class="signal" d={lines.audibleB} stroke="var(--deck-b)" />
            <path class="mix" d={lines.mix} stroke="currentColor"/>
            {#if axis.duration}
              <path class="curve out" d={lines.curveA} stroke="var(--deck-a)" vector-effect="non-scaling-stroke" />
              <path class="curve in" d={lines.curveB} stroke="var(--deck-b)" vector-effect="non-scaling-stroke" />
            {/if}
          </svg>
          {#if axis.duration}
            {@render endpoint(true,axis.outEnd,axis.out)}
            {@render endpoint(false,axis.inEnd,axis.intro)}
          {/if}
          {@render strip(true,clips.left,axis.a,cut)}
          {@render strip(false,clips.right,axis.b,cue)}
        </div>
        {#if cursor!==undefined && time!==undefined}
          <div class={['cursor',{guide:progress===undefined}]} style:left="{cursor}%"></div>
          {#if progress===undefined}<span class="readTime" style:left="clamp(2.7em,{cursor}%,100% - 2.7em)">{tickText(Math.round(time/100)/10)} с</span>{/if}
        {/if}
      </div>
    </div>
  {:else}
    <p role="status">{loading ? 'Анализируем фрагменты…' : 'Волны недоступны'}</p>
  {/if}
</div>

<style>
  .waves{display:grid;grid-template-columns:minmax(0,1fr);overflow:hidden;border:1px solid var(--rule);border-radius:var(--inside);
    background:var(--screen);height:clamp(196px,31vh,300px);padding:0 1em .75em}
  .scope{display:grid;grid-template-rows:3.2em minmax(0,1fr);font-size:.88em;font-weight:650;min-height:0}
  .legend,.channel{display:flex;align-items:center;gap:.6em}
  .legend{position:relative;gap:1em}
  .channel{font-weight:740;color:var(--deck-a)}.b{margin-left:auto;color:var(--deck-b)}
  em{font-style:normal;font-weight:700;color:var(--muted)}
  .duration{position:absolute;left:50%;translate:-50% 0;white-space:nowrap;font-weight:760}
  .zoom{width:2.28em;height:2.28em;border-radius:.62em;background:var(--tint);color:var(--muted)}
  .zoom:hover{background:var(--rule);color:var(--head)}.zoom :global(svg){width:1.32em;height:1.32em}
  .chart{position:relative;--ruler:1.8em;isolation:isolate}
  .lanes{position:absolute;inset:var(--ruler) 0 0;overflow:clip;border-radius:6px;
    background:linear-gradient(to bottom,color-mix(in srgb,var(--deck-a) 5%,transparent) 34%,transparent 34% 66%,color-mix(in srgb,var(--deck-b) 5%,transparent) 66%)}
  .tick{position:absolute;top:var(--ruler);bottom:0;border-left:1px solid var(--grid);pointer-events:none}
  .tick span,.readTime{position:absolute;translate:-50% 0;white-space:nowrap;font-size:.91em}
  .tick span{bottom:calc(100% + .32em);color:var(--muted)}
  .zero{border-color:var(--head)}.zero span{font-weight:800;color:var(--head)}
  .lanes svg{position:absolute;inset:0;width:100%;height:100%;stroke-linecap:round;pointer-events:none}
  .baseline{stroke:var(--rule);stroke-width:1}
  .signal,.raw,.mix{stroke-width:2.15}.raw{opacity:.19}.signal{opacity:.9}.mix{opacity:.22}
  .curve{stroke-width:2.4;stroke-linejoin:round}
  .bounds{position:absolute;inset-block:0;border-inline:1px dashed color-mix(in srgb,var(--head) 40%,transparent);
    background:linear-gradient(90deg,color-mix(in srgb,var(--deck-a) 11%,transparent),color-mix(in srgb,var(--deck-b) 11%,transparent))}
  .end{position:absolute;z-index:1;translate:-50% -50%;width:24px;height:min(22px,22%);display:grid;place-items:center;cursor:ew-resize;touch-action:none;outline:none}
  .end::after{content:'';width:.87em;height:.87em;border-radius:50%;background:currentColor;box-shadow:0 0 0 2px var(--screen)}
  .end:is(:hover,:focus-visible,.held)::after{scale:1.25;box-shadow:0 0 0 2px var(--screen),0 0 0 4px color-mix(in srgb,currentColor 48%,transparent)}
  .end.out{top:61.5%;color:var(--deck-a)}.end.in{top:38.5%;color:var(--deck-b)}
  .strip{--color:var(--deck-b);position:absolute;bottom:0;height:34%}
  .first{--color:var(--deck-a);top:0;bottom:auto}
  input{position:absolute;inset:0;appearance:none;opacity:0;width:100%;height:100%;margin:0;cursor:ew-resize;touch-action:none}
  input::-webkit-slider-thumb{appearance:none;width:1px;height:100%}
  .strip:has(:focus-visible){outline:2px solid var(--head);outline-offset:-2px}
  .marker{position:absolute;inset-block:0;width:2px;background:var(--color);pointer-events:none;translate:-50% 0}
  .marker::after{content:'';position:absolute;left:50%;bottom:0;width:12px;height:10px;translate:-50% 0;background:inherit;clip-path:polygon(0 100%,0 55%,50% 0,100% 55%,100% 100%)}
  .first .marker::after{bottom:auto;top:0;rotate:180deg}
  .cursor{position:absolute;inset-block:var(--ruler) 0;width:2px;background:var(--head);translate:-50% 0;box-shadow:0 0 0 1px var(--screen);pointer-events:none}
  .cursor::before{content:'';position:absolute;left:50%;translate:-50% -100%;border:5px solid transparent;border-top:7px solid var(--head);border-bottom:0}
  .guide{width:1px;opacity:.65;box-shadow:none}.guide::before{display:none}
  .readTime{top:0;color:var(--card);background:var(--head);padding:.05em .55em .15em;border-radius:.5em;pointer-events:none;min-width:4.8em;text-align:center}
  p{place-self:center;color:var(--muted)}
  @media(max-height:700px){.waves{height:clamp(144px,27vh,183px);padding-bottom:.5em}.scope{grid-template-rows:2.6em 1fr}.chart{--ruler:1.55em}}
  @media(max-height:575px){.waves{height:clamp(120px,23vh,132px);padding-bottom:.3em}.scope{grid-template-rows:2.35em 1fr}}
  @media(max-width:760px){.scope{font-size:.83em}.legend{gap:.5em}.channel{gap:.4em}}
  @media(forced-colors:active){.scope{--deck-a:Highlight;--deck-b:CanvasText;--head:Highlight}.curve.out{stroke-dasharray:4 3}.end,.marker,.cursor{forced-color-adjust:none}}
</style>
