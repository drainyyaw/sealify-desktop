<script lang="ts">
  import {tick,onDestroy} from 'svelte';
  import Pin from '@lucide/svelte/icons/pin';
  import Play from '@lucide/svelte/icons/play';
  import Plus from '@lucide/svelte/icons/plus';
  import {trackCount} from './Artists';
  import {trackImage} from './Artwork';
  import type {PlaylistStore} from './PlaylistStore.svelte';
  import type {playlistCards} from './PlaylistCards';

  let {store,cards,openPlaylists}:{store:PlaylistStore;cards:ReturnType<typeof playlistCards>;openPlaylists:(key:string)=>void}=$props();
  const shelf=$derived(store.shelves);
  const locked=$derived(!shelf.ready||shelf.saving||store.busy);
  let grid:HTMLDivElement;
  let moveDialog:HTMLDialogElement;
  let source=$state(0),destination=$state(0),announcement=$state('');
  let dragging=$state(-1),target=$state(-1),point=$state({x:0,y:0});
  let gesture:{pointer:number;button:HTMLButtonElement;from:number;x:number;y:number}|undefined;
  let frame=0;
  $effect(()=>{if(grid)grid.scrollTop=shelf.scroll;});

  async function move(from:number,to:number){
    const items=cards;
    if(locked||!items[from]||!items[to]||from===to)return;
    if(!await shelf.move(items.map(c=>c.key),from,to))return;
    announcement=`${items[from].title} · позиция ${to+1} из ${items.length}`;
    await tick();
    const button=grid?.querySelector<HTMLButtonElement>(`[data-place="${to}"] .list`);
    button?.focus({preventScroll:true});button?.scrollIntoView({block:'nearest'});
  }
  function position(event:MouseEvent,index:number){
    event.preventDefault();
    if(locked||dragging>=0||cards.length<2)return;
    finish();source=destination=index;moveDialog.showModal();
  }
  function down(e:PointerEvent,from:number){
    if(locked||gesture||!e.isPrimary||e.button!==0||cards.length<2)return;
    const button=e.currentTarget as HTMLButtonElement;
    gesture={pointer:e.pointerId,button,from,x:e.clientX,y:e.clientY};
    button.setPointerCapture(e.pointerId);
  }
  function locate(){
    const el=document.elementFromPoint(point.x,point.y)?.closest<HTMLElement>('[data-place]');
    target=el&&grid.contains(el)?Number(el.dataset.place):-1;
  }
  function autoScroll(){
    if(dragging<0)return;
    const r=grid.getBoundingClientRect();
    const speed=point.y<r.top+28?-8:point.y>r.bottom-28?8:0;
    if(speed&&point.x>=r.left&&point.x<=r.right){grid.scrollTop+=speed;locate();}
    frame=requestAnimationFrame(autoScroll);
  }
  function pointer(e:PointerEvent){
    if(!gesture||gesture.pointer!==e.pointerId)return;
    if(dragging<0){
      if(Math.hypot(e.clientX-gesture.x,e.clientY-gesture.y)<5)return;
      dragging=gesture.from;frame=requestAnimationFrame(autoScroll);
    }
    point={x:e.clientX,y:e.clientY};locate();
  }
  function finish(commit=false){
    if(!gesture)return;
    const {button,pointer}=gesture;gesture=undefined;
    if(button.hasPointerCapture(pointer))button.releasePointerCapture(pointer);
    cancelAnimationFrame(frame);
    if(dragging<0)return;
    const from=dragging,to=target;
    dragging=target=-1;
    const block=(e:MouseEvent)=>{if(e.detail)e.stopImmediatePropagation();};
    button.addEventListener('click',block,true);
    setTimeout(()=>button.removeEventListener('click',block,true),0);
    if(commit&&to>=0)void move(from,to);
  }
  function cancel(e:KeyboardEvent){
    if(e.key==='Escape'&&gesture){e.preventDefault();e.stopImmediatePropagation();finish();}
  }
  onDestroy(()=>cancelAnimationFrame(frame));
</script>

<svelte:window onpointermove={pointer} onpointerup={e=>{if(e.pointerId===gesture?.pointer)finish(true);}}
  onpointercancel={()=>finish()} onblur={()=>finish()} onkeydowncapture={cancel} />

