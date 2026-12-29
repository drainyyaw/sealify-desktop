<script lang="ts">
  import { onMount,untrack } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import Waves from '@lucide/svelte/icons/waves';
  import X from '@lucide/svelte/icons/x';
  import Play from '@lucide/svelte/icons/play';
  import Square from '@lucide/svelte/icons/square';
  import Repeat from '@lucide/svelte/icons/repeat';
  import RotateCcw from '@lucide/svelte/icons/rotate-ccw';
  import ArrowLeftRight from '@lucide/svelte/icons/arrow-left-right';
  import Link2 from '@lucide/svelte/icons/link-2';
  import Unlink2 from '@lucide/svelte/icons/unlink-2';
  import ChevronDown from '@lucide/svelte/icons/chevron-down';
  import Disc from '@lucide/svelte/icons/disc-3';
  import FlowControls from './FlowControls.svelte';
  import FlowRange from './FlowRange.svelte';
  import FlowScope from './FlowScope.svelte';
  import { effects,incomingMs,spanMs,planFlow,recipe,seconds,stems,isolated,type Analysis,type Recipe,type Stem } from './Flow';
  import { formatTime } from './Player';
  import { trackInfo,type TrackInfo } from './TrackInfo';
  import { trackImage } from './Artwork';
  import { TrackSearch } from './TrackSearch.svelte';
  import { songSearch } from './SearchText';
  import TrackTitle from './TrackTitle.svelte';
  import TrackSort from './TrackSort.svelte';
  import { orderedTracks,type TrackOrder } from './TrackFilters';
  import PopularityBar from './PopularityBar.svelte';
  import PopularityBadge from './PopularityBadge.svelte';
  import { artistLabel } from './UploadCredit';
  import type { Session, PlaybackList } from './Session.svelte';
  import type { CloudTrack } from './SoundCloud';

  let {player,initial,results,playlist,list}:{player:Session;initial:{a?:TrackInfo;b?:TrackInfo};results:CloudTrack[];playlist:TrackInfo[];list?:PlaybackList}=$props();
  const flow=$derived(player.flow);
  let dialog:HTMLDialogElement;
  let a=$state.raw(untrack(()=>initial.a));
  let b=$state.raw(untrack(()=>initial.b));
  let picker=$state<'a'|'b'|undefined>();
  let filter=$state('');
  let order=$state<TrackOrder>();
  let choicesList=$state<HTMLDivElement>()!;
  const search=new TrackSearch(()=>player.savedSources());
  $effect(()=>{search.yandexAccess=player.yandex.musicAccess;});
  search.source=untrack(()=>player.searchSource);
  let dragging=$state(false);
  let previewPosition=$state(0);
  let progressTimer:number|undefined;
  const saved=$derived(a && b && flow.find(a.id,b.id));
  function initialRecipe(){
    return saved ? recipe(saved) : {...recipe(flow.options),fadeInMs:flow.options.durationMs};
  }
  let draft=$state.raw<Recipe>(untrack(initialRecipe));
  const linked=$derived(draft.fadeInMs===undefined);
  let sources=$state.raw<{left:Analysis;right:Analysis}>();
  let outgoing=$state.raw<Analysis>();
  let incoming=$state.raw<Analysis>();
  const wantOut=$derived(isolated(draft.stemOut)),wantIn=$derived(isolated(draft.stemIn));
  const clips=$derived(sources && {
    left:wantOut && outgoing?.token===sources.left.token ? outgoing : sources.left,
    right:wantIn && incoming?.token===sources.right.token ? incoming : sources.right,
  });
  const separating=$derived(!!clips && (wantOut && !clips.left.split || wantIn && !clips.right.split));
  let error=$state('');
  let loading=$state(false);
  let saving=$state(false);
  let preview=$state(false);
  let audible=$state(false);
  let queued=$state(0);
  let loop=$state(false);
  let resume:number|undefined;
  let timer:number|undefined;
  let serial=Promise.resolve();
  let generation=0;
  const available=$derived(a && b && a.id!==b.id && !!player.flowSource(a) && !!player.flowSource(b));
  const plan=$derived(a && b && available ? planFlow(a,b,draft,flow.options,clips?.left,clips?.right) : undefined);
  const candidates=$derived.by(()=>{
    if (!picker) return [];
    const other=picker==='a' ? b : a;
    const all=new Map<string,TrackInfo>();
    const query=songSearch(search.typed ? search.matchedTerm : filter);
    for(const t of [a,b,...playlist,...player.ordered,...player.songs,...results.map(t=>trackInfo(t))]) {
      if (!t || t.id===other?.id || all.has(t.id) || !query.inLibrary(t)) continue;
      if (t.local!==undefined || t.cloud && player.canPlay(t.cloud)) all.set(t.id,t);
    }
    if (search.typed===filter.trim().replace(/\s+/g,' ')) {
      for (const {cloud} of search.results) {
        if (cloud.url!==other?.id && !all.has(cloud.url) && player.canPlay(cloud)) all.set(cloud.url,trackInfo(cloud));
      }
    }
    const rows=[...all.values()];
    return !order && filter.trim() ? query.rank(rows) : rows;
  });
  const choices=$derived(orderedTracks(candidates,order,player));

  function choose(left?:TrackInfo,right?:TrackInfo) {
    search.reset();
    picker=undefined;filter='';
    if (a?.id===left?.id && b?.id===right?.id) return;
    sources=undefined;
    a=left;b=right;
    draft=initialRecipe();
    if (available) restart(); else void stop();
  }
  function change(patch:Partial<Recipe>) {
    draft={...draft,...patch};
    restart();
  }
  function setFade(first:boolean,ms:number){
    const value=Math.max(500,Math.min(12000,Math.round(ms/100)*100));
    if(value!==(first ? draft.durationMs : incomingMs(draft)))change(first || linked ? {durationMs:value} : {fadeInMs:value});
  }
  function reset(){
    draft={...recipe(flow.options),fadeInMs:flow.options.durationMs};
    restart();
  }

  const rangeKey=$derived(`${draft.trimMs}:${draft.cueMs}`);
  $effect(()=>{
    const left=a,right=b;
    void rangeKey;
    error='';loading=false;
    if (!left || !right || !available) {sources=undefined;untrack(()=>void stop());return;}
    loading=true;
    if (dragging) return;
    const r=untrack(()=>draft);
    let cancelled=false;
    const job=window.setTimeout(()=>{
      void flow.analysePair(player,left,right,r).then(data=>{if (!cancelled) sources=data;})
        .catch(()=>{if (!cancelled) {sources=undefined;error='Не удалось прочитать фрагменты. Можно сохранить настройки без прослушивания.';void stop();}})
        .finally(()=>{if (!cancelled) loading=false;});
    },120);
    return ()=>{cancelled=true;clearTimeout(job);};
  });

  const leftSource=$derived(!loading && sources?.left);
  const rightSource=$derived(!loading && sources?.right);
  function prepareStem(source:Analysis,first:boolean) {
    const controller=new AbortController();
    void flow.split(source,controller.signal).then(clip=>{
      if (controller.signal.aborted) return;
      if (first) outgoing=clip; else incoming=clip;
    }).catch(e=>{
      if (!controller.signal.aborted) {error=String(e);void stop();}
    });
    return ()=>controller.abort();
  }
  $effect(()=>{if (preview && wantOut && leftSource) return prepareStem(leftSource,true);});
  $effect(()=>{if (preview && wantIn && rightSource) return prepareStem(rightSource,false);});

  function interrupt() {
    ++generation;
    queued=0;
    clearTimeout(timer);
    clearInterval(progressTimer);
    previewPosition=0;
    if (audible) {
      audible=false;
      serial=serial.then(async()=>{await invoke('flow_preview',{preview:null}).catch(()=>{});});
    }
  }

  function stop() {
    if (!preview) return serial;
    interrupt();
    preview=false;
    serial=serial.then(async()=>{
      if (resume!==undefined && resume===player.frameKey && player.paused) player.toggle();
      resume=undefined;
    });
    return serial;
  }

  function restart(delay=90) {
    interrupt();
    if (clips) error='';
    preview=true;
    const key=generation;
    timer=window.setTimeout(()=>{if (key===generation) queued=key;},delay);
  }

  $effect(()=>{
    const key=queued;
    if (!key || dragging || loading || separating || player.busy) return;
    untrack(()=>{
      queued=0;
      if (key===generation) listen(key);
    });
  });

  function listen(key:number) {
    if (!dialog?.open || !clips || !plan || picker) {void stop();return;}
    const {left,right}=clips;
    const req={first:left.token,second:right.token,start:plan.start-left.offsetMs,cue:plan.cue-right.offsetMs,plan:plan.transition};
    const span=spanMs(req.plan);
    if(req.start<0 || req.cue<0 || req.start+req.plan.durationMs>left.levels.length*10+15 || req.cue+span>right.levels.length*10+15){
      error='Недостаточно звука для предпрослушивания. Измените точки или сократите переход.';
      void stop();
      return;
    }
    error='';
    const play=async()=>{
      if (key!==generation) return;
      audible=true;
      await invoke('flow_preview',{preview:req});
      if (key!==generation) return;
      const started=performance.now();
      clearInterval(progressTimer);
      previewPosition=0;
      progressTimer=window.setInterval(()=>previewPosition=Math.min(1,(performance.now()-started)/span),32);
      timer=window.setTimeout(()=>{
        if (!loop) void stop();
        else serial=serial.then(play).catch(fail);
      },span+50);
    };
    function fail(e:unknown) {
      if (key===generation) {error=String(e);void stop();}
    }
    serial=serial.then(async()=>{
      if (key!==generation) return;
      await flow.prepareBeat(req.plan);
      if (key!==generation) return;
      if (resume===undefined) resume=await player.pauseForPreview();
      if (player.busy || player.playing) throw new Error('Дождитесь загрузки трека.');
      await play();
    }).catch(fail);
  }

  async function save(queue:boolean) {
    if (!a || !b || !plan || saving) return;
    saving=true;
    await stop();
    const stored=await flow.save(a,b,draft,separating ? undefined : clips);
    saving=false;
    if (!stored || !dialog?.open) return;
    if (a.cloud) player.remember(a.cloud);
    if (b.cloud) player.remember(b.cloud);
    if (queue) {
      const first=player.flowSong(a),second=player.flowSong(b);
      if (first && second) {
        if (first.id!==player.current?.id) player.playFrom(first,playlist.some(t=>t.id===first.id)?list:undefined);
        player.repeat=false;
        if (player.upcoming[0]?.id!==second.id) player.next(second.id);
      }
    }
    dialog.close();
  }
  onMount(()=>{
    dialog.showModal();
    return ()=>{search.reset();void stop();};
  });

  const duration=$derived(a?.durationMs || clips?.left.durationMs || 0);
  const length=$derived(b?.durationMs || clips?.right.durationMs || 18000);
  const cut=$derived(Math.max(0,duration-draft.trimMs));
  const shortened=$derived(plan && (plan.transition.durationMs<draft.durationMs || incomingMs(plan.transition)<incomingMs(draft)));
  const setCut=(ms:number)=>change({trimMs:Math.max(0,duration-Math.round(ms))});
  const setCue=(ms:number)=>change({cueMs:Math.min(length,Math.max(0,Math.round(ms)))});
  const stamp=(ms:number)=>`${formatTime(ms)},${Math.floor(ms%1000/100)}`;
