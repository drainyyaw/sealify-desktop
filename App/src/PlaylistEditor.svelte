<script lang="ts">
  import { onMount, tick, untrack } from 'svelte';
  import X from '@lucide/svelte/icons/x';
  import Plus from '@lucide/svelte/icons/plus';
  import Check from '@lucide/svelte/icons/check';
  import ListMusic from '@lucide/svelte/icons/list-music';
  import ImagePlus from '@lucide/svelte/icons/image-plus';
  import { automaticCover,playlistCover } from './PlaylistCover';
  import { automaticTitle } from './AutoPlaylist';
  import { trackCount } from './Artists';
  import { artistLabel } from './UploadCredit';
  import { trackImage } from './Artwork';
  import PlayCount from './PlayCount.svelte';
  import type { Session, Song } from './Session.svelte';
  import { entryId, PlaylistDraft } from './Shelves.svelte';
  import { downloadsTitle, formatTime } from './Player';
  import { emptyFilters,trackView } from './TrackFilters';
  import TrackFilters from './TrackFilters.svelte';

  let {player,open,inline,createPlaylist}:{player:Session;open:(key:string)=>void;inline?:PlaylistDraft;createPlaylist:(songs:Song[])=>void}=$props();
  const shelves=$derived(player.playlists.shelves);
  const draft=untrack(()=>{
    if(inline)return inline;
    const editor=shelves.editor!;
    return new PlaylistDraft(editor,editor.key?shelves.data.details[editor.key]:undefined);
  });
  const initialSongs=untrack(()=>draft.key?[]:draft.selected);
  const styling=!!draft.key&&!draft.key.startsWith('personal:');
  let fileInput=$state<HTMLInputElement>()!;
  async function upload(el:HTMLInputElement){
    const file=el.files?.[0];el.value='';
    if(!file||draft.reading)return;
    draft.reading=true;draft.error='';
    try{draft.cover=await playlistCover(file);}
    catch(e){draft.error=e instanceof Error?e.message:String(e);}
    finally{draft.reading=false;}
  }
  function addTags(){
    const next=draft.tags.slice();
    for(const part of draft.input.split(/[,;]+/)){
      const tag=part.trim().replace(/^#+/,'').trim();
      if(!tag||next.some(t=>t.toLowerCase()===tag.toLowerCase()))continue;
      if(tag.length>32||next.length>=10){draft.error='Можно добавить до 10 меток по 32 символа.';return false;}
      next.push(tag);
    }
    draft.tags=next;draft.input='';draft.error='';return true;
  }
  const missing=$derived(shelves.data.personal.find(p=>p.key===draft.key)?.tracks.filter(t=>!player.songById(entryId(t)))??[]);
  let dialog=$state<HTMLDialogElement>()!;
  let discardDialog=$state<HTMLDialogElement>()!;
  let nameInput=$state<HTMLInputElement>()!;
  const preview=$derived(draft.cover??draft.artwork??draft.selected[0]?.artwork);
  const suggested=$derived(!draft.key && !draft.pick && draft.selected.length && draft.selected.every(t=>t.local!==undefined) ? automaticTitle(draft.selected) : '');
  const picked=$derived(new Set(draft.selected.map(s=>s.id)));
  const duration=$derived(draft.selected.reduce((sum,t)=>sum+(t.durationMs??0),0));
  const library=$derived.by(()=>{
    const seen=new Set<string>();
    return [...initialSongs,...player.ordered,...player.songs,...draft.selected,...(inline?[]:shelves.editor?.songs??[])].filter(t=>{
      if(!t||t.cloud?.fromLikes||seen.has(t.id))return false;
      seen.add(t.id);return true;
    });
  });
  const view=$derived(trackView(library,draft.filters,player,t=>t));
  const results=$derived(view.items);
  let entries=$state<HTMLDivElement>()!;
  function restart(){draft.limit=50;entries.scrollTop=0;}
  let mounted=false;
  onMount(()=>{
    mounted=true;
    if(!inline)dialog.showModal();
    if(!draft.pick&&!styling&&!document.activeElement?.matches('[role=tab]'))void tick().then(()=>nameInput?.focus({preventScroll:true}));
    return ()=>{mounted=false;};
  });
  function close(){dialog.close();shelves.editor=undefined;}
  function discard(){
    discardDialog.close();shelves.draft=undefined;
    open('');
  }
  function toggle(t:Song){
    draft.selected=picked.has(t.id)?draft.selected.filter(s=>s.id!==t.id):[...draft.selected,t];
  }
  async function save(existing?:string){
    if(shelves.saving||draft.reading||!addTags())return;
    if(suggested && !existing && !draft.title.trim()){
      draft.title=suggested;
      if(!draft.cover){
        draft.reading=true;
        try {draft.cover=await automaticCover(draft.title,draft.selected).catch(()=>undefined);}
        finally {draft.reading=false;}
        if(!mounted)return;
      }
    }
    const info={description:draft.description.trim(),tags:draft.tags,cover:draft.cover};
    if(styling&&draft.key){
      if(await shelves.describe(draft.key,info))close();
      return;
    }
    const list=shelves.data.personal.find(p=>p.key===existing);
    const songs=list?[...player.personalSongs(list),...draft.selected]:draft.selected;
    const unavailable=list?list.tracks.filter(t=>!player.songById(entryId(t))):missing;
    const previous=list??shelves.data.personal.find(p=>p.key===draft.key);
    const known=new Set(previous?.tracks.map(entryId));
    const learning=player.discoverySettings.learning,epoch=player.discoverySettings.epoch;
    const saved=await shelves.save(list?.title??draft.title,songs,existing??draft.key,unavailable,list?undefined:info);
    if(!saved)return;
    if(learning && epoch===player.discoverySettings.epoch){
      const added=songs.filter(t=>!known.has(t.id));
      if(added.length<=12)for(const song of added)player.discoverySettings.react(song,saved.key,'add');
    }
    for(const t of songs)if(t.cloud)player.remember(t.cloud);
    if(inline){
      if(shelves.draft===draft)shelves.draft=undefined;
    }else close();
    if(!draft.pick&&mounted){shelves.scroll=0;open(saved.key);}
  }
</script>

{#if inline}
  <section class="editor composer" aria-label="Создание плейлиста">{@render fields()}</section>
  <dialog class="removeCopy" aria-labelledby="discard-title" bind:this={discardDialog}>
    <h2 id="discard-title">Удалить черновик?</h2>
    <p>Название, оформление и выбор треков не сохранятся.</p>
    <button class="solid" onclick={()=>discardDialog.close()}>Продолжить создание</button>
    <button class="minor" onclick={discard}>Удалить</button>
  </dialog>
{:else}
<dialog class="removeCopy editor" bind:this={dialog} aria-labelledby="edit-title" oncancel={e=>{e.preventDefault();if(!shelves.saving)close();}}>
  <div class="head"><h2 id="edit-title">{draft.pick?'Добавить в плейлист':draft.key?'Изменить плейлист':'Создать плейлист'}</h2>
    <button class="icon" aria-label="Закрыть" disabled={shelves.saving} onclick={close}><X /></button>
  </div>
  {#if draft.pick}
    <button class="solid" disabled={!shelves.ready||shelves.saving} onclick={()=>{close();createPlaylist(draft.selected);}}><Plus />{shelves.draft?'Добавить в черновик':'Новый плейлист'}</button>
    <div class="songs">
      {#each shelves.data.personal as list (list.key)}
        <button class="entry" disabled={shelves.saving} onclick={()=>save(list.key)}>
          {const cover=$derived(shelves.data.details[list.key]?.cover??list.albumCover)}
          {#if cover}<img alt="" referrerpolicy="no-referrer" {...trackImage(list.key,cover,'thumb')} />{:else}<ListMusic />{/if}
          <span class="text"><strong>{list.title}</strong><small>{trackCount(list.tracks.length)}</small></span><Plus />
        </button>
      {/each}
    </div>
    {#if shelves.error}<p role="alert">{shelves.error}</p>{/if}
  {:else}
    {@render fields()}
  {/if}
</dialog>
{/if}

{#snippet fields()}
    <form onsubmit={e=>{e.preventDefault();void save();}}>
      <div class="editorBody" inert={shelves.saving || draft.reading}>
      <div class={['metadata',{glassPanel:!!inline}]}>
      {#if inline}<h2>О плейлисте</h2>{/if}
      <div class="identity">
        <div class="coverBlock">
          <input type="file" accept="image/jpeg,image/png,image/webp" aria-label="Файл обложки" hidden bind:this={fileInput} onchange={e=>upload(e.currentTarget)} />
          <button type="button" class="coverPicker" disabled={draft.reading||shelves.saving} aria-label="Выбрать обложку" title="JPG, PNG или WebP до 12 МБ" onclick={()=>fileInput.click()}>
            {#if preview}<img alt="" referrerpolicy="no-referrer" {...trackImage(draft.key??'new',preview,'card')} />{/if}
            <span><ImagePlus />{draft.reading?'Загрузка…':draft.cover?'Заменить':'Обложка'}</span>
          </button>
          {#if draft.cover}<button class="clearCover" type="button" disabled={draft.reading||shelves.saving} onclick={()=>{draft.cover=undefined;draft.error='';}}>Сбросить обложку</button>{/if}
        </div>
        <div class="fields">
          {#if styling}<strong dir="auto">{draft.title}</strong>{:else}
            <input type="text" bind:this={nameInput} required={!suggested} maxlength="100" placeholder={suggested || 'Название плейлиста'} aria-label="Название плейлиста" bind:value={draft.title} />
          {/if}
          <textarea aria-label="Описание плейлиста" placeholder="Описание плейлиста" maxlength="500" rows="2" bind:value={draft.description}></textarea>
          <div class="tagField">
            <input type="text" aria-label="Метки" placeholder="Жанры и метки через запятую" bind:value={draft.input} maxlength="340"
              onkeydown={e=>{if(!e.isComposing&&['Enter',',',';'].includes(e.key)){e.preventDefault();addTags();}}} />
            <button type="button" aria-label="Добавить метку" disabled={!draft.input.trim()} onclick={addTags}><Plus /></button>
          </div>
        </div>
      </div>
      {#if draft.tags.length}<div class="tags">
        {#each draft.tags as tag (tag)}<button type="button" aria-label="Удалить метку: {tag}" onclick={()=>{draft.tags=draft.tags.filter(t=>t!==tag);draft.error='';}}>{tag}<X /></button>{/each}
      </div>{/if}
      {#if draft.error}<p role="alert">{draft.error}</p>{/if}
      </div>
      {#if !styling}
      <div class="songPanel">
      {#if missing.length}<p>Недоступные файлы ({missing.length}) останутся в плейлисте.</p>{/if}
      <div class="sources">
        {#each [{label:'Любимые',songs:player.favorites},{label:downloadsTitle,songs:player.downloads},{label:'Очередь',songs:player.ordered}] as source}
          <button type="button" class="minor" title="Добавить все: {source.label}" disabled={!source.songs.length} onclick={()=>{draft.add(source.songs);draft.filters=emptyFilters();restart();}}><Plus />{source.label}</button>
        {/each}
        <button type="button" class="minor" disabled={!draft.selected.length} onclick={()=>draft.selected=[]}>Очистить</button>
      </div>
      <TrackFilters bind:filters={draft.filters} label="Поиск треков в медиатеке" total={library.length} found={results.length} ready={player.counts.ready} changed={restart} popularity={view.popularity} />
      <div class="songs" bind:this={entries}>
        {#each results.slice(0,draft.limit) as t (t.id)}
          <button type="button" class="entry" aria-pressed={picked.has(t.id)} onclick={()=>toggle(t)}>
            <img alt="" loading="lazy" referrerpolicy="no-referrer" {...trackImage(t.id,t.artwork,'thumb')} />
            <span class="text"><strong>{t.title}</strong><small>{artistLabel(t.artist,t.cloud)}</small></span><PlayCount {player} id={t.id} popularity={view.popularity} />{#if inline&&t.durationMs}<time>{formatTime(t.durationMs)}</time>{/if}{#if picked.has(t.id)}<Check />{:else}<Plus />{/if}
          </button>
        {/each}
        {#if !library.length}<p>Добавить треки можно позже через меню «…» рядом с песней.</p>{/if}
        {#if results.length>draft.limit}<button type="button" class="minor" onclick={()=>draft.limit+=50}>Показать ещё</button>{/if}
      </div>
      </div>
      {/if}
      </div>
      <div class="bottom"><span aria-live="polite">{styling?'Сохраняется на этом компьютере':trackCount(picked.size)}{#if inline&&duration&&draft.selected.every(t=>t.durationMs)} · {formatTime(duration)}{/if}</span>
        {#if inline}<button type="button" class="minor" disabled={shelves.saving} onclick={()=>draft.dirty?discardDialog.showModal():discard()}>Отмена</button>{/if}
        <button class="solid" disabled={draft.reading||(!draft.title.trim()&&!suggested)||!shelves.ready||shelves.saving}>{shelves.saving?'Сохраняем…':draft.key?'Сохранить':'Создать'}</button>
      </div>
    </form>
  {#if shelves.error}<p role="alert">{shelves.error}</p>{/if}
{/snippet}

<style>
  dialog.editor{width:min(41rem,90vw);max-height:94vh;padding:1.5rem;overflow:auto}
  dialog.editor[open],form{display:flex;flex-direction:column;min-height:0}
  .head,.bottom{flex:none}.editorBody{overflow:auto;overscroll-behavior:contain;padding:2px;min-height:0}
  .editorBody .songs{margin-bottom:0}.editor .sources .minor{margin-left:0}
  .identity{display:grid;grid-template-columns:9.5rem minmax(0,1fr);gap:1.1rem;align-items:center}
  .fields,.coverBlock{display:grid;gap:.52rem;min-width:0}.fields strong{font-size:1.15rem;overflow-wrap:anywhere}
  .coverPicker{aspect-ratio:1;position:relative;overflow:hidden;background:var(--accent-soft);border-radius:var(--round);color:var(--accent-ink)}
  .coverPicker img{position:absolute;inset:0;width:100%;height:100%}.coverPicker span{position:relative;display:flex;flex-direction:column;align-items:center;gap:.45rem;font-size:.9rem;font-weight:700}
  .coverPicker:has(img) span{position:absolute;inset:auto 0 0;justify-content:center;background:linear-gradient(transparent,#000c);padding:1.7rem 0 .7rem;color:white;flex-direction:row}
  .coverPicker:has(img) :global(svg){width:1.1rem}.clearCover{font-size:.8rem;color:var(--accent-ink)}
  .tagField{position:relative}.tagField button{position:absolute;right:.3rem;top:50%;translate:0 -50%;width:2rem;height:2rem;border-radius:50%;background:var(--accent-soft);color:var(--accent-ink)}
  .tagField input{padding-right:2.8rem}.tagField :global(svg){width:1rem}.tags{display:flex;gap:.4rem;flex-wrap:wrap;margin-top:.75rem}
  .tags button{padding:.35rem .72rem;background:var(--accent-soft);color:var(--accent-ink);font-size:.85rem;border-radius:2rem}.tags :global(svg){width:.9rem;height:.9rem}
  textarea{resize:vertical;font:inherit;outline:none;color:inherit;min-height:3.6rem;max-height:8rem}.bottom{margin-top:.9rem}
  .head,.bottom,.sources,.entry{display:flex;align-items:center;gap:.75rem;justify-content:space-between}
  .head{margin-bottom:1rem}.head h2{font-size:1.55rem}.sources{flex-wrap:wrap;gap:.25rem;margin-block:.85rem}
  .sources button{padding:.45rem .5rem;border-radius:1rem;background:var(--tint);font-size:.85rem}
  input,textarea{padding:.64rem .9rem;border:1px solid var(--rule);border-radius:12px;background:var(--tint);width:100%;user-select:text}
  input:focus,textarea:focus{border-color:var(--accent-ink)}.songs{max-height:clamp(7rem,calc(90vh - 32rem),27rem);overflow:auto;margin-block:.85rem}
  .entry{width:100%;padding:.52rem;border-radius:12px;text-align:left}.entry:hover{background:var(--tint)}.entry[aria-pressed=true]{background:var(--accent-soft)}
  .entry .text{flex:1}.entry img{width:2.8rem;height:2.8rem;border-radius:8px}.bottom span,p{color:var(--muted);font-size:.91rem}.bottom .solid{height:2.7rem}
  @media(max-height:650px){dialog.editor{padding:1rem}.identity{grid-template-columns:8.4rem minmax(0,1fr)}.sources{margin-block:.55rem}.head{margin-bottom:.6rem}.fields{gap:.4rem}input,textarea{padding-block:.48rem}.songs{max-height:20vh}.editorBody .songs{max-height:none}.bottom{margin-top:.6rem}.editorBody p{margin-block:.45rem}}
  .composer :global(.trackFilters){margin:0}
  .composer,.composer form{display:flex;flex-direction:column;min-height:0;flex:1}
  .composer .editorBody{flex:1;display:grid;grid-template-columns:minmax(0,39fr) minmax(0,61fr);gap:clamp(1rem,2.5vw,3rem);overflow:visible;padding:0}
  .composer .metadata,.composer .songPanel{min-width:0;min-height:0;overflow:auto}
  .composer .metadata{padding:clamp(1rem,1.6vw,2rem);overscroll-behavior:contain;container-type:inline-size}
  .metadata h2{font-size:1.28rem;margin-bottom:1rem}
  .composer .identity{grid-template-columns:minmax(0,1fr);gap:1rem}
  .composer .coverBlock{justify-items:center}.composer .coverPicker{width:min(100%,clamp(8rem,19vh,15rem));border:1px dashed color-mix(in srgb,var(--accent-ink) 42%,transparent);border-radius:var(--round)}
  .composer .coverPicker:has(img){border:none;box-shadow:var(--panel-shadow)}.composer .coverPicker:hover{background:var(--tint)}
  .composer .fields>input{font-size:1.05rem;font-weight:700}.composer input,.composer textarea{border-radius:.85rem}
  .composer .tags button{white-space:normal;overflow-wrap:anywhere}.composer .tagField input{font-size:.92rem}
  .composer .songPanel{display:flex;flex-direction:column;gap:.7rem;padding:2px}
  .composer .sources{justify-content:flex-start;gap:.45rem;margin:0}.composer .sources button{padding:.48rem .75rem;gap:.3rem}.composer .sources button:last-child{margin-left:auto;background:none}
  .composer .songs{flex:1;max-height:none;min-height:4rem;overflow:auto;margin:0;scroll-padding-block:.35rem;overscroll-behavior:contain}
  .composer .songs p{text-align:center;margin:1.5rem auto}.composer .entry{gap:.85rem}.composer .entry+.entry{margin-top:.15rem}.composer .entry[aria-pressed=true] :global(svg){color:var(--accent-ink)}
  .composer .entry :global(svg){width:1.26rem;margin-inline:.35rem}.composer time{font-size:.88rem;color:var(--muted);font-variant-numeric:tabular-nums}
  .composer .bottom{border-top:1px solid var(--rule);padding-top:1rem;gap:1.25rem}.composer .bottom span{margin-right:auto;font-weight:680}
  .composer .bottom .solid{min-width:9rem}.composer [role=alert]{color:var(--accent-ink);margin:.5rem 0 0;overflow-wrap:anywhere}
  .composer button:focus-visible{outline:2px solid var(--accent-ink);outline-offset:-2px}
  @media(max-width:940px),(max-height:720px){
    .composer .editorBody{gap:1rem;grid-template-columns:minmax(0,42fr) minmax(0,58fr)}
    .composer .metadata{padding:.85rem}.metadata h2{display:none}.composer .coverPicker{width:min(100%,8.5rem)}
    .composer .sources{gap:.22rem}.composer .sources button{font-size:.81rem;padding:.4rem .5rem}.composer .sources :global(svg){width:1rem;height:1rem}
    .composer .songPanel{gap:.5rem}.composer .identity{gap:.65rem}.composer .bottom{padding-top:.65rem;margin-top:.65rem}
  }
  @media(max-height:650px){
    .composer .identity{grid-template-columns:minmax(0,30%) minmax(0,1fr);align-items:start}.composer .fields{display:contents}
    .composer .coverBlock{grid-row:1/3;align-self:start}.composer .tagField{grid-column:1/-1}.composer .clearCover{font-size:.72rem;white-space:normal}
    .composer .fields>input,.composer textarea,.composer .tagField input{font-size:.88rem;padding-left:.62rem}.composer textarea{min-height:3.8rem}
    .composer .songPanel{gap:.36rem}.composer .entry{padding:.36rem .55rem}.composer .entry img{width:2.45rem;height:2.45rem}
    .composer .bottom{margin-top:.5rem;padding-top:.5rem}.composer .tags{margin-top:.5rem}
  }
</style>
