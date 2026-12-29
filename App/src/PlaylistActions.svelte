<script lang="ts">
  import Pencil from '@lucide/svelte/icons/pencil';
  import Pin from '@lucide/svelte/icons/pin';
  import PinOff from '@lucide/svelte/icons/pin-off';
  import RefreshCw from '@lucide/svelte/icons/refresh-cw';
  import Trash from '@lucide/svelte/icons/trash-2';
  import Ellipsis from '@lucide/svelte/icons/ellipsis';
  import Plus from '@lucide/svelte/icons/plus';
  import { floatingPanel } from './FloatingPanel';
  import { glassLens } from './Glass';
  import type {Shelves} from './Shelves.svelte';

  let {shelves,listKey,title,edit,remove,busy=false,addTracks=false,refresh,refreshLabel='Обновить по ссылке'}:{
    shelves:Shelves;listKey:string;title:string;edit:()=>void;remove:()=>Promise<void>;busy?:boolean;
    addTracks?:boolean;refresh?:()=>void;refreshLabel?:string;
  }=$props();
  let dialog:HTMLDialogElement;
  let trigger:HTMLButtonElement;
  let menu:HTMLDivElement;
  const menuId=$props.id();
  const position=floatingPanel(()=>trigger,'bottom-start');
  const pinned=$derived(shelves.pins.has(listKey));
  const locked=$derived(!shelves.ready||shelves.saving||busy);
  const pinLabel=$derived(pinned?'Открепить':'Закрепить');
</script>

<div class="playlistActions" role="group" aria-label="Действия с плейлистом">
  {#if addTracks}
    <button class="icon" title="Добавить треки" aria-label="Добавить треки" disabled={locked} onclick={edit}><Plus /></button>
  {/if}
  {#if refresh}
    <button class="icon" title={refreshLabel} aria-label={refreshLabel} disabled={busy} onclick={refresh}><RefreshCw /></button>
  {/if}
  <button class="icon" {...shelves.pinControl(listKey,busy)} aria-label={pinLabel}>
    {#if pinned}<PinOff />{:else}<Pin />{/if}
  </button>
  <button class="icon" aria-label="Меню плейлиста" title="Меню плейлиста" bind:this={trigger} popovertarget={menuId}><Ellipsis /></button>
  <div class="glassPopup playlistMenu" id={menuId} popover="auto" bind:this={menu} {@attach position} {@attach glassLens}>
    <button disabled={locked} onclick={()=>{menu.hidePopover();edit();}}><Pencil />Изменить плейлист</button>
    <button class="trash" aria-haspopup="dialog" disabled={locked} onclick={()=>{menu.hidePopover();dialog.showModal();}}><Trash />Удалить из Sealify</button>
  </div>
</div>

<dialog class="removeCopy" bind:this={dialog} aria-labelledby="remove-playlist-title" aria-describedby="remove-playlist-detail">
  <h3 id="remove-playlist-title">Удалить «<bdi>{title}</bdi>» из Sealify?</h3>
  <p id="remove-playlist-detail">Удалится только плейлист. Треки останутся в медиатеке.</p>
  <div class="confirmButtons">
    <button class="cancel" onclick={()=>dialog.close()}>Отмена</button>
    <button class="confirm" aria-label="Подтвердить удаление" disabled={locked} onclick={()=>{dialog.close();void remove();}}><Trash />Удалить</button>
  </div>
</dialog>

<style>
  .playlistActions,.confirmButtons{display:flex;align-items:center;gap:.5rem;flex:none}
  .playlistActions{gap:var(--button-gap)}
  .playlistActions>.icon{width:var(--action-size);height:var(--action-size);background:var(--tint)}
  .playlistActions button:enabled:hover,.playlistActions [aria-pressed=true]{background:var(--accent-soft);color:var(--accent-ink)}
  .playlistMenu[popover]{inset:auto;width:16.5rem;max-height:var(--panel-height,70vh)}
  .playlistMenu button{width:100%;justify-content:flex-start;border-radius:.8rem;padding:.8rem .85rem;gap:.75rem;font-size:.94rem;font-weight:650}
  .playlistActions .trash:enabled:hover{background:#e44b5221;color:var(--danger);box-shadow:inset 0 0 0 1px #e44b5250}
  .playlistActions,dialog{--danger:#b32537}
  :global([data-tone=dark]) :is(.playlistActions,dialog){--danger:#ff969d}
  button :global(svg){width:1.2rem;height:1.2rem}
  h3{margin:0;font-size:1.38rem;line-height:1.3;letter-spacing:-.035em;overflow-wrap:anywhere}
  .confirmButtons{justify-content:flex-end;gap:.7rem;margin-top:1.4rem}
  .confirmButtons button{height:2.7rem;padding:0 1.1rem;font-size:.94rem;font-weight:700;border-radius:2rem;background:var(--tint)}
  .confirmButtons button:hover{box-shadow:inset 0 0 0 1px var(--rule)}
  .confirmButtons .confirm{color:white;background:#b32537}
  .confirmButtons .confirm:hover{background:#a11d2d}
</style>
