<script lang="ts">
  import {tick,onDestroy} from 'svelte';
  import Pin from '@lucide/svelte/icons/pin';
  import Play from '@lucide/svelte/icons/play';
  import Plus from '@lucide/svelte/icons/plus';
  import RotateCcw from '@lucide/svelte/icons/rotate-ccw';
  import {trackCount} from './Artists';
  import {trackImage} from './Artwork';
  import type {PlaylistStore} from './PlaylistStore.svelte';
  import type {playlistCards} from './PlaylistCards';
  import type {Group} from './Shelves.svelte';

  let {store,cards,openPlaylists}:{store:PlaylistStore;cards:ReturnType<typeof playlistCards>;openPlaylists:(key:string)=>void}=$props();
  const shelf=$derived(store.shelves);
  const locked=$derived(!shelf.ready||shelf.saving||store.busy);
  const groups:Group[]=['mine','builtin'];
  const removed=$derived(store.mixCatalog.filter(mix=>shelf.data.removed.includes('mix:'+mix.cover)));
  let grid:HTMLDivElement;
  let moveDialog:HTMLDialogElement;
  let group=$state<Group>('mine');
  let source=$state(0),destination=$state(0),announcement=$state('');
  let dragging=$state(-1),target=$state(-1),point=$state({x:0,y:0});
  let gesture:{pointer:number;button:HTMLButtonElement;from:number;x:number;y:number}|undefined;
  let frame=0;
  $effect(()=>{if(grid)grid.scrollTop=shelf.scroll;});

  async function move(section:Group,from:number,to:number){
    const items=cards[section];
    if(locked||!items[from]||!items[to]||from===to)return;
    if(!await shelf.move(section,items.map(c=>c.key),from,to))return;
    announcement=`${items[from].title} · позиция ${to+1} из ${items.length}`;
    await tick();
    const button=grid?.querySelector<HTMLButtonElement>(`[data-group="${section}"] [data-place="${to}"] .list`);
    button?.focus({preventScroll:true});button?.scrollIntoView({block:'nearest'});
  }
  function position(event:MouseEvent,section:Group,index:number){
    event.preventDefault();
    if(locked||dragging>=0||cards[section].length<2)return;
    finish();group=section;source=destination=index;moveDialog.showModal();
  }
  function down(e:PointerEvent,section:Group,from:number){
    if(locked||gesture||!e.isPrimary||e.button!==0||cards[section].length<2)return;
    const button=e.currentTarget as HTMLButtonElement;
    group=section;
    gesture={pointer:e.pointerId,button,from,x:e.clientX,y:e.clientY};
    button.setPointerCapture(e.pointerId);
  }
  function locate(){
    const el=document.elementFromPoint(point.x,point.y)?.closest<HTMLElement>('[data-place]');
    target=el&&grid.contains(el)&&el.parentElement?.dataset.group===group?Number(el.dataset.place):-1;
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
    if(commit&&to>=0)void move(group,from,to);
  }
  function cancel(e:KeyboardEvent){
    if(e.key==='Escape'&&gesture){e.preventDefault();e.stopImmediatePropagation();finish();}
  }
  onDestroy(()=>cancelAnimationFrame(frame));
</script>

<svelte:window onpointermove={pointer} onpointerup={e=>{if(e.pointerId===gesture?.pointer)finish(true);}}
  onpointercancel={()=>finish()} onblur={()=>finish()} onkeydowncapture={cancel} />

