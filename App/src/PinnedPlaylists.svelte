<script lang="ts">
  import {onDestroy,tick} from 'svelte';
  import {trackImage} from './Artwork';
  import {pinnedPlaylists} from './PlaylistCards';
  import type {Session} from './Session.svelte';

  let {player,current,starting,open}:{player:Session;current:string;starting:boolean;open:(key:string)=>void}=$props();
  const shelves=$derived(player.playlists.shelves);
  const pins=$derived(pinnedPlaylists(player));
  const active=$derived(pins.findIndex(p=>p.key===current));
  let strip=$state<HTMLDivElement>();
  const movable=$derived(pins.length>1&&shelves.ready&&!shelves.saving&&!player.playlists.busy);
  let dragging=$state(-1),target=$state(-1),delta=$state(0),space=$state(0),announcement=$state('');
  let gesture:{button:HTMLButtonElement;pointer:number;from:number;key:string;x:number;y:number}|undefined;
  let suppressClick=false;
  async function move(from:number,to:number,keyboard=false){
    if(!movable||from===to||!pins[from]||!pins[to])return;
    const card=pins[from];
    if(!await shelves.movePin(card.key,pins[to].key)){
      if(shelves.error)player.error=shelves.error;
      return;
    }
    await tick();
    const index=pins.findIndex(p=>p.key===card.key);
    if(!strip||index<0)return;
    announcement=`${card.title} · позиция ${index+1} из ${pins.length}`;
    const button=strip.querySelector<HTMLButtonElement>(`#library-pin-${index}`);
    if(keyboard)button?.focus({preventScroll:true});
  }
  function down(e:PointerEvent,from:number){
    if(!e.isPrimary||e.button!==0||gesture)return;
    suppressClick=false;
    if(!movable||!strip)return;
    const button=e.currentTarget as HTMLButtonElement;
    gesture={button,pointer:e.pointerId,from,key:pins[from].key,x:e.clientX,y:e.clientY};
    button.setPointerCapture(e.pointerId);
  }
  function pointer(e:PointerEvent){
    if(!gesture||gesture.pointer!==e.pointerId||!strip)return;
    const {button,from,x,y}=gesture;
    const gap=parseFloat(getComputedStyle(strip).columnGap);
    if(dragging<0){
      if(Math.hypot(e.clientX-x,e.clientY-y)<5)return;
      space=button.offsetWidth+gap;
      dragging=from;suppressClick=true;
    }
    const bounds=strip.getBoundingClientRect(),point=e.clientX-bounds.left;
    if(e.clientY<bounds.top-12||e.clientY>bounds.bottom+12||point< -22||point>bounds.width+22){target=-1;delta=0;return;}
    const left=button.offsetLeft;
    delta=Math.min(bounds.width-left-button.offsetWidth,Math.max(-left,e.clientX-x));
    // The selected pin is wider. Use the gap between the two original positions.
    target=point<(strip.firstElementChild as HTMLElement).offsetWidth+gap/2?0:1;
  }
  function finish(commit=false){
    if(!gesture)return;
    const {pointer,button,key}=gesture;
    gesture=undefined;
    if(button.hasPointerCapture(pointer))button.releasePointerCapture(pointer);
    const from=dragging,to=target;
    dragging=target=-1;delta=0;
    if(commit&&pins[from]?.key===key)void move(from,to);
  }
  function cancel(e:KeyboardEvent){
    if(e.key==='Escape'&&gesture){e.preventDefault();e.stopImmediatePropagation();suppressClick=true;finish();}
  }
  onDestroy(()=>finish());
  function change(event:KeyboardEvent){
    if(event.altKey||event.ctrlKey||event.metaKey)return;
    const tabs=[...(event.currentTarget as HTMLElement).querySelectorAll<HTMLButtonElement>('[role=tab]')];
    const i=tabs.indexOf(event.target as HTMLButtonElement),n=tabs.length;
    if(i<0)return;
    if(event.shiftKey&&tabs[i].dataset.pin!==undefined&&['ArrowLeft','ArrowRight'].includes(event.key)){
      event.preventDefault();
      const from=Number(tabs[i].dataset.pin);
      if(!gesture)void move(from,from+(event.key==='ArrowRight'?1:-1),true);
      return;
    }
    const next=event.key==='Home'?0:event.key==='End'?n-1:event.key==='ArrowRight'?(i+1)%n:event.key==='ArrowLeft'?(i+n-1)%n:-1;
    if(next<0)return;
    event.preventDefault();tabs[next].focus({preventScroll:true});tabs[next].click();
  }
