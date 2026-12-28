<script lang="ts">
  import { onMount } from 'svelte';
  import NoticeCard from './NoticeCard.svelte';
  import type { NoticeData, NoticeAction, NoticeClock, NoticeMessage } from './Notice';
  let card=$state.raw<NoticeData>();
  let surface=$state<NoticeCard>();
  let clock=$state.raw<NoticeClock>({position:0,playing:false});
  const bus=new BroadcastChannel(location.hash.slice(1));
  onMount(()=>{
    bus.onmessage=({data}:MessageEvent<NoticeMessage>)=>{
      if ('hide' in data) {card=undefined;return;}
      if ('dismiss' in data) {
        if (data.dismiss===card?.serial) surface?.dismiss();
        return;
      }
      if (data.card) {
        card=data.card;
        const root=document.documentElement;
        root.dataset.tone=card.tone;
        root.dataset.motion=card.speed?'on':'off';
        root.style.setProperty('--motion-speed',String(card.speed/100 || 1));
      }
      if (card && data.serial===card.serial) {
        clock=data.clock;
        if (data.card) bus.postMessage({action:'shown',serial:data.serial});
      }
    };
    bus.postMessage('ready');
    return ()=>bus.close();
  });
  function action(action:NoticeAction) {
    bus.postMessage({action,serial:card?.serial});
    if (action==='closed') card=undefined;
  }
  function configure(event:MouseEvent){
    event.preventDefault();
    const piece=event.target instanceof Element ? event.target.closest<HTMLElement>('[data-notice-piece]')?.dataset.noticePiece : undefined;
    if(card && piece)bus.postMessage({action:'configure',serial:card.serial,piece});
  }
</script>

<svelte:window oncontextmenu={configure} />
{#if card}<NoticeCard bind:this={surface} data={card} {clock} {action} />{/if}