<div class="personalScroll" bind:this={grid} onscroll={e=>shelf.scroll=e.currentTarget.scrollTop}>
    {#if cards.length}
      <section data-group="mine" aria-label="Личные плейлисты"
        class={['cards',{compact:shelf.view==='list',dragging:dragging>=0}]}>
        {#each cards as card,index (card.key)}
          {const pinned=$derived(shelf.pins.has(card.key))}
          {const info=$derived(shelf.data.details[card.key])}
          {const moving=$derived(dragging===index)}
          {const drop=$derived(target===index&&dragging>=0&&!moving)}
          <article class={['playlistCard',{moving,drop,after:drop&&dragging<index}]} data-place={index}>
            <button class="art playNow" title={card.count?'Слушать':'Добавить треки'} aria-label="{card.count?'Слушать':'Добавить треки'}: {card.title}"
              onclick={card.count?card.listen:()=>openPlaylists(card.key)} onpointerdown={e=>down(e,index)} oncontextmenu={e=>position(e,index)}>
              <img alt="" decoding="async" loading="lazy" referrerpolicy="no-referrer" {...trackImage(card.key,card.cover,'card')} />
              <span class="playIcon" aria-hidden="true">{#if card.count}<Play fill="currentColor" />{:else}<Plus />{/if}</span>
            </button>
            <button class="list" title={[card.title,info?.description,info?.tags.join(' · ')].filter(Boolean).join('\n')} aria-label="Открыть: {card.title}" onclick={()=>openPlaylists(card.key)}
              onpointerdown={e=>down(e,index)} oncontextmenu={e=>position(e,index)}>
              <span class="text"><strong dir="auto">{card.title}</strong><small>{trackCount(card.count)}{#if info?.tags.length} · {info.tags.join(' · ')}{:else}{card.duration}{/if}</small></span>
            </button>
            <button class="pin" {...shelf.pinControl(card.key,store.busy)} aria-label="{pinned?'Открепить':'Закрепить'}: {card.title}"><Pin /></button>
          </article>
        {/each}
      </section>
    {:else if !locked && !shelf.error && !store.error}
      <p class="empty">Создайте плейлист или добавьте альбом из поиска.</p>
    {/if}
  <span role="status" class="visuallyHidden">{announcement}</span>
</div>
{#if dragging>=0&&cards[dragging]}
  {const item=$derived(cards[dragging])}
  <div class="dragPreview" aria-hidden="true" popover="manual" {@attach node=>node.showPopover()} style:left="{point.x}px" style:top="{point.y}px">
    {#if target>=0}<span>Позиция {target+1}</span>{/if}
    <img alt="" referrerpolicy="no-referrer" {...trackImage(item.key,item.cover,'thumb')} />
  </div>
{/if}
<dialog class="removeCopy" bind:this={moveDialog} aria-labelledby="positionLabel">
  <h2 id="positionLabel">Переместить плейлист</h2>
  <p>{cards[source]?.title}</p>
  <label>Новая позиция<select bind:value={destination}>
    {#each cards as item,i (item.key)}<option value={i}>{i+1} · {item.title}</option>{/each}
  </select></label>
  <button class="solid" onclick={()=>{moveDialog.close();void move(source,destination);}}>Переместить</button>
  <button class="minor" onclick={()=>moveDialog.close()}>Отмена</button>
</dialog>

<style>
  .empty{margin:clamp(1rem,10cqh,5rem) auto}
  .personalScroll{min-height:0;flex:1;overflow:auto;overscroll-behavior:contain;outline-offset:-2px;container-type:size;scroll-padding-block:3px}
  .cards{display:grid;grid-template-columns:repeat(5,minmax(0,1fr));gap:var(--library-gap);--cover:clamp(8rem,min(59cqh,18cqw),18rem);padding:2px 3px 4px}
  .playlistCard{min-width:0;position:relative;isolation:isolate}.list,.art{display:block;width:100%;touch-action:pan-y}
  .list{text-align:left;border-radius:.4rem}.list:is(:hover,:focus-visible) strong{color:var(--library-ink);text-decoration:underline;text-underline-offset:3px}
  .art{position:relative;height:var(--cover);overflow:hidden;border-radius:var(--round);background:var(--tint);box-shadow:var(--panel-shadow)}
  .art img{width:100%;height:100%;transition:scale var(--smooth) var(--ease)}.art:is(:hover,:focus-visible) img{scale:1.045}
  .playIcon{position:absolute;inset:0;display:grid;place-items:center;pointer-events:none;background:#0004;color:white;transition:opacity var(--quick)}
  .playIcon :global(svg){width:auto;height:clamp(2.2rem,30%,5rem);filter:drop-shadow(0 2px 6px #0007);transition:scale var(--quick) var(--ease)}
  .playNow:enabled:active{transform:none}.playNow:active .playIcon :global(svg){scale:.9}
  .text{display:block;margin-top:.65rem;touch-action:none}.text strong{font-size:1.13rem;letter-spacing:-.033em}.text small{font-size:.87rem}
  .pin{position:absolute;left:.72rem;top:.72rem;width:2.4rem;height:2.4rem;border-radius:50%;background:#101b22ba;color:white;box-shadow:inset 0 0 0 1px #fff4}.pin :global(svg){width:1.15rem}.pin:hover{background:#081316;color:var(--accent-light)}
  @media(hover:hover) and (pointer:fine){
    .playlistCard:not(:hover,:has(:focus-visible)) .pin[aria-pressed=false]{opacity:0;pointer-events:none}
    .playNow:not(:hover,:focus-visible) .playIcon{opacity:0}
  }
  .pin[aria-pressed=true] :global(svg){fill:currentColor}.dragging .playIcon{opacity:0}
  .compact{grid-template-columns:repeat(2,minmax(0,1fr));gap:.8rem}.compact .playlistCard{background:var(--panel-surface);border-radius:var(--round);padding:.65rem .85rem;display:flex;align-items:center;gap:.55rem}
  .compact .list{flex:1;padding-left:.45rem}.compact .art{width:4.4rem;height:4.4rem;flex:none;border-radius:.8rem}.compact .text{margin:0}.compact .pin{position:static;flex:none}
  .dragging .playlistCard button{cursor:grabbing}.moving{opacity:.38}.drop::after{content:'';position:absolute;top:0;bottom:0;left:0;width:4px;border-radius:4px;background:var(--library-mark);pointer-events:none}.after::after{left:auto;right:0}
  .dragPreview{position:fixed;inset:auto;margin:0;border:0;padding:0;overflow:visible;background:none;translate:-50% -100%;pointer-events:none;display:grid;justify-items:center;gap:.4rem;filter:drop-shadow(0 4px 9px #0005)}
  .dragPreview img{width:5rem;height:5rem;border-radius:.8rem;outline:2px solid var(--library-mark);rotate:4deg}.dragPreview span{background:var(--library-mark);color:#191819;padding:.5rem .8rem;border-radius:1rem;font-size:.9rem;font-weight:700}
  .visuallyHidden{position:absolute;width:1px;height:1px;clip-path:inset(50%);overflow:hidden}
  select{display:block;width:100%;font:inherit;color:inherit;background:var(--card);border:1px solid var(--rule);border-radius:.7rem;padding:.75rem;margin:.55rem 0 1.2rem}
  @media(max-width:1060px){.cards:not(.compact){grid-template-columns:repeat(4,minmax(0,1fr));--cover:clamp(7.5rem,min(62cqh,22cqw),17rem)}}
  @media(max-width:790px){.cards:not(.compact){grid-template-columns:repeat(3,minmax(0,1fr));--cover:clamp(7rem,min(63cqh,28cqw),16rem)}.text strong{font-size:1rem}.text small{font-size:.81rem}.compact{grid-template-columns:1fr}}
  @container (height < 175px){.cards:not(.compact){--cover:clamp(5rem,calc(100cqh - 3.8rem),9rem)}.text{margin-top:.3rem}.text strong{font-size:1rem}.text small{margin-top:.08rem}}
  @media(forced-colors:active){.pin,.playNow{outline:1px solid ButtonText}}
</style>
