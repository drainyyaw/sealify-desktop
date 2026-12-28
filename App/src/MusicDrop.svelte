<script lang="ts">
  import { onMount } from 'svelte';
  import { getCurrentWindow } from '@tauri-apps/api/window';
  import FolderInput from '@lucide/svelte/icons/folder-input';
  import type { Session } from './Session.svelte';

  let {player,show}:{player:Session;show:()=>void}=$props();
  let dragging=$state(false);
  const busy=$derived(!!player.importing || player.arranging || !!player.removingLocal);
  onMount(()=>{
    const events=getCurrentWindow().listen<string>('music-drop',({payload})=>{
      dragging=false;
      if(document.querySelector('dialog[open]'))return;
      if(payload==='enter'){dragging=true;return;}
      if(!/^[a-f0-9]{16}$/.test(payload))return;
      if(busy){player.error='Дождитесь окончания импорта и перетащите файлы ещё раз.';return;}
      show();
      void player.addFiles('drop',false,payload);
    });
    return ()=>{void events.then(stop=>stop()).catch(()=>{});};
  });
</script>

{#if dragging}
  <div class="dropMusic" role="status"><div><FolderInput />
    <strong>{busy?'Импорт уже идёт':'Отпустите папки и треки здесь'}</strong>
    {#if !busy}<span>{player.importAsPlaylists?'Каждая папка и ZIP станут отдельными плейлистами. Выбранные файлы соберём вместе.':'Добавим музыку в медиатеку.'}</span>{/if}
  </div></div>
{/if}

<style>
  .dropMusic{position:fixed;inset:0;z-index:2000;display:grid;place-items:center;pointer-events:none;background:#20171766;backdrop-filter:blur(6px)}
  .dropMusic div{display:grid;justify-items:center;gap:.8rem;padding:2.5rem;max-width:min(32rem,85vw);text-align:center;background:var(--card);border-radius:var(--round);outline:2px dashed var(--accent);outline-offset:-9px;box-shadow:var(--panel-shadow)}
  .dropMusic :global(svg){width:3.4rem;height:3.4rem;color:var(--accent-ink)}strong{font-size:1.35rem}span{color:var(--muted);line-height:1.5}
</style>