<div class="personalScroll" bind:this={grid} onscroll={e=>shelf.scroll=e.currentTarget.scrollTop}>
  {#each groups as section}
    {#if cards[section].length}
      <section data-group={section} aria-label={section==='mine'?'Личные плейлисты':'Подборки Sealify'}
        class={['cards',{compact:shelf.view==='list',dragging:dragging>=0}]}>
        {#each cards[section] as card,index (card.key)}
          {const pinned=$derived(shelf.pins.has(card.key))}
          {const info=$derived(shelf.data.details[card.key])}
          {const moving=$derived(group===section&&dragging===index)}
          {const drop=$derived(group===section&&target===index&&dragging>=0&&!moving)}
          <article class={['playlistCard',{moving,drop,after:drop&&dragging<index}]} data-place={index}>
            <button class="list" title={[card.title,info?.description,info?.tags.join(' · ')].filter(Boolean).join('\n')} aria-label="Открыть: {card.title}" onclick={()=>openPlaylists(card.key)}
              onpointerdown={e=>down(e,section,index)} oncontextmenu={e=>position(e,section,index)}>
              <span class="art"><img alt="" decoding="async" loading="lazy" referrerpolicy="no-referrer" {...trackImage(card.key,card.cover,'card')} /></span>
              <span class="text"><strong dir="auto">{card.title}</strong><small>{trackCount(card.count)}{#if info?.tags.length} · {info.tags.join(' · ')}{:else}{card.duration}{/if}</small></span>
            </button>
            <button class="pin" disabled={locked} aria-pressed={pinned} title={pinned?'Открепить':'Закрепить во вкладках'} aria-label="{pinned?'Открепить':'Закрепить'}: {card.title}"
              onclick={()=>shelf.pin(card.key)}><Pin /></button>
            <button class="playNow" title={card.count?'Слушать':'Добавить треки'} aria-label="{card.count?'Слушать':'Добавить треки'}: {card.title}" onclick={card.count?card.listen:()=>openPlaylists(card.key)}>
              {#if card.count}<Play fill="currentColor" />{:else}<Plus />{/if}
            </button>
          </article>
        {/each}
      </section>
    {/if}
  {/each}
  {#if removed.length}
    <details class="removed">
      <summary>Удалённые подборки · {removed.length}</summary>
      {#each removed as mix (mix.cover)}
        <div><span>{mix.title}</span><button class="minor" aria-label="Вернуть: {mix.title}" disabled={locked} onclick={()=>shelf.restoreMix('mix:'+mix.cover)}><RotateCcw />Вернуть</button></div>
      {/each}
    </details>
  {/if}
  <span role="status" class="visuallyHidden">{announcement}</span>
</div>
{#if dragging>=0&&cards[group][dragging]}
  {const item=$derived(cards[group][dragging])}
  <div class="dragPreview" aria-hidden="true" popover="manual" {@attach node=>node.showPopover()} style:left="{point.x}px" style:top="{point.y}px">
    {#if target>=0}<span>Позиция {target+1}</span>{/if}
    <img alt="" referrerpolicy="no-referrer" {...trackImage(item.key,item.cover,'thumb')} />
  </div>
{/if}
<dialog class="removeCopy" bind:this={moveDialog} aria-labelledby="positionLabel">
  <h2 id="positionLabel">Переместить плейлист</h2>
  <p>{cards[group][source]?.title}</p>
  <label>Новая позиция<select bind:value={destination}>
    {#each cards[group] as item,i (item.key)}<option value={i}>{i+1} · {item.title}</option>{/each}
  </select></label>
  <button class="solid" onclick={()=>{moveDialog.close();void move(group,source,destination);}}>Переместить</button>
  <button class="minor" onclick={()=>moveDialog.close()}>Отмена</button>
</dialog>

<style>
  .removed{font-size:.92rem;color:var(--muted);padding-block:1rem}.removed summary{cursor:pointer;padding:.5rem 0}.removed div{display:flex;align-items:center;justify-content:space-between;gap:1rem;padding:.65rem 1rem;border-top:1px solid var(--rule)}.removed button{color:var(--accent-ink)}
  .personalScroll{min-height:0;flex:1;overflow:auto;overscroll-behavior:contain;outline-offset:-2px;container-type:size;scroll-padding-block:3px}
  .cards{display:grid;grid-template-columns:repeat(5,minmax(0,1fr));gap:var(--library-gap);--cover:clamp(8rem,min(59cqh,18cqw),18rem);padding:2px 3px 4px}
  .cards+.cards{border-top:1px solid var(--rule);margin-top:var(--library-gap);padding-top:calc(var(--library-gap) + 3px)}
  .playlistCard{min-width:0;position:relative;isolation:isolate}.list{display:block;width:100%;border-radius:var(--round);text-align:left;touch-action:pan-y}
  .art{display:block;overflow:hidden;border-radius:var(--round);background:var(--tint);box-shadow:var(--panel-shadow)}.art img{width:100%;height:var(--cover);transition:scale var(--smooth) var(--ease)}.list:hover img{scale:1.045}
  .text{display:block;margin-top:.65rem;touch-action:none}.text strong{font-size:1.13rem;letter-spacing:-.033em}.text small{font-size:.87rem}
  .pin,.playNow{position:absolute;width:2.4rem;height:2.4rem;border-radius:50%}.pin{left:.72rem;top:.72rem;background:#101b22ba;color:white;box-shadow:inset 0 0 0 1px #fff4}.pin :global(svg){width:1.15rem}.pin:hover{background:#081316;color:var(--accent-light)}
  .playNow{right:.76rem;top:calc(var(--cover) - 3.65rem);width:2.94rem;height:2.94rem;background:var(--library-mark);color:#171817;box-shadow:0 4px 12px #0003}.playNow:hover{background:white;transform:scale(1.06)}
  @media(hover:hover) and (pointer:fine){.playlistCard:not(:hover,:has(:focus-visible)) :is(.playNow,.pin[aria-pressed=false]){opacity:0;pointer-events:none}}
  .pin[aria-pressed=true] :global(svg){fill:currentColor}.dragging .playNow{opacity:0;pointer-events:none}
  .compact{grid-template-columns:repeat(2,minmax(0,1fr));gap:.8rem}.compact .playlistCard{background:var(--panel-surface);border-radius:var(--round);padding:.65rem .85rem;display:flex;align-items:center;gap:.55rem}
  .compact .list{display:flex;justify-content:start;gap:1rem;flex:1}.compact img{width:4.4rem;height:4.4rem}.compact .art{flex:none;border-radius:.8rem}.compact .text{margin:0}.compact .playNow{position:static;flex:none}.compact .pin{left:.4rem;top:.38rem;width:1.95rem;height:1.95rem}
  .dragging .playlistCard button{cursor:grabbing}.moving{opacity:.38}.drop::after{content:'';position:absolute;top:0;bottom:0;left:0;width:4px;border-radius:4px;background:var(--library-mark);pointer-events:none}.after::after{left:auto;right:0}
  .dragPreview{position:fixed;inset:auto;margin:0;border:0;padding:0;overflow:visible;background:none;translate:-50% -100%;pointer-events:none;display:grid;justify-items:center;gap:.4rem;filter:drop-shadow(0 4px 9px #0005)}
  .dragPreview img{width:5rem;height:5rem;border-radius:.8rem;outline:2px solid var(--library-mark);rotate:4deg}.dragPreview span{background:var(--library-mark);color:#191819;padding:.5rem .8rem;border-radius:1rem;font-size:.9rem;font-weight:700}
  .visuallyHidden{position:absolute;width:1px;height:1px;clip-path:inset(50%);overflow:hidden}
  select{display:block;width:100%;font:inherit;color:inherit;background:var(--card);border:1px solid var(--rule);border-radius:.7rem;padding:.75rem;margin:.55rem 0 1.2rem}
  @media(max-width:1060px){.cards:not(.compact){grid-template-columns:repeat(4,minmax(0,1fr));--cover:clamp(7.5rem,min(62cqh,22cqw),17rem)}}
  @media(max-width:790px){.cards:not(.compact){grid-template-columns:repeat(3,minmax(0,1fr));--cover:clamp(7rem,min(63cqh,28cqw),16rem)}.text strong{font-size:1rem}.text small{font-size:.81rem}.compact{grid-template-columns:1fr}}
  @container (height < 175px){.cards:not(.compact){--cover:clamp(5rem,calc(100cqh - 3.8rem),9rem)}.text{margin-top:.3rem}.text strong{font-size:1rem}.text small{margin-top:.08rem}.playNow{width:2.5rem;height:2.5rem;top:calc(var(--cover) - 3rem);right:.5rem}}
  @media(forced-colors:active){.pin,.playNow{outline:1px solid ButtonText}}
</style>
