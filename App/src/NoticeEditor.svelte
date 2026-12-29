<script lang="ts">
  import NoticeCard from './NoticeCard.svelte';
  import { prefersReducedMotion } from 'svelte/motion';
  import { demoCard, demoWave } from './NoticeDemo';
  import { noticeSize, pieceLabels, type Piece, type NoticeLayout } from './Notice';
  import { arrangement, dropDestination, movePiece, moveSide, pieceOrder, type Destination } from './NoticeLayout';
  import type { Preferences } from './Preferences.svelte';
  import type { Session } from './Session.svelte';
  import { logoSrc } from './LogoImages';
  import Search from '@lucide/svelte/icons/search';
  import FolderOpen from '@lucide/svelte/icons/folder-open';

  let {player,preferences,change,configure}:{player:Session;preferences:Preferences;change:(layout:NoticeLayout)=>void;
    configure:(key:Piece,button:HTMLButtonElement)=>void}=$props();
  const options=$derived(preferences.notice);
  const layout=$derived(options[options.look]);
  let drag=$state<{key:Piece;id:number;x:number;y:number;dest?:Destination;moving?:boolean}>();
  const candidate=$derived(drag?.dest ? movePiece(layout,drag.key,drag.dest) : undefined);
  const previewOptions=$derived(candidate?{...options,[options.look]:candidate}:options);
  const boxes=$derived(arrangement(previewOptions));
  const visible=$derived(pieceOrder(layout).filter(k=>k!=='wave'||options.showWave));
  const data=$derived.by(()=>{
    const card=demoCard(0,options.look,preferences.value.glass.tone);
    const song=player.current;
    const color=(song && preferences.noticeColor(song.id))??preferences.value.accent??(song?'#ff7549':card.color);
    return {...card,options:previewOptions,color,manual:preferences.accent,speed:prefersReducedMotion.current?0:preferences.value.animationSpeed,
      material:preferences.noticeMaterial,palette:song && preferences.noticePalette(song.id),
      fallbackArtwork:song?.embeddedArtwork!==song?.artwork ? song?.embeddedArtwork : undefined,
      ...(song?{id:song.id,artwork:song.artwork,title:song.title,artist:song.artist,duration:player.duration,demo:false}:{})};
  });
  let preview:HTMLDivElement;
  let width=$state(0);
  const zoom=$derived(Math.min(options.scale/95,Math.max(.5,(width-26)/noticeSize[0])));
  let handle:HTMLButtonElement|undefined;
  function cancel(){
    const id=drag?.id;
    drag=undefined;
    if(id!==undefined && handle?.hasPointerCapture(id))handle.releasePointerCapture(id);
    handle=undefined;
  }
  function start(e:PointerEvent & {currentTarget:HTMLButtonElement},key:Piece){
    if(!e.isPrimary || e.button!==0 || drag)return;
    e.preventDefault();
    e.currentTarget.focus({preventScroll:true});
    handle=e.currentTarget;
    handle.setPointerCapture(e.pointerId);
    drag={key,id:e.pointerId,x:e.clientX,y:e.clientY};
  }
  function move(e:PointerEvent){
    if(!drag || drag.id!==e.pointerId || (!drag.moving && Math.hypot(e.clientX-drag.x,e.clientY-drag.y)<4))return;
    drag.moving=true;
    const r=preview.getBoundingClientRect();
    drag.dest=dropDestination(options,drag.key,(e.clientX-r.left)*noticeSize[0]/r.width,(e.clientY-r.top)*noticeSize[1]/r.height);
  }
  function finish(e:PointerEvent){
    if(!drag || drag.id!==e.pointerId)return;
    if(e.type==='pointerup')move(e);
    const next=candidate;
    const tap=!drag.moving && e.pointerType==='touch';
    const {key}=drag,button=handle;
    cancel();
    if(e.type!=='pointerup')return;
    if(next)change(next);
    else if(tap && button)configure(key,button);
  }
  function keyboard(e:KeyboardEvent & {currentTarget:HTMLButtonElement},key:Piece){
    if(e.key==='ContextMenu'||(e.shiftKey && e.key==='F10')){
      e.preventDefault();e.stopPropagation();cancel();configure(key,e.currentTarget);return;
    }
    if(!e.key.startsWith('Arrow') || e.altKey)return;
    e.preventDefault();e.stopPropagation();
    if(drag)return;
    let next:NoticeLayout|undefined;
    if(e.key==='ArrowUp'||e.key==='ArrowDown'){
      if(key==='keys')next=movePiece(layout,key,e.key==='ArrowUp'?'row':'under');
      if(key==='wave')next=movePiece(layout,key,e.key==='ArrowUp'?'top':'bottom');
    }else next=moveSide(layout,options.showWave,key,e.key==='ArrowLeft'?-1:1);
    if(next)change(next);
  }
