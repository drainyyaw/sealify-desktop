<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import X from '@lucide/svelte/icons/x';
  import Check from '@lucide/svelte/icons/check';
  import Loader from '@lucide/svelte/icons/loader-circle';
  import RotateCcw from '@lucide/svelte/icons/rotate-ccw';
  import Link from '@lucide/svelte/icons/link';
  import PlatformLogo from './PlatformLogo.svelte';
  import { audioChoices, sourceFromLink } from './AudioSources';
  import { sourceName, sourceOf } from './Catalog';
  import { formatTime } from './Player';
  import type { Session } from './Session.svelte';
  import type { CloudTrack } from './SoundCloud';
  import type { TrackInfo } from './TrackInfo';

  let {player,item}:{player:Session;item:TrackInfo}=$props();
  let dialog:HTMLDialogElement;
  const initial=untrack(()=>player.audioOverride(item.id));
  let choices=$state.raw<CloudTrack[]>(initial ? [initial] : []);
  let selected=$state.raw<CloudTrack|undefined>(initial);
  let link=$state(''), error=$state('');
  let loading=$state(true), resolving=$state(false), saving=$state(false);
  const changed=$derived(initial?.url!==selected?.url);
  const controller=new AbortController();
  const signal=controller.signal;
  function choose(row?:CloudTrack) {
    selected=row;
    error=link='';
  }
  function close() {
    if(saving) return;
    controller.abort();
    if(player.audioDialog===item) player.audioDialog=undefined;
  }
  function add(row:CloudTrack) {
    if(!signal.aborted && !choices.some(t=>t.url===row.url)) choices=[...choices,row];
  }
  onMount(()=>{
    dialog.showModal();
    const candidates=player.songs.flatMap(s=>s.cloud && !s.cloud.fromLikes ? [s.cloud] : []);
    if(item.id===player.current?.id && player.playingSource) candidates.push(player.playingSource);
    if(item.cloud?.editionFile) candidates.push(item.cloud.editionFile);
    const search=AbortSignal.any([signal,AbortSignal.timeout(12000)]);
    search.addEventListener('abort',()=>loading=false,{once:true});
    void audioChoices(item,candidates,search,add).catch(()=>{}).finally(()=>loading=false);
    return ()=>controller.abort();
  });
  async function resolve() {
    if(resolving || saving || !link.trim()) return;
    resolving=true;
    error='';
    try {
      const row=await sourceFromLink(item,link,signal);
      if(signal.aborted) return;
      if(!row) throw Error();
      choices=[row,...choices.filter(t=>t.url!==row.url)];
      choose(row);
      dialog.querySelector('.sourceChoices')?.scrollTo(0,0);
    } catch {error='Не удалось открыть запись. Проверьте ссылку на отдельный трек или видео.';}
    finally {resolving=false;}
  }
  async function commit() {
    if(!changed || saving || resolving) return;
    saving=true;
    error='';
    try {await player.chooseAudio(item,selected);}
    catch(e) {error=e instanceof Error ? e.message : String(e);return;}
    finally {saving=false;}
    close();
  }
</script>

