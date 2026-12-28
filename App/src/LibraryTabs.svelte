<script lang="ts">
  import {onDestroy,tick} from 'svelte';
  import ChevronLeft from '@lucide/svelte/icons/chevron-left';
  import ChevronRight from '@lucide/svelte/icons/chevron-right';
  import ListPlus from '@lucide/svelte/icons/list-plus';
  import {trackImage} from './Artwork';
  import type {PlaylistTab} from './PlaylistCards';
  import type {Shelves} from './Shelves.svelte';

  let {pins,active,queue,shelves,busy,queueCover,openPlaylists}:{pins:PlaylistTab[];active:string;queue:()=>void;
    shelves:Shelves;busy:boolean;queueCover?:string;openPlaylists:(key?:string)=>void}=$props();
  let strip=$state<HTMLDivElement>();
  let available=$state(0),needed=$state(0),visible=$state(0),offset=$state(0);
  const overflow=$derived(needed>available+1);
  const movable=$derived(pins.length>1&&shelves.ready&&!shelves.saving&&!busy);
  let dragging=$state(-1),target=$state(-1),delta=$state(0),space=$state(0),announcement=$state('');
  let gesture:{button:HTMLButtonElement;pointer:number;from:number;key:string;x:number;y:number;scroll:number}|undefined;
  let frame=0,clientX=0,clientY=0,suppressClick=false;
  function scroll(x:number){if(strip)strip.scrollLeft=x;}
  $effect(()=>{
    if(!strip||!overflow||!visible)return;
    const button=strip.querySelector<HTMLElement>(`#library-${active}`);
    if(!button)return;
    const end=button.offsetLeft+button.offsetWidth;
    if(button.offsetLeft<strip.scrollLeft)scroll(button.offsetLeft);
    else if(end>strip.scrollLeft+visible)scroll(end-visible);
  });
  async function move(from:number,to:number,keyboard=false){
    if(!movable||from===to||!pins[from]||!pins[to])return;
    const card=pins[from];
    if(!await shelves.movePin(card.key,pins[to].key))return;
    await tick();
    const index=pins.findIndex(p=>p.key===card.key);
    if(!strip||index<0)return;
    announcement=`${card.title} · позиция ${index+1} из ${pins.length}`;
    const button=strip.querySelector<HTMLButtonElement>(`#library-pin-${index}`);
    if(keyboard)button?.focus({preventScroll:true});
    if(button&&(keyboard||button.ariaSelected==='true'))button.scrollIntoView({block:'nearest',inline:'nearest'});
  }
  function down(e:PointerEvent,from:number){
    if(!e.isPrimary||e.button!==0||gesture)return;
    suppressClick=false;
    if(!movable||!strip)return;
    const button=e.currentTarget as HTMLButtonElement;
    gesture={button,pointer:e.pointerId,from,key:pins[from].key,x:e.clientX,y:e.clientY,scroll:strip.scrollLeft};
    button.setPointerCapture(e.pointerId);
  }
  function locate(){
    if(!gesture||!strip||dragging<0)return;
    const {button,x,scroll:initial}=gesture;
    const bounds=strip.getBoundingClientRect();
    const point=clientX-bounds.left;
    const inside=clientY>=bounds.top-12&&clientY<=bounds.bottom+12&&point>=-22&&point<=bounds.width+22;
    if(!inside){target=-1;delta=0;return;}
    const edge=Math.min(30,bounds.width/4);
    const speed=point<edge?-8:point>bounds.width-edge?8:0;
    const before=strip.scrollLeft;
    if(speed)strip.scrollLeft+=speed;
    if(strip.scrollLeft!==before&&!frame)frame=requestAnimationFrame(()=>{frame=0;locate();});
    const items=button.parentElement!.children;
    const left=button.offsetLeft;
    delta=Math.min(needed-left-button.offsetWidth,Math.max(-left,clientX-x+strip.scrollLeft-initial));
    const at=point+strip.scrollLeft;
    let lo=0,hi=items.length-1;
    while(lo<hi){
      const mid=(lo+hi)>>1;
      const el=items[mid] as HTMLElement,next=items[mid+1] as HTMLElement;
      if(at<(el.offsetLeft+el.offsetWidth+next.offsetLeft)/2)hi=mid;else lo=mid+1;
    }
    target=lo;
  }
  function pointer(e:PointerEvent){
    if(!gesture||gesture.pointer!==e.pointerId)return;
    if(dragging<0){
      if(Math.hypot(e.clientX-gesture.x,e.clientY-gesture.y)<5)return;
      const {button,from}=gesture;
      space=button.offsetWidth+parseFloat(getComputedStyle(button.parentElement!).columnGap);
      dragging=from;suppressClick=true;
    }
    clientX=e.clientX;clientY=e.clientY;locate();
  }
  function finish(commit=false){
    if(!gesture)return;
    const {pointer,button,key}=gesture;
    gesture=undefined;
    if(button.hasPointerCapture(pointer))button.releasePointerCapture(pointer);
    cancelAnimationFrame(frame);frame=0;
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

<div class="libraryTabs" role="tablist" tabindex="-1" aria-label="Разделы медиатеки" onkeydown={change}>
  {#if shelves.queuePinned||active==='queue'}
    <button role="tab" id="library-queue" aria-label="Очередь" aria-controls="library-content" aria-selected={active==='queue'} tabindex={active==='queue'?0:-1} onclick={queue}>
      {#if queueCover}<img alt="" referrerpolicy="no-referrer" {...trackImage('system:queue',queueCover,'thumb')} />{/if}Очередь
    </button>
  {/if}
  <button role="tab" id="library-playlists" aria-label="Все плейлисты" aria-controls="library-content" aria-selected={active==='playlists'} tabindex={active==='playlists'?0:-1} onclick={()=>openPlaylists()}>Все плейлисты</button>
  {#if active==='create'}
    <button role="tab" id="library-create" aria-label="Новый плейлист" title="Новый плейлист" aria-controls="library-content" aria-selected="true" tabindex="0">
      <ListPlus /><span>Новый плейлист</span>
    </button>
  {/if}
  {#if pins.length}
    <div class="pins" bind:clientWidth={available}>
      {#if overflow}<button class="arrow" aria-label="Предыдущие закреплённые" tabindex="-1" disabled={offset<1} onclick={()=>scroll(offset-available*.65)}><ChevronLeft /></button>{/if}
      <div class="strip" bind:this={strip} bind:clientWidth={visible} onscroll={e=>offset=e.currentTarget.scrollLeft}>
        <div class={['items',{movable,dragging:dragging>=0}]} bind:offsetWidth={needed} style:--space="{space}px" style:--delta="{delta}px">
          {#each pins as card,i (card.key)}
            {const id=$derived(`pin-${i}`)}
            <button role="tab" id="library-{id}" data-pin={i} aria-label={card.title} title={card.title} aria-controls="library-content" aria-selected={active===id} tabindex={active===id?0:-1}
              class={{moving:i===dragging,left:dragging>=0&&i>dragging&&i<=target,right:target>=0&&i<dragging&&i>=target}}
              aria-keyshortcuts={movable?'Shift+ArrowLeft Shift+ArrowRight':undefined}
              onpointerdown={e=>down(e,i)} onlostpointercapture={e=>{if(gesture?.pointer===e.pointerId)finish();}}
              onclick={e=>{if(!e.detail||!suppressClick)openPlaylists(card.key);}}>
              <img alt="" loading="lazy" referrerpolicy="no-referrer" {...trackImage(card.key,card.cover,'thumb')} />
              <span dir="auto">{card.title}</span>
            </button>
          {/each}
        </div>
      </div>
      {#if overflow}<button class="arrow" aria-label="Следующие закреплённые" tabindex="-1" disabled={offset+visible>=needed-1} onclick={()=>scroll(offset+available*.65)}><ChevronRight /></button>{/if}
    </div>
  {/if}
</div>
<span class="announcement" role="status">{announcement}</span>

<style>
  .libraryTabs,.pins,.items{display:flex;align-items:stretch}.libraryTabs,.items{gap:clamp(16px,2.2vw,38px)}
  .libraryTabs{align-self:stretch;flex:none}.libraryTabs:has(.pins){min-width:0;flex:1}
  .libraryTabs,.strip{outline:none}
  .announcement{position:absolute;width:1px;height:1px;overflow:hidden;clip-path:inset(50%)}
  #library-create :global(svg){width:1.2rem;color:var(--accent-ink)}
  [role=tab]{flex:none;position:relative;font-size:1.07rem;letter-spacing:-.022em;font-weight:660;color:var(--muted);outline-offset:-2px!important}
  [role=tab]:hover,[aria-selected=true]{color:inherit}[aria-selected=true]::after{content:'';position:absolute;inset:auto 0 0;height:3px;background:var(--library-mark);border-radius:4px}
  .pins{min-width:0;flex:1;container-type:inline-size}.strip{min-width:0;overflow-x:auto;scrollbar-width:none;overscroll-behavior-x:contain;position:relative}
  .items{height:100%;width:max-content}.items button{gap:.56rem;max-width:min(14rem,calc(100cqw - 44px))}.items span{overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
  .items.movable button{cursor:grab;touch-action:pan-y;transition:color var(--quick)}
  .items.dragging button:enabled{cursor:grabbing;transform:none}
  .items.dragging button:not(.moving){transition:translate var(--quick) var(--ease)}
  .items .left{translate:calc(-1 * var(--space)) 0}.items .right{translate:var(--space) 0}
  .items .moving{z-index:1;translate:var(--delta) 0;color:var(--library-ink)}
  .moving::before{content:'';position:absolute;inset:.28rem -.4rem;z-index:-1;border-radius:.85rem;background:var(--card);box-shadow:inset 0 0 0 1px var(--library-mark),0 3px 10px #0002}
  img{width:2rem;aspect-ratio:1;border-radius:.5rem;background:var(--tint)}.arrow{flex:none;width:22px;color:var(--muted)}.arrow:hover{color:var(--accent-ink)}.arrow :global(svg){width:1.1rem}
  @media(max-width:940px){[role=tab]{font-size:1rem}.libraryTabs,.items{gap:1rem}img{width:1.8rem}}
  @media(forced-colors:active){[aria-selected=true]{outline:2px solid Highlight}}
</style>
