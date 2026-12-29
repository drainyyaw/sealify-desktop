<script lang="ts">
  import { untrack } from 'svelte';
  import { Tween } from 'svelte/motion';
  import { quadOut } from 'svelte/easing';
  import { accentPalette, coverAccent, defaultAccent, interpolateAccent, themeDuration, type Shade } from './Accent';
  import { coverTheme, sampleCover } from './CoverColors';
  import { themeTween } from './Theme.svelte';
  import { innerHeight, innerWidth } from 'svelte/reactivity/window';
  import Pause from '@lucide/svelte/icons/pause';
  import Play from '@lucide/svelte/icons/play';
  import SkipBack from '@lucide/svelte/icons/skip-back';
  import SkipForward from '@lucide/svelte/icons/skip-forward';
  import X from '@lucide/svelte/icons/x';
  import { trackImage } from './Artwork';
  import { arrangement } from './NoticeLayout';
  import { formatTime } from './Player';
  import { artistLabel } from './UploadCredit';
  import { choreography, noticeSize, visualize, type NoticeData, type NoticeClock, type NoticeAction } from './Notice';

  let {data,clock,action,sample=false}: {
    data:NoticeData;clock:NoticeClock;action?:(type:NoticeAction)=>void;sample?:boolean;
  }=$props();
  const look=$derived(data.options.look);
  const displayScale=$derived(sample ? undefined : Math.min(data.options.scale/100,
    (innerWidth.current ?? 306)/(noticeSize[0]+20),(innerHeight.current ?? 78)/(noticeSize[1]+20)));
  const layout=$derived(data.options[look]);
  const serial=$derived(data.serial);
  const speed=$derived(data.speed);
  const material=$derived(data.material);
  const sync=$derived(material ? undefined : data.options.coverAccent);
  const boxes=$derived(arrangement(data.options));
  const showTime=$derived(!data.options.hideTime && data.duration>0 && layout.buttons!=='under' && boxes.text.w>=100);
  const showArtist=$derived(!data.options.hideArtist && !!data.artist);
  const place=({x,y,w,h}:typeof boxes.art)=>`left:${x}px;top:${y}px;width:${w}px;height:${h}px`;
  const pinned=$derived(data.options.mode==='always' && !data.demo);
  const wide=$derived(layout.wave==='top' || layout.wave==='bottom');
  let card:HTMLElement;
  let face:HTMLDivElement;
  let sleeve:HTMLDivElement;
  let canvas=$state<HTMLCanvasElement>();
  let picture=$state<HTMLImageElement>();
  let demoShades=$state.raw<Shade[]>([]);
  const demoArt=$derived(data.demo && (sync || material) ? data.artwork : undefined);
  $effect(()=>{
    const img=picture;
    if(!demoArt || !img){demoShades=[];return;}
    const controller=new AbortController();
    void img.decode().then(()=>sampleCover(img,img.currentSrc,controller.signal)).then(shades=>{
      if(!controller.signal.aborted)demoShades=shades;
    }).catch(()=>{if(!controller.signal.aborted)demoShades=[];});
    return ()=>controller.abort();
  });
  const target=$derived(sync && data.demo ? coverAccent(demoShades,sync,data.manual??defaultAccent)??data.color : data.color);
  const tint=new Tween<string>(untrack(()=>target),{easing:quadOut,interpolate:interpolateAccent});
  $effect(()=>{void tint.set(target,{duration:sync && speed ? 60000/speed : 0});});
  const theme=themeTween(()=>data.demo && material
    ? coverTheme(demoShades)?.(data.tone==='dark',material.saturation,material.backgroundStrength)
    : data.palette,()=>data.manual??defaultAccent,()=>data.tone==='dark',()=>material ? themeDuration(material,speed) : 0);
  const palette=$derived(material ? theme.current : undefined);
  const color=$derived(palette?.base ?? (sync?accentPalette(tint.current,data.tone==='dark'||look==='poster').base:data.color));
  let title:HTMLSpanElement;
  let timer:HTMLDivElement;
  let closing=$state(false);
  let lastId:string|undefined;
  let motions:Animation[]=[];
  let countdown:Animation|undefined;
  let marquee:Animation|undefined;
  let generation=0;
  function reset() {
    generation++;
    for (const animation of motions) animation.cancel();
    motions=[];
    countdown?.cancel();countdown=undefined;
    marquee?.cancel();marquee=undefined;
  }
  function hover() {
    if(!countdown) return;
    if((card.matches(':hover') && matchMedia('(hover:hover)').matches) || card.querySelector(':focus-visible')) countdown.pause();
    else if(countdown.playState==='paused') countdown.play();
  }
  async function transition(exit:boolean) {
    if(exit && closing) return;
    reset();
    const token=generation;
    closing=exit;
    const swap=!exit && !data.preview && !!lastId && lastId!==data.id;
    lastId=data.id;
    motions=choreography(face,exit ? data.options.exit : data.options.enter,data.speed,exit,swap);
    await Promise.all(motions.map(a=>a.finished.catch(()=>{})));
    if (token!==generation) return;
    if (exit) {action?.('closed');return;}
    for (const animation of motions) animation.cancel();
    motions=[];
    const extra=title.offsetWidth-title.parentElement!.clientWidth;
    if (extra>1 && data.speed && !data.options.staticTitle) {
      marquee=title.animate([{translate:'0 0'},{translate:'0 0',offset:.15},
        {translate:`-${extra}px 0`,offset:.85},{translate:`-${extra}px 0`}],
        {duration:3600,iterations:Infinity,direction:'alternate',easing:'ease-in-out'});
    }
    if (pinned) return;
    countdown=timer.animate({scale:['1 1','0 1']},{duration:4200,fill:'both'});
    countdown.onfinish=()=>{if(token===generation)void transition(true);};
    hover();
  }
  $effect(()=>{
    if (sample) return;
    void serial;
    void speed;
    untrack(()=>void transition(false));
    return reset;
  });
  $effect(()=>{
    if(sample || !speed || !clock.playing)void color;
    return visualize(data.options.showWave?canvas:undefined,sleeve,data,clock,sample);
  });
  export function dismiss() {if (!sample) void transition(true);}
