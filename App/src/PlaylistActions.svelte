<script lang="ts">
  import Pencil from '@lucide/svelte/icons/pencil';
  import Pin from '@lucide/svelte/icons/pin';
  import PinOff from '@lucide/svelte/icons/pin-off';
  import RefreshCw from '@lucide/svelte/icons/refresh-cw';
  import Trash from '@lucide/svelte/icons/trash-2';
  import type {Shelves} from './Shelves.svelte';

  let {shelves,listKey,title,edit,remove,busy=false,refresh,refreshLabel='Обновить по ссылке'}:{
    shelves:Shelves;listKey:string;title:string;edit:()=>void;remove:()=>Promise<void>;busy?:boolean;
    refresh?:()=>void;refreshLabel?:string;
  }=$props();
  let dialog:HTMLDialogElement;
  const pinned=$derived(shelves.pins.has(listKey));
  const locked=$derived(!shelves.ready||shelves.saving||busy);
  const pinLabel=$derived(pinned?'Открепить':'Закрепить');
  const mix=$derived(listKey.startsWith('mix:'));
</script>

<div class="playlistActions" role="group" aria-label="Действия с плейлистом">
  {#if refresh}
    <button class="icon" title={refreshLabel} aria-label={refreshLabel} disabled={busy} onclick={refresh}><RefreshCw /></button>
  {/if}
  <button class="icon" title={pinLabel} aria-label={pinLabel} aria-pressed={pinned} disabled={locked} onclick={()=>shelves.pin(listKey)}>
    {#if pinned}<PinOff />{:else}<Pin />{/if}
  </button>
  <button class="icon" aria-label="Изменить" title="Изменить" disabled={locked} onclick={edit}><Pencil /></button>
  <button class="icon trash" title="Удалить из Sealify" aria-label="Удалить из Sealify" aria-haspopup="dialog"
    disabled={locked} onclick={()=>dialog.showModal()}><Trash /></button>
</div>

<dialog class="removeCopy" bind:this={dialog} aria-labelledby="remove-playlist-title" aria-describedby="remove-playlist-detail">
  <h3 id="remove-playlist-title">Удалить «<bdi>{title}</bdi>» из Sealify?</h3>
  <p id="remove-playlist-detail">{mix?'Подборка исчезнет с главной и из медиатеки. Её можно вернуть во «Всех плейлистах».':'Удалится только плейлист. Треки останутся в медиатеке.'}</p>
  <div class="confirmButtons">
    <button class="cancel" onclick={()=>dialog.close()}>Отмена</button>
    <button class="confirm" aria-label="Подтвердить удаление" disabled={locked} onclick={()=>{dialog.close();void remove();}}><Trash />Удалить</button>
  </div>
</dialog>

<style>
  .playlistActions,.confirmButtons{display:flex;align-items:center;gap:.5rem;flex:none}
  .playlistActions button{width:2.7rem;height:2.7rem;background:var(--tint);color:var(--muted);box-shadow:inset 0 0 0 1px var(--rule)}
  .playlistActions button:enabled:hover,.playlistActions [aria-pressed=true]{background:var(--accent-soft);color:var(--accent-ink);box-shadow:inset 0 0 0 1px color-mix(in srgb,var(--accent-ink) 24%,transparent)}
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
  @media(max-width:820px){.playlistActions{gap:.35rem}.playlistActions button{width:2.45rem;height:2.45rem}}
</style>
