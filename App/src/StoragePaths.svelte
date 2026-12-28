<script lang="ts">
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import Check from '@lucide/svelte/icons/check';
  import Copy from '@lucide/svelte/icons/copy';
  import FolderOpen from '@lucide/svelte/icons/folder-open';
  import HardDrive from '@lucide/svelte/icons/hard-drive';
  import Music from '@lucide/svelte/icons/music';

  const folders = [
    {id:'downloads', label:'Скачанные треки и аудиокэш', icon:Music},
    {id:'cache', label:'Кэш виджетов WebView2', icon:HardDrive},
  ] as const;
  type Folder = typeof folders[number]['id'];
  type Paths = {downloads:string; cache:string|null};
  let paths = $state<Paths>();
  let busy = $state(false);
  let error = $state('');
  let copied = $state<Folder>();
  let timer:number|undefined;

  async function load(open?:Folder) {
    if (busy) return;
    busy=true;
    error='';
    try { paths=await invoke<Paths>('storage_paths',{open}); }
    catch (e) { error=String(e); }
    finally { busy=false; }
  }

  async function copy(folder:Folder, path:string) {
    error='';
    try {
      await navigator.clipboard.writeText(path);
      copied=folder;
      clearTimeout(timer);
      timer=window.setTimeout(()=>copied=undefined,1800);
    } catch { error='Не удалось скопировать путь. Выделите его и нажмите Ctrl+C.'; }
  }

  onMount(()=>{
    void load();
    return ()=>clearTimeout(timer);
  });
</script>

<div class="locations" aria-busy={busy}>
  {#if paths}
    {#each folders as folder (folder.id)}
      {const path=$derived(paths[folder.id])}
      <div class="location" data-folder={folder.id}>
        <folder.icon aria-hidden="true" />
        <div class="details">
          <strong>{folder.label}</strong>
          {#if path}<span class="path" dir="ltr">{path}</span>
          {:else}<small>Папка кэша сейчас недоступна.</small>{/if}
        </div>
        {#if path}
          <button class="copy" title={copied===folder.id ? 'Скопировано' : 'Скопировать путь'}
            aria-label="Скопировать путь: {folder.label}" onclick={()=>void copy(folder.id,path)}>
            {#if copied===folder.id}<Check aria-hidden="true" />{:else}<Copy aria-hidden="true" />{/if}
          </button>
          <button class="open" disabled={busy} title="Открыть в Проводнике"
            aria-label="Открыть папку: {folder.label}" onclick={()=>void load(folder.id)}>
            <FolderOpen aria-hidden="true" />
          </button>
        {/if}
      </div>
    {/each}
  {:else if busy}
    <small>Проверяем папки…</small>
  {/if}
  {#if error}<small role="alert">{error}</small>{/if}
  {#if !busy && (!paths || !paths.cache)}
    <button class="retry" onclick={()=>void load()}>Проверить папки снова</button>
  {/if}
</div>

<style>
  .location{display:flex;align-items:center;gap:.8rem;padding:.45rem 0;min-height:4.65rem}
  .location+.location{border-top:1px solid var(--rule)}
  .location :global(svg){width:1.16rem;color:var(--accent-ink)}
  .details{flex:1;min-width:0;margin-left:.2rem}
  strong{font-size:.95rem;font-weight:650}
  .path,small{display:block;font-size:.8rem;line-height:1.45;color:var(--muted);font-weight:550;margin-top:2px}
  .path{user-select:all;overflow-wrap:anywhere;cursor:text;font: .89rem/1.4 Consolas,monospace}
  button{flex:none;min-height:2.2rem;border-radius:11px;padding:0 .7rem;font-size:.85rem;font-weight:650;gap:.4rem}
  .copy,.open{width:2.45rem;height:2.45rem;padding:0;background:var(--tint)}
  .location button :global(svg){color:var(--muted)}
  .location button:hover :global(svg),.retry{color:var(--accent-ink)}
  .retry{padding:0}
  @media(max-height:700px){.location{min-height:4rem}}
</style>