</script>

{#snippet cover(item?:TrackInfo)}
  <span class="thumbnail"><Disc />{#if item}<img referrerpolicy="no-referrer" alt="" {...trackImage(item.id,item.artwork,'thumb')} />{/if}</span>
{/snippet}

{#snippet slot(side:'a'|'b',item?:TrackInfo)}
  <button class="slot" data-side={side} aria-label={side==='a' ? 'Выбрать первый трек' : 'Выбрать второй трек'} aria-expanded={picker===side}
    onclick={()=>{stop();search.reset();picker=picker===side ? undefined : side;filter='';}}>
    {@render cover(item)}
    <span class="text"><strong>{item?.title ?? 'Выбрать трек'}</strong><small>{item?.artist ? artistLabel(item.artist,item.cloud) : (side==='a' ? 'Первый трек' : 'Второй трек')}</small></span>
    <ChevronDown />
  </button>
{/snippet}

{#snippet stemPicker(first:boolean)}
  {const selected=$derived((first ? draft.stemOut : draft.stemIn) ?? 'full')}
  <div class={['stems',{first}]} role="group" aria-label={first?'Звук первого трека':'Звук второго трека'}>
    {#each Object.keys(stems) as id}
      {const mode=$derived(id as Stem)}
      <button data-stem={mode} aria-pressed={selected===mode}
        title={first ? `При затухании: ${stems[mode]}` : `При нарастании: ${stems[mode]}`}
        onclick={()=>change(first ? {stemOut:mode} : {stemIn:mode})}>{stems[mode]}</button>
    {/each}
  </div>
{/snippet}

{#snippet fade(first:boolean)}
  {const ms=$derived(first ? draft.durationMs : incomingMs(draft))}
  {const name=$derived(first ? 'Затухание A' : 'Нарастание B')}
  <label class={['fade',{first}]}>
    <span>{first?'Затухание':'Нарастание'}</span>
    <input class="settingRange" type="range" min="500" max="12000" step="100" value={ms}
      aria-label={name} aria-valuetext={seconds(ms)} style:--fill="{(ms-500)/115}%"
      oninput={e=>setFade(first,e.currentTarget.valueAsNumber)} />
    <b>{seconds(ms)}</b>
  </label>
{/snippet}

{#snippet times()}
  <FlowRange title="Конец первого" name="Конец первого трека" mark="var(--deck-a)" max={duration} step="any" value={cut} disabled={!duration}
    display={duration ? stamp(cut) : '—'} start={()=>dragging=true} adjust={setCut} />
  <FlowRange title="Начало второго" name="Начало второго трека" mark="var(--deck-b)" max={length} step="any" value={draft.cueMs}
    display={stamp(draft.cueMs)} start={()=>dragging=true} adjust={setCue} />
{/snippet}

<svelte:window onpointerup={()=>dragging=false} onpointercancel={()=>dragging=false} />
<dialog class="flowEditor flowSurface glassPopup" bind:this={dialog} aria-labelledby="flow-heading" onclose={()=>{stop();flow.editor=undefined;}}>
  <div class="heading"><h2 id="flow-heading"><Waves /> Редактор переходов</h2>
    <button class="icon" aria-label="Закрыть редактор" onclick={()=>dialog.close()}><X /></button>
  </div>
  <div class="body" inert={saving}>
    <div class="pair">
      {@render slot('a',a)}
      <button class="swap icon" aria-label="Поменять треки местами" title="Поменять местами" disabled={!a || !b} onclick={()=>choose(b,a)}><ArrowLeftRight /></button>
      {@render slot('b',b)}
    </div>
    {#if picker}
      <div class="picker">
        <form onsubmit={e=>{e.preventDefault();if (filter.trim()) search.run(filter,true);}}>
          <input type="text" maxlength="200" placeholder="Поиск по очереди и медиатеке" aria-label="Найти трек для перехода" bind:value={filter} oninput={()=>{if (search.term) search.reset();}} />
          <TrackSort bind:order ready={player.counts.ready} changed={()=>choicesList.scrollTop=0} />
          <button type="submit" class="minor" disabled={!filter.trim() || search.loading}>{search.loading ? 'Ищем…' : 'Искать онлайн'}</button>
        </form>
        <PopularityBar bind:order view={choices.popularity} changed={()=>choicesList.scrollTop=0} />
        <div class="list" bind:this={choicesList}>
          {#each choices.items as item (item.id)}
            <button class="choice" onclick={()=>picker==='a' ? choose(item,b) : choose(a,item)}>
              {@render cover(item)}<span class="text"><TrackTitle {item} /><small>{artistLabel(item.artist,item.cloud)}</small></span>
              {#if choices.popularity}<PopularityBadge row={choices.popularity.byId.get(item.id)} selected={order?.source} />{/if}
              <small>{!player.flowSource(item) ? 'Виджет' : item.durationMs ? formatTime(item.durationMs) : ''}</small>
            </button>
          {:else}<p>{search.loading ? 'Ищем доступные записи…' : search.error || (search.term ? 'Ничего не найдено.' : 'Выберите другой запрос или нажмите «Искать онлайн».')}</p>{/each}
        </div>
      </div>
    {:else if a && b}
      {#if !available}
        <p>Виджет SoundCloud поддерживает только изменение громкости. Выберите файл или запись с доступным MP3 для сведения и предпрослушивания.</p>
      {:else}
        <div class="parts">{@render stemPicker(true)}{@render stemPicker(false)}</div>
        <FlowScope {clips} {plan} {loading} {cut} cue={draft.cueMs} {setCut} {setCue} {setFade}
          bind:dragging progress={audible ? previewPosition : undefined} />
        <div class="fades" role="group" aria-label="Длительность для каждого трека">
          {@render fade(true)}
          <button class="linkTimes" aria-label="Связать длительности" aria-pressed={linked}
            title={linked?'Разделить длительности':'Применить время затухания к обоим трекам'}
            onclick={()=>change({fadeInMs:linked ? draft.durationMs : undefined})}>
            {#if linked}<Link2 />{:else}<Unlink2 />{/if}
          </button>
          {@render fade(false)}
        </div>
        <FlowControls value={draft} {change} {times} />
        <div class="summaryLine">
          {#if loading}<span>Обновляем фрагменты…</span>
          {:else if preview && separating}<span role="status">Разделяем вокал и инструментал на компьютере · MDX-Net…</span>
          {:else if plan}<span>{effects[plan.transition.effect]}{plan.transition.preservePitch?' · с сохранением тональности':''} · {seconds(spanMs(plan.transition))} <b>{stamp(plan.start)} → {stamp(plan.cue)}</b>{#if shortened} · По длине треков: {seconds(plan.transition.durationMs)} и {seconds(incomingMs(plan.transition))}{/if}</span>
          {:else}<span>Проверьте длительность и точки перехода.</span>{/if}
          <button onclick={reset}><RotateCcw />Как в настройках</button>
        </div>
      {/if}
    {:else}<p>Выберите два трека, чтобы настроить переход. Прослушивание временно приостановит музыку.</p>{/if}
    {#if error || flow.error}<p role="alert">{error || flow.error}</p>{/if}
  </div>
  <div class="actions" inert={saving || !flow.ready}>
    <button class="audition" aria-pressed={preview} disabled={!preview && (loading || !clips || !plan || player.busy || !!picker)} onclick={()=>preview ? void stop() : restart(0)}>
      {#if preview}<Square />Стоп{:else}<Play />Прослушать{/if}
    </button>
    <button class="icon repeat" aria-label="Повторять фрагмент" aria-pressed={loop} title="Повторять фрагмент" onclick={()=>loop=!loop}><Repeat /></button>
    {#if saved}<button class="minor" onclick={()=>{if(saved) flow.remove(saved);dialog.close();}}>Удалить</button>{/if}
    <button class="minor enqueue" disabled={!plan || !!picker || loading || (preview && separating)} onclick={()=>save(true)}>{a?.id===player.current?.id ? 'Сохранить и в очередь' : 'Сохранить и включить'}</button>
    <button class="solid save" disabled={!plan || !!picker || loading || (preview && separating)} onclick={()=>save(false)}>Сохранить</button>
  </div>
</dialog>

<style>
  .flowEditor.glassPopup{position:fixed;inset:0;margin:auto;width:min(920px,95vw);max-height:96dvh;overflow:hidden;padding:0;--pane-clear:calc(var(--glass-clear)*.15)}
  .flowEditor[open]{display:flex;flex-direction:column}
  dialog::backdrop{background:#30201650;border-radius:var(--window-radius)}
  .heading,h2,.pair,.actions,.summaryLine{display:flex;align-items:center}
  .heading,.actions{flex:none}
  .heading{padding:.9em calc(var(--pad) - .5em) .8em var(--pad);justify-content:space-between}
  h2{gap:.55em;font-size:1.43em;letter-spacing:-.035em}
  h2 :global(svg){color:var(--accent);width:1.06em;height:1.06em}
  .icon{width:2.5em;height:2.5em;color:var(--muted)}
  .icon :global(svg){width:1.32em}
  .body{overflow:auto;overscroll-behavior:contain;padding:0 var(--pad)}
  .pair{gap:.72em;margin-bottom:1em}
  .swap{background:var(--tint)}
  .slot,.choice{flex:1;justify-content:flex-start;min-width:0;text-align:left;padding:.7em .9em;gap:.9em;border-radius:var(--inside)}
  .slot{--channel:var(--deck-a);background:color-mix(in srgb,var(--channel) 6%,transparent);box-shadow:inset 0 0 0 1px color-mix(in srgb,var(--channel) 17%,transparent)}
  .slot[data-side=b]{--channel:var(--deck-b)}
  .fades{display:grid;grid-template-columns:minmax(0,1fr) auto minmax(0,1fr);gap:1em;align-items:center;margin:.65em 0 1.05em}
  .fade{--range-color:var(--deck-b);display:flex;align-items:center;gap:.8em;font-size:.94em;font-weight:710;white-space:nowrap;cursor:pointer}
  .fade.first{--range-color:var(--deck-a)}
  .fade span,.fade b{color:var(--range-color)}
  .fade b{min-width:4.35em;padding:.36em .45em;border-radius:.65em;text-align:center;background:color-mix(in srgb,var(--range-color) 9%,transparent);font-weight:760}
  .fade input{flex:1;min-width:0;--knob:14px;--track:4px}
  .fade input::after{background:var(--range-color);border:2px solid var(--card)}
  .linkTimes{width:2.4em;height:2.4em;color:var(--muted);background:var(--tint);border-radius:50%}
  .linkTimes:hover,.linkTimes[aria-pressed=true]{color:var(--accent-ink);background:var(--accent-soft)}
  .linkTimes :global(svg){width:1.23em;height:1.23em}
  :global(:root[data-tone=dark]) .flowEditor :is(.summaryLine button:hover,.enqueue,.audition,.linkTimes[aria-pressed=true]){color:var(--custom-ink,#ffac8d)}
  .slot:hover,.slot[aria-expanded=true]{background:color-mix(in srgb,var(--channel) 9%,transparent);box-shadow:inset 0 0 0 1px color-mix(in srgb,var(--channel) 28%,transparent)}
  .slot :global(.lucide-chevron-down){width:1.2em;color:var(--muted);transition:rotate var(--quick) var(--ease)}
  .slot[aria-expanded=true] :global(.lucide-chevron-down){rotate:180deg}
  .parts{display:grid;grid-template-columns:repeat(2,minmax(0,1fr));gap:3.94em;margin:-.6em 0 .8em}
  .stems{--color:var(--deck-b);display:grid;grid-template-columns:1fr .86fr 1.32fr;gap:2px;padding:3px;background:var(--tint);border-radius:var(--inside)}
  .stems.first{--color:var(--deck-a)}
  .stems button{font-size:.89em;font-weight:680;min-width:0;min-height:2.2em;color:var(--muted);border-radius:calc(var(--inside) - 3px)}
  .stems button:hover,.stems button[aria-pressed=true]{color:var(--color);background:color-mix(in srgb,var(--color) 11%,var(--card))}
  .stems button[aria-pressed=true]{box-shadow:inset 0 0 0 1px color-mix(in srgb,var(--color) 21%,transparent)}
  @media(max-height:700px){.parts{margin:-.25em 0 .42em}.stems button{min-height:1.8em}}
  @media(max-width:760px){.stems button{font-size:.84em}}
  @media(max-height:575px){.flowEditor .summaryLine{padding-block:.16em}.summaryLine button{padding-block:.25em}}
  .text{margin-right:auto}
  .text :global(strong){font-size:1.04em;letter-spacing:-.01em}
  .text small,small{font-size:.9em;color:var(--muted)}
  .thumbnail{width:3.25em;aspect-ratio:1;display:grid;place-items:center;position:relative;border-radius:9px;overflow:hidden;background:var(--rule);flex:none}
  .thumbnail img{position:absolute;inset:0;width:100%;height:100%;border-radius:inherit}
  .thumbnail :global(img[hidden]){display:none}
  .choice .thumbnail{width:2.55rem}
  .picker form{display:flex;align-items:center;flex-wrap:wrap;gap:.65em;margin-bottom:.6em}
  .picker input{flex:1;background:var(--tint);padding:.85em 1.1em;border-radius:12px}
  .picker input:focus-visible{box-shadow:inset 0 0 0 1px var(--accent)}
  .picker form button{color:var(--accent-ink)}
  .list{overflow:auto;height:min(44vh,400px);padding-bottom:.6em}
  .choice{width:100%}
  .choice:hover{background:var(--tint)}
  .summaryLine{justify-content:space-between;gap:1em;padding:.9em 0;font-size:.91em;color:var(--muted)}
  .summaryLine b{font-weight:650;margin-left:1.25em}
  .summaryLine button{padding:.36em 0;font-weight:650;gap:.45em}
  .summaryLine button:hover{color:var(--accent-ink)}
  .summaryLine :global(svg){width:1.1em;height:1.1em}
  p{padding:.5em 0 1.5em;line-height:1.55;color:var(--muted)}
  [role=alert]{color:var(--accent-ink)}
  .actions{gap:.75em;padding:.9em var(--pad);border-top:1px solid var(--rule);background:var(--tint)}
  .actions .enqueue{margin-left:auto;padding:.5em;color:var(--accent-ink)}
  .enqueue:hover{text-decoration:underline;text-underline-offset:3px}
  .actions .save,.audition{height:2.95em;padding:0 1.5em;font-size:1em;font-weight:730}
  .audition,.repeat[aria-pressed=true]{color:var(--accent-ink);background:var(--accent-soft);border-radius:100px}
  .audition:enabled:hover,.audition[aria-pressed=true]{background:color-mix(in srgb,var(--accent) 22%,transparent)}
  .audition :global(svg){width:1.1em;height:1.1em;fill:currentColor}
  @media(max-width:795px){.actions{gap:.5em}.actions .save,.audition{padding-inline:1.15em}.slot{gap:.7em}}
  @media(max-width:795px){.fades{gap:.5em}.fade{font-size:.88em;gap:.5em}.summaryLine b{margin-left:.45em}}
  @media(max-height:700px){.heading,.actions{padding-block:.42em}.pair{margin-bottom:.55em}.slot{padding-block:.42em}.thumbnail{width:2.75em}.summaryLine{padding-block:.38em}.actions .save,.audition{height:2.6em}.fades{margin:.28em 0 .42em}.linkTimes{width:2.15em;height:2.15em}}
</style>
