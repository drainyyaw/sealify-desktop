<script lang="ts">
  import { invoke } from '@tauri-apps/api/core';
  import Pencil from '@lucide/svelte/icons/pencil';
  import FileDown from '@lucide/svelte/icons/file-down';
  import ImagePlus from '@lucide/svelte/icons/image-plus';
  import Undo from '@lucide/svelte/icons/undo-2';
  import type { Song } from './Session.svelte';
  import type { FileInfo, TagEdits } from './FileMetadata';
  import type { FileIndex } from './FileIndex.svelte';
  import { cleanTags, tagCover, tagDraft } from './TagEditor';

  let {files,song,file}:{files:FileIndex;song:Song;file:FileInfo}=$props();
  let draft=$state<TagEdits>();
  let pending=$state('');
  let error=$state('');
  let status=$state('');
  let confirming=$state(false);
  let picker=$state<HTMLInputElement>();
  const preview=$derived(draft?.cover ?? song.originalArtwork);
  const fields=[['title','Название'],['artist','Исполнитель'],['album','Альбом'],['albumArtist','Исполнитель альбома'],
    ['genre','Жанр'],['composer','Композитор']] as const;

  function clear(){error='';status='';confirming=false;}
  function toggle(){clear();draft=draft?undefined:tagDraft(file);}
  async function perform(label:string,action:()=>Promise<void>){
    if(pending)return;
    clear();pending=label;
    try{await action();}
    catch(reason){error=reason instanceof Error?reason.message:String(reason);}
    finally{pending='';}
  }
  function choose(){
    if(!picker)return;
    const image=picker.files?.[0];
    picker.value='';
    if(image && draft)void perform('Готовим обложку…',async()=>{draft!.cover=await tagCover(image);});
  }
  function save(restore=false){
    void perform('Сохраняем…',async()=>{
      await files.saveTags(song,restore?null:cleanTags(draft!));
      draft=undefined;
      status=restore?'Восстановлены исходные теги и обложка.':'Изменения сохранены в медиатеке.';
    });
  }
  function exportCopy(){
    void perform('Экспортируем…',async()=>{
      const edits=cleanTags(draft ?? tagDraft(file));
      if(await invoke<boolean>('export_import',{id:song.id,edits}))status='Копия с тегами сохранена.';
    });
  }
</script>

<div class="tagEditor" aria-busy={!!pending}>
  {#if !draft}
    <div class="actions">
      <button class="minor edit" disabled={!!pending} onclick={toggle}><Pencil />Редактировать теги</button>
      <button class="minor" disabled={!!pending} onclick={exportCopy}><FileDown />Экспортировать копию</button>
    </div>
    {#if file.edits}<small>Свои теги · Поиск оформления в каталогах приостановлен</small>{/if}
  {:else}
    <form aria-label="Редактор тегов" onsubmit={event=>{event.preventDefault();save();}} oninput={clear}>
      <fieldset disabled={!!pending}>
        <legend>Редактор тегов</legend>
        <small>Изменения сохранятся в Sealify. Исходный файл останется без изменений. Экспорт запишет данные из формы в новую копию.</small>
        <div class="art">
          {#if preview}<img src={preview} alt="Обложка трека" />{/if}
          <div class="actions">
            <input hidden type="file" accept="image/jpeg,image/png,image/webp" bind:this={picker} onchange={choose} />
            <button type="button" class="minor" onclick={()=>picker?.click()}><ImagePlus />{preview?'Заменить обложку':'Добавить обложку'}</button>
            {#if preview}<button type="button" class="minor" onclick={()=>{clear();draft!.cover='';}}>Убрать обложку</button>{/if}
            {#if draft.cover!=null}<button type="button" class="minor" onclick={()=>{clear();draft!.cover=null;}}>Как в файле</button>{/if}
          </div>
        </div>
        <div class="fields">
          {#each fields as [key,label]}
            <label>{label}<input type="text" name={key} dir="auto" bind:value={draft[key]} maxlength={key==='genre'?100:300} required={key==='title'} /></label>
          {/each}
        </div>
        <div class="numbers">
          <label>Год<input type="number" name="year" bind:value={draft.year} min="1000" max="9999" /></label>
          <label>№ трека<input type="number" name="track" bind:value={draft.track} min="1" max="65535" /></label>
          <label>BPM<input type="number" name="bpm" bind:value={draft.bpm} min="1" max="999" /></label>
        </div>
        <label>Комментарий<textarea rows="3" name="comment" dir="auto" bind:value={draft.comment} maxlength="2048"></textarea></label>
        <div class="actions buttons">
          <button class="solid" type="submit">Сохранить</button>
          <button class="minor" type="button" onclick={toggle}>Отмена</button>
          <button class="minor" type="button" onclick={exportCopy}><FileDown />Экспортировать копию</button>
        </div>
        {#if file.edits}
          {#if confirming}
            <small>Удалить все свои теги и вернуть исходную обложку?</small>
            <div class="actions">
              <button class="minor edit" type="button" onclick={()=>save(true)}>Да, восстановить</button>
              <button class="minor" type="button" onclick={clear}>Оставить изменения</button>
            </div>
          {:else}
            <button class="minor restore" type="button" onclick={()=>{clear();confirming=true;}}><Undo />Восстановить исходные теги</button>
          {/if}
        {/if}
      </fieldset>
    </form>
  {/if}
  {#if error}<small role="alert">{error}</small>
  {:else if pending || status}<small role="status">{pending || status}</small>{/if}
</div>

<style>
  .tagEditor{padding:.55rem 0 .85rem;border-bottom:1px solid var(--rule);line-height:1.45}
  form{background:var(--tint);padding:1rem;border-radius:var(--round)}
  fieldset{border:0;min-width:0;margin:0;padding:0}legend{padding:0;font-weight:740}
  .actions,.art{display:flex;gap:.6rem .9rem;align-items:center;flex-wrap:wrap}
  .actions button,.restore{white-space:normal;text-align:left;font-size:.86rem}
  .edit,[role=alert]{color:var(--accent-ink)}
  .solid{height:2.45rem;padding:0 1.1rem}.buttons,.restore{margin-top:.8rem}
  small{display:block;font-size:.84rem;color:var(--muted);margin:.38rem 0}
  .art{margin:.9rem 0}.art .actions{flex:1 1 10rem}.art img{width:5rem;height:5rem;object-fit:contain;border-radius:.6rem;background:var(--tint)}
  .fields,.numbers{display:grid;grid-template-columns:repeat(auto-fit,minmax(min(100%,11rem),1fr));gap:.65rem}
  .numbers{grid-template-columns:repeat(3,minmax(0,1fr));margin:.65rem 0}
  label{display:flex;flex-direction:column;justify-content:end;gap:.22rem;min-width:0;font-size:.84rem;font-weight:650}
  input,textarea{font:inherit;font-size:.91rem;font-weight:550;color:inherit;background:var(--card);border:1px solid var(--rule);border-radius:.62rem;padding:.54rem .55rem;min-width:0;width:100%;user-select:text}
  input:focus,textarea:focus{outline:2px solid var(--accent-ink);outline-offset:1px}textarea{resize:vertical}
</style>
