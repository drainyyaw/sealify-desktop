<script lang="ts">
  import { tick } from 'svelte';
  import { floatingPanel } from './FloatingPanel';
  import Info from '@lucide/svelte/icons/info';
  import Heart from '@lucide/svelte/icons/heart';
  import UserRound from '@lucide/svelte/icons/user-round';
  import ExternalLink from '@lucide/svelte/icons/external-link';
  import ListPlus from '@lucide/svelte/icons/list-plus';
  import FolderPlus from '@lucide/svelte/icons/folder-plus';
  import Waves from '@lucide/svelte/icons/waves';
  import Radio from '@lucide/svelte/icons/radio';
  import AudioLines from '@lucide/svelte/icons/audio-lines';
  import { sourceName, viewPage } from './Catalog';
  import { glassLens } from './Glass';
  import type { CloudTrack } from './SoundCloud';
  import type { PlaybackList, Session } from './Session.svelte';
  import type { TrackInfo } from './TrackInfo';
  import { lookupArtist } from './UploadCredit';

  let {player,showArtist,inspect,openFlow}:{player:Session;showArtist:(track:CloudTrack)=>void;inspect:(item:TrackInfo,fromPlayer?:boolean,playback?:PlaybackList)=>void;openFlow:(item:TrackInfo)=>void}=$props();
  let menu:HTMLDivElement;
  let choice=$state.raw<TrackInfo>();
  let playback:PlaybackList|undefined;
  let trigger:HTMLElement|undefined;
  let point:DOMRect|undefined;
  const position=floatingPanel(()=>{
    const rect=point;
    return rect ? {contextElement:trigger,getBoundingClientRect:()=>rect} : trigger;
  },'bottom-end',4);

  function dismiss() {
    if (menu?.matches(':popover-open')) menu.hidePopover();
  }

  export async function open(event:MouseEvent, item:TrackInfo, list?:PlaybackList) {
    event.preventDefault();
    const target=event.currentTarget as HTMLElement;
    const context=event.type==='contextmenu';
    point=context ? new DOMRect(event.clientX,event.clientY,0,0) : undefined;
    dismiss();
    trigger=context ? target.querySelector<HTMLElement>('.trackMore') ?? target : target;
    choice=item;
    playback=list;
    await tick();
    if (choice!==item || !target.isConnected) return;
    menu.showPopover();
    menu.querySelector('button')?.focus({preventScroll:true});
  }

  function change(item:TrackInfo,action:'like'|'next') {
    dismiss();
    if (item.cloud) player.remember(item.cloud);
    player[action](item.id);
  }

  function move(event:KeyboardEvent) {
    event.stopPropagation();
    if (event.key==='Escape' || event.key==='Tab') {
      event.preventDefault();
      dismiss();
      trigger?.focus({preventScroll:true});
      return;
    }
    const buttons=Array.from(menu.querySelectorAll('button'));
    const at=buttons.indexOf(document.activeElement as HTMLButtonElement);
    const next=event.key==='Home' ? 0 : event.key==='End' ? buttons.length-1 :
      event.key==='ArrowUp' ? (at+buttons.length-1)%buttons.length : event.key==='ArrowDown' ? (at+1)%buttons.length : -1;
    if (next>=0) { event.preventDefault(); buttons[next].focus(); }
  }
</script>

<div id="track-menu" class="glassPopup" bind:this={menu} popover="auto" {@attach glassLens} {@attach position}
  role="menu" aria-label="Меню трека" tabindex="-1" onkeydown={move}
  ontoggle={()=>{if (!menu.matches(':popover-open')) {choice=undefined;trigger=undefined;playback=undefined;}}}>
  {#if choice}
    {const item=$derived(choice)}
    {const cloud=$derived(item.cloud)}
    {const profile=$derived(cloud ?? item.fileMatch?.profile)}
    {const liked=$derived(player.liked.has(item.id))}
    <strong>{item.title}</strong>
    <button role="menuitem" tabindex="-1" onclick={()=>{dismiss();inspect(item,false,playback);}}><Info />О треке</button>
    {#if cloud && !cloud.fromLikes}
      <button role="menuitem" tabindex="-1" onclick={()=>{dismiss();player.audioDialog=item;}}><AudioLines />Источник звука</button>
    {/if}
    {#if cloud && !cloud.fromLikes && item.durationMs}
      <button role="menuitem" tabindex="-1" onclick={()=>{
        dismiss();if (cloud) player.showPlayers(item.credit?.page || cloud.url,{...cloud,artist:lookupArtist(item),title:item.title,durationMs:item.durationMs});
      }}><Radio />Другие площадки</button>
    {/if}
    {#if item.local!==undefined || (cloud && player.canPlay(cloud))}
      <button role="menuitem" tabindex="-1" onclick={()=>{dismiss();openFlow(item);}}><Waves />Создать переход</button>
      {#if player.current && player.current.id!==item.id && player.playing && !player.widgetId && !player.overlap && player.flowSource(item)}
        <button role="menuitem" tabindex="-1" onclick={()=>{dismiss();player.mixNow(item);}}><Waves />Перейти к этому треку</button>
      {/if}
    {/if}
    {#if profile?.artist}<button role="menuitem" tabindex="-1" onclick={()=>{dismiss();if (profile) showArtist(profile);}}><UserRound />Профиль исполнителя</button>{/if}
    {#if item.id!==player.current?.id && (!cloud || player.canPlay(cloud))}
      <button role="menuitem" tabindex="-1" onclick={()=>change(item,'next')}><ListPlus />Слушать следующим</button>
    {/if}
    <button role="menuitem" tabindex="-1" onclick={()=>change(item,'like')}><Heart class={{liked}} />{liked ? 'Убрать из любимых' : 'В любимые'}</button>
    {#if !cloud?.fromLikes && (cloud || item.local!==undefined)}
      <button role="menuitem" tabindex="-1" onclick={()=>{dismiss();player.playlists.shelves.editor={title:'',songs:[item],pick:true};}}><FolderPlus />Добавить в плейлист</button>
    {/if}
    {#if cloud}<button role="menuitem" tabindex="-1" onclick={()=>{dismiss();if (cloud) void viewPage(cloud.url).catch(e=>player.error=String(e));}}><ExternalLink />Открыть в {sourceName(cloud)}</button>{/if}
  {/if}
</div>

<style>
  #track-menu{inset:auto;width:18rem;max-height:var(--panel-height,calc(100dvh - 20px))}
  strong{display:block;padding:.6rem .85rem .8rem;margin-bottom:.25rem;white-space:nowrap;text-overflow:ellipsis;overflow:hidden;border-bottom:1px solid var(--rule)}
  button{width:100%;padding:.75rem .85rem;justify-content:flex-start;gap:.8rem;font-weight:640;font-size:.94rem;border-radius:12px}
  button:hover,button:focus-visible{background:var(--tint);color:var(--accent-ink)}
  button :global(svg){width:1.18rem;height:1.18rem}
</style>