</script>

<svelte:window onpointermove={pointer} onpointerup={e=>{if(e.pointerId===gesture?.pointer)finish(true);}}
  onpointercancel={e=>{if(e.pointerId===gesture?.pointer)finish();}} onblur={()=>finish()} onresize={()=>finish()} onkeydowncapture={cancel} />

{#if pins.length}
  <div class={['pins',{movable,dragging:dragging>=0}]} bind:this={strip} inert={starting} role="tablist" tabindex="-1"
    aria-label="Закреплённые плейлисты" onkeydown={change} style:--space="{space}px" style:--delta="{delta}px">
    {#each pins as card,i (card.key)}
      <button role="tab" id="library-pin-{i}" data-pin={i} aria-label={card.title} title={card.title} aria-controls={active===i?'library-content':undefined} aria-selected={active===i} tabindex={i===Math.max(active,0)?0:-1}
        class={{moving:i===dragging,left:dragging>=0&&i>dragging&&i===target,right:i<dragging&&i===target}}
        aria-keyshortcuts={movable?'Shift+ArrowLeft Shift+ArrowRight':undefined}
        onpointerdown={e=>down(e,i)} onlostpointercapture={e=>{if(gesture?.pointer===e.pointerId)finish();}}
        onclick={e=>{if(!e.detail||!suppressClick)open(card.key);}}>
        <img alt="" referrerpolicy="no-referrer" {...trackImage(card.key,card.cover,'thumb')} />
        {#if active===i}<span dir="auto">{card.title}</span>{/if}
      </button>
    {/each}
  </div>
  <span class="announcement" role="status">{announcement}</span>
{/if}

<style>
  .pins{display:flex;align-items:stretch;position:relative;height:3.15rem;gap:clamp(10px,1vw,18px);flex:0 1 auto;min-width:0;outline:none}
  .announcement{position:absolute;width:1px;height:1px;overflow:hidden;clip-path:inset(50%)}
  button{flex:none;position:relative;gap:.5rem;padding-inline:.32rem;font-size:1rem;letter-spacing:-.022em;font-weight:650;outline-offset:1px!important}
  img{flex:none;width:1lh;height:1lh;border-radius:23%;background:var(--tint);transition:filter var(--quick)}
  .pins:not(.dragging) button:hover img{filter:brightness(1.12)}
  [aria-selected=true]{flex-shrink:1;min-width:5rem}
  [aria-selected=true]::after{content:'';position:absolute;inset:auto .32rem calc(50% - 1.4rem);height:3px;background:var(--accent);border-radius:4px}
  button span{min-width:0;max-width:12rem;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;transition:opacity var(--quick),translate var(--quick) var(--ease)}
  @starting-style{button span{opacity:0;translate:-.4rem 0}}
  .movable button{cursor:grab;touch-action:pan-y;transition:color var(--quick)}
  .dragging button:enabled{cursor:grabbing;transform:none}
  .dragging button:not(.moving){transition:translate var(--quick) var(--ease)}
  .left{translate:calc(-1 * var(--space)) 0}.right{translate:var(--space) 0}
  .moving{z-index:1;translate:var(--delta) 0;color:var(--accent-ink)}
  .moving::before{content:'';position:absolute;inset:.28rem -.4rem;z-index:-1;border-radius:.85rem;background:var(--card);box-shadow:inset 0 0 0 1px var(--accent),0 3px 10px #0002}
  @media(forced-colors:active){[aria-selected=true]{outline:2px solid Highlight}}
</style>