</script>

<svelte:window onblur={cancel} onresize={cancel} onkeydowncapture={e=>{
  if(drag && e.key==='Escape'){e.preventDefault();e.stopImmediatePropagation();cancel();}
}} />

<div class="stage" bind:clientWidth={width}>
  <span hidden id="notice-drag-help">Стрелки меняют положение. Enter или правый клик открывает настройки. Esc отменяет перенос.</span>
  {#if drag?.moving}
    <span class="feedback" role="status">{pieceLabels[drag.key]} · {candidate?'Отпустите, чтобы применить':'Выберите место'} · Esc — отмена</span>
  {/if}
  <div class="fixedNotice" bind:this={preview} style:scale={zoom} style:width="{noticeSize[0]}px" style:height="{noticeSize[1]}px" data-dragging={drag?.key} data-drop={drag?.dest}>
    <NoticeCard sample {data} clock={{position:0,playing:true,waveform:demoWave}} />
    {#each visible as key (key)}
      {const box=$derived(boxes[key])}
      <button data-piece={key} class={{lifted:drag?.moving && drag.key===key,destination:!!candidate && drag?.key===key}}
        aria-label={pieceLabels[key]} title="{pieceLabels[key]} · Перетащить или настроить правой кнопкой" aria-haspopup="dialog"
        aria-describedby="notice-drag-help"
        aria-keyshortcuts="ArrowLeft ArrowRight ArrowUp ArrowDown Enter Shift+F10" disabled={!preferences.ready}
        style:left="{box.x}px" style:top="{box.y}px" style:width="{box.w}px" style:height="{box.h}px"
        onkeydown={e=>keyboard(e,key)} onpointerdown={e=>start(e,key)} onpointermove={move}
        onpointerup={finish} onpointercancel={finish} onlostpointercapture={finish}
        oncontextmenu={e=>{e.preventDefault();cancel();configure(key,e.currentTarget);}}
        onclick={e=>{if(e.detail===0)configure(key,e.currentTarget);}}></button>
    {/each}
  </div>
  <div class="taskbar" aria-hidden="true"><i></i><Search /><FolderOpen /><img alt="" src={logoSrc(preferences.value.logos.taskbar)} /><time>18:42</time></div>
</div>

<style>
  .stage{display:grid;place-items:center;grid-template-columns:minmax(0,1fr);position:relative;isolation:isolate;height:clamp(200px,30.3vh,315px);padding-bottom:1.9rem;overflow:hidden;background:linear-gradient(#0e080707,#170b0b22),url('./Assets/SettingsAfterglow.webp') center/cover;border-radius:1rem}
  .fixedNotice{position:relative;flex:none;touch-action:none}
  .feedback{position:absolute;top:.65rem;max-width:96%;background:#141820d9;color:white;font-size:.79rem;font-weight:640;padding:.34rem .8rem;border-radius:1rem;pointer-events:none;text-align:center}
  button{position:absolute;cursor:grab;border-radius:5px;touch-action:none;transition:background-color var(--quick),left var(--quick) var(--ease),top var(--quick) var(--ease),width var(--quick) var(--ease),height var(--quick) var(--ease)}
  button[data-piece=wave]{z-index:1}button:enabled:active{transform:none;cursor:grabbing}
  button:hover,button:focus-visible,.lifted{background:var(--accent-soft);outline:1px dashed var(--accent-ink);outline-offset:-1px}
  button.destination{background:var(--accent-faint);outline:1.5px solid var(--accent);outline-offset:1px;box-shadow:0 0 0 3px #fffb,0 1px 8px #0003}
  .taskbar{position:absolute;inset:auto 0 0;display:flex;align-items:center;justify-content:center;gap:.8rem;background:#100f14b0;color:white;height:1.9rem;font-size:.73rem}
  .taskbar :global(svg),.taskbar i{width:1rem;height:1rem}.taskbar i{background:conic-gradient(white 0 0) 0 0/55% 55%;mask:conic-gradient(#000 0 0) 0 0/45% 45% space}
  .taskbar img{width:1.3rem}time{position:absolute;right:.85rem}
  @media(max-height:700px){.stage{height:190px}}
</style>