</script>

<aside bind:this={card} class={['trackNotice',{sample,desktop:!sample,closing,pinned,still:!data.speed || sample,paused:!clock.playing}]}
  data-look={look} data-tone={data.tone} data-wave={data.options.showWave?layout.wave:'off'} data-buttons={layout.buttons} aria-label="Сейчас играет" aria-hidden={sample}
  data-cover-accent={material?'material':sync??'off'} style:width="{noticeSize[0]}px" style:height="{noticeSize[1]}px" style:--color={color} style:scale={displayScale}
  style:--surface={palette?.card} style:--label={palette?.muted} style:--tone={palette?.ink} style:color={palette?.text}
  style:--poster={palette?.poster} style:--poster-ink={palette?.posterInk}
  onpointerenter={hover} onpointerleave={hover} onfocusin={hover} onfocusout={()=>queueMicrotask(hover)}>
  <div class="face" bind:this={face}>
    {#if look==='poster'}
      {#key data.artwork ?? data.id}<img class="backdrop" alt="" referrerpolicy="no-referrer" {...trackImage(data.id,data.artwork,'player',data.fallbackArtwork)} />{/key}
    {/if}
    <div class="jacket" data-notice-piece="art" aria-hidden="true" style:left="{boxes.art.x}px" style:top="{boxes.art.y}px" style:--disc="{boxes.art.w-44}px">
      {#if look==='vinyl'}<div class="grooves"></div>{/if}
      <div class="cover" bind:this={sleeve}>
        {#key data.artwork ?? data.id}<img bind:this={picture} alt="" referrerpolicy="no-referrer" {...trackImage(data.id,data.artwork,'player',data.fallbackArtwork)} />{/key}
      </div>
    </div>
    <div class={['info',{solo:!showArtist && !showTime,staticTitle:data.options.staticTitle}]} data-notice-piece="text" style={place(boxes.text)} role="status" aria-atomic="true" title="{data.title} · {data.artist}">
      <div class="trackTitle"><span bind:this={title}>{data.title}</span></div>
      {#if showArtist || showTime}<div class="by">{#if showArtist}<span>{artistLabel(data.artist)}</span>{/if}{#if showTime}<time>{formatTime(data.duration)}</time>{/if}</div>{/if}
    </div>
    <div class="controls">
      {#if data.options.showWave}
        <canvas data-notice-piece="wave" bind:this={canvas} style={place(boxes.wave)} width={wide?600:layout.wave==='cover'||layout.wave==='inline'?120:240} height={wide?32:60} aria-hidden="true"></canvas>
      {/if}
      <div class={['keys',{large:data.options.largeKeys}]} data-notice-piece="keys" style={place(boxes.keys)}>
        {#if sample}
          <span><SkipBack /></span><span><Pause /></span><span><SkipForward /></span>
        {:else}
          <button aria-label="Предыдущий трек в уведомлении" title="Предыдущий трек" onclick={()=>action?.('prev')}><SkipBack /></button>
          <button aria-label={clock.playing?'Пауза в уведомлении':'Продолжить в уведомлении'} title={clock.playing?'Пауза':'Продолжить'} onclick={()=>action?.('toggle')}>
            {#if clock.playing}<Pause />{:else}<Play />{/if}
          </button>
          <button aria-label="Следующий трек в уведомлении" title="Следующий трек" onclick={()=>action?.('next')}><SkipForward /></button>
        {/if}
      </div>
    </div>
    <div class="countdown" bind:this={timer}></div>
  </div>
  {#if !sample}
    <button class="dismiss" aria-label="Закрыть уведомление" title="Закрыть уведомление" onclick={dismiss}><X /></button>
  {/if}
</aside>

<style>
  .trackNotice{position:fixed;top:10px;right:10px;--surface:#fffaf6f7;--edge:#6c423824;--label:#685f62;--tone:color-mix(in srgb,var(--color) 56%,#271e1c);color:#282224;font:470 14px Manrope,'Segoe UI',sans-serif;letter-spacing:0;text-align:left}
  .desktop{inset:50% auto auto 50%;translate:-50% -50%}
  .sample{position:relative;inset:auto;pointer-events:none}
  [data-tone=dark]{--surface:#15191ff5;--edge:#ffffff28;--label:#bec3c9;--tone:color-mix(in srgb,var(--color) 76%,white);color:#faf8f4}
  .face{position:absolute;inset:0;border-radius:14px;overflow:hidden;isolation:isolate;background:var(--surface);box-shadow:inset 0 0 0 1px var(--edge),0 4px 10px #06101d20,0 1px 3px #06101d12}
  .face::before{content:'';position:absolute;inset:0;z-index:-1;background:radial-gradient(ellipse 55% 165% at 1% 70%,color-mix(in srgb,var(--color) 30%,transparent),transparent 80%)}
  .trackNotice:not([data-cover-accent=off]) .face{background-color:color-mix(in srgb,var(--color) 15%,var(--surface))}
  .sample :is(.jacket,.info,.keys,canvas){transition:left var(--quick) var(--ease),top var(--quick) var(--ease),width var(--quick) var(--ease),height var(--quick) var(--ease)}
  .jacket{position:absolute;width:44px;height:44px;z-index:1}
  .jacket .grooves{translate:var(--disc) 0}
  .grooves,.cover{position:absolute;inset:0}
  .cover{overflow:hidden;border-radius:7px;box-shadow:0 1px 4px #0004}
  .cover img{width:100%;height:100%}
  .cover::after{content:'';position:absolute;inset:0;border-radius:inherit;box-shadow:inset 0 0 0 1px #ffffff1f}
  .grooves{inset:1px;translate:22px 0;border-radius:50%;background:repeating-radial-gradient(closest-side,transparent 0 1px,#fff2 1.2px,transparent 1.7px),conic-gradient(#101010,#514b49 12%,#111 20%,#1b1818 38%,#4f4948 42%,#101010 53%,#333 78%,#101010);box-shadow:inset 0 0 0 1px #ffffff43,inset 0 0 0 2px #111,1px 2px 3px #0004}
  .grooves::before{content:'';position:absolute;inset:31%;background:radial-gradient(circle,#151515 0 10%,transparent 12%),conic-gradient(#fff3 0 20%,transparent 21% 66%,#0003 67% 84%,transparent 85%),var(--color);border-radius:50%;box-shadow:0 0 0 1px #080808;animation:turn calc(4s / var(--motion-speed)) linear infinite}
  @keyframes turn{to{transform:rotate(360deg)}}
  .paused .grooves::before,.still .grooves::before{animation-play-state:paused}
  .info{position:absolute;line-height:1.32;white-space:nowrap}
  .trackTitle,.by span{overflow:hidden;text-overflow:ellipsis;min-width:0}
  .trackTitle{font-size:15px;letter-spacing:-.018em;font-weight:560}
  .trackTitle span{display:inline-block}.still .trackTitle span,.staticTitle .trackTitle span{display:inline}
  .info.solo{display:grid;align-items:center}.info.solo .trackTitle{max-width:100%}
  .by{display:flex;align-items:center;gap:4px;color:var(--label);font-size:12px;font-weight:430;margin-top:2px}
  .by time{display:flex;font-size:11px;align-items:center;gap:4px;font-variant-numeric:tabular-nums}
  .by span+time::before{content:'';width:2px;height:2px;border-radius:50%;background:currentColor}
  .controls{display:contents}
  canvas{position:absolute;color:var(--tone)}
  .keys{display:flex;align-items:center;position:absolute;justify-content:space-between}
  .keys>*{width:26px;height:25px;border-radius:7px;display:grid;place-items:center}
  .keys :global(svg){width:13px;height:13px;fill:currentColor;stroke-width:1.9}
  .keys.large :global(svg){width:17px;height:17px}
  .keys button:hover{background:color-mix(in srgb,currentColor 12%,transparent)}
  .dismiss{position:absolute;right:-8px;top:-8px;opacity:0;background:var(--surface);box-shadow:inset 0 0 0 1px var(--edge);border-radius:50%;width:21px;height:21px;transition:opacity var(--quick)}
  .dismiss :global(svg){width:13px;height:13px}
  .trackNotice:is(:hover,:focus-within) .dismiss{opacity:1}
  .closing{pointer-events:none}.closing .dismiss{display:none}
  @media(hover:none){.dismiss{opacity:1}}
  .countdown{position:absolute;bottom:0;left:14px;right:14px;height:1px;background:var(--tone);transform-origin:left;opacity:.6}
  .sample .countdown,.still .countdown,.closing .countdown,.pinned .countdown{display:none}
  [data-look=poster] .face{--tone:color-mix(in srgb,var(--color) 32%,white);--label:#fffd;color:white;background:#1f1a1c;border-radius:10px}
  .backdrop{position:absolute;inset:-8px;width:calc(100% + 16px);height:calc(100% + 16px);z-index:-2;filter:blur(5px) saturate(170%)}
  [data-look=poster] .face::before{background:linear-gradient(95deg,#100f1766,#120d1594 45%,#120d15c9)}
  [data-look=poster]:not([data-cover-accent=off]) .face::before{background:linear-gradient(95deg,color-mix(in srgb,var(--color) 32%,#100f17ad),#120d15cb)}
  .trackNotice[data-cover-accent=material] .face{background-color:var(--surface)}
  [data-cover-accent=material] .keys{color:var(--tone)}
  [data-cover-accent=material][data-look=poster] .face{--tone:var(--poster-ink);background-color:var(--poster)}
  [data-cover-accent=material][data-look=poster] .face::before{background:linear-gradient(95deg,color-mix(in srgb,var(--poster) 74%,transparent),color-mix(in srgb,var(--poster) 90%,transparent))}
  [data-look=poster] .jacket{width:58px;height:58px}
  [data-look=poster] .cover{border-radius:0;box-shadow:5px 0 12px #0002}
  [data-look=poster] .trackTitle{font-weight:625;letter-spacing:-.025em}
  [data-wave=cover] canvas{z-index:2;color:white;padding:2px 3px;background:#14111b99;border-radius:5px}
  [data-buttons=under] .info{display:flex;align-items:baseline;gap:5px;min-width:0}
  [data-buttons=under] .trackTitle{font-size:14px;max-width:63%}
  [data-buttons=under] .by{min-width:0;margin:0}
  [data-buttons=under] .by::before{content:'·'}
  @media(forced-colors:active){.face{border:1px solid CanvasText}}
</style>