<dialog class="removeCopy audioSourceDialog" bind:this={dialog} aria-labelledby="audio-heading" oncancel={e=>{e.preventDefault();close();}}>
  <div class="top"><h2 id="audio-heading">Источник звука</h2>
    <button class="icon" aria-label="Закрыть выбор источника" disabled={saving} onclick={close}><X /></button>
  </div>
  <strong class="identity" dir="auto">{item.title} · {item.artist}</strong>
  <p>Изменится только воспроизведение этого трека во всех плейлистах. Карточка и скачанный файл сохранятся.</p>
  <div class="sourceChoices" role="group" aria-label="Записи">
    <button class="choice" aria-pressed={!selected} disabled={saving || resolving} onclick={()=>choose()}>
      <RotateCcw /><span><b>По умолчанию</b><small>{player.offline.has(item.id)?'Скачанная копия':item.cloud ? sourceName(item.cloud)+' · настройки плеера':'Настройки плеера'}</small></span>
      {#if !selected}<Check />{/if}
    </button>
    {#each choices as row (row.url)}
      <button class="choice" title={row.url} aria-pressed={selected?.url===row.url} disabled={saving || resolving} onclick={()=>choose(row)}>
        <PlatformLogo source={sourceOf(row)} />
        <span><b>{sourceName(row)}</b><small dir="auto">{row.artist} · {row.title}</small></span>
        <time>{formatTime(row.durationMs!)}</time>
        {#if selected?.url===row.url}<Check />{/if}
      </button>
    {/each}
  </div>
  {#if loading}<small role="status"><Loader class="spin" />Ищем совпадения на других площадках…</small>
  {:else if !choices.length}<small role="status">Совпадений нет. Можно указать ссылку вручную.</small>{/if}
  <form onsubmit={e=>{e.preventDefault();void resolve();}}>
    <label><Link /><input type="text" maxlength="2048" aria-label="Ссылка на запись" placeholder="Ссылка на YouTube, Яндекс Музыку…" bind:value={link} disabled={resolving || saving} oninput={()=>error=''} /></label>
    <button class="minor" disabled={resolving || saving || !link.trim()}>{resolving?'Проверяем…':'Проверить'}</button>
  </form>
  {#if error}<small role="alert">{error}</small>
  {:else if selected && item.durationMs && Math.abs(selected.durationMs!-item.durationMs)>2000}
    <small role="status">Длительность отличается. Сохранённые метки текста могут не совпасть.</small>
  {:else if selected}<small>Для этой записи может потребоваться интернет. Если она недоступна, плеер сообщит об этом.</small>{/if}
  <div class="actions"><button class="minor" disabled={saving} onclick={close}>Отмена</button>
    <button class="solid" disabled={!changed || resolving || saving || !!link.trim()} onclick={commit}>{saving?'Сохранение…':selected?'Применить':'Вернуть по умолчанию'}</button>
  </div>
</dialog>

<style>
  .audioSourceDialog{width:min(34rem,92vw);max-height:92dvh;padding:1.25rem 1.5rem;overflow:auto}
  .audioSourceDialog[open]{display:flex;flex-direction:column;gap:.65rem}
  .top,form,label,.actions,.choice,small[role=status]{display:flex;align-items:center;gap:.65rem}
  .top{justify-content:space-between}h2{font-size:1.35rem;margin:0}
  .identity,.choice small,.choice b{white-space:nowrap;overflow:hidden;text-overflow:ellipsis;display:block}
  .identity{flex:none;color:var(--accent-ink)}.audioSourceDialog p,small,time{color:var(--muted);line-height:1.4;font-size:.87rem;margin:0}
  .sourceChoices{overflow:auto;min-height:4rem;display:grid;gap:.3rem;flex:0 1 auto;grid-template-columns:minmax(0,1fr)}
  .choice{border-radius:14px;text-align:left;padding:.6rem .84rem;gap:.9rem;--logo-size:1.35rem}
  .choice>span{flex:1;min-width:0}.choice:hover{background:var(--tint)}.choice[aria-pressed=true]{background:var(--accent-soft);color:var(--accent-ink)}
  .choice :global(svg),label :global(svg){flex:none;color:var(--accent-ink)}
  form{margin-top:.15rem}label{min-width:0;background:var(--tint);border-radius:12px;padding:.72rem;flex:1}input{width:100%;font-size:.91rem}
  label:focus-within,.choice:focus-visible{box-shadow:inset 0 0 0 2px var(--accent)}
  .audioSourceDialog .minor{margin:0}small[role=alert]{color:var(--accent-ink)}
  .actions{justify-content:flex-end;gap:1.25rem;margin-top:.2rem}
</style>
