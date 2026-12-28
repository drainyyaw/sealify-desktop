<script lang="ts">
  import { onMount, tick, untrack } from 'svelte';
  import ArrowLeft from '@lucide/svelte/icons/arrow-left';
  import AudioLines from '@lucide/svelte/icons/audio-lines';
  import WandSparkles from '@lucide/svelte/icons/wand-sparkles';
  import Zap from '@lucide/svelte/icons/zap';
  import PlayingMeter from './PlayingMeter.svelte';
  import Repeat from '@lucide/svelte/icons/repeat';
  import RepeatEditor from './RepeatEditor.svelte';
  import LineTimingEditor from './LineTimingEditor.svelte';
  import Pencil from '@lucide/svelte/icons/pencil';
  import FolderOpen from '@lucide/svelte/icons/folder-open';
  import Search from '@lucide/svelte/icons/search';
  import Minus from '@lucide/svelte/icons/minus';
  import Plus from '@lucide/svelte/icons/plus';
  import Loader from '@lucide/svelte/icons/loader-circle';
  import Undo from '@lucide/svelte/icons/undo-2';
  import Mic from '@lucide/svelte/icons/mic-vocal';
  import ExternalLink from '@lucide/svelte/icons/external-link';
  import PlatformLogo from './PlatformLogo.svelte';
  import Clipboard from '@lucide/svelte/icons/clipboard-paste';
  import X from '@lucide/svelte/icons/x';
  import type { Session, Song } from './Session.svelte';
  import { trackImage } from './Artwork';
  import { formatTime } from './Player';
  import { sleeveMotion } from './Sleeve';
  import { alignLyrics, atTime, cachedLyrics, conflictingLyrics, editLineTimes, linePosition, lineStarts, lookupLyrics, lyricsQuery, parseSheet, pickLyrics,
    pastedSheet, plainTimeline, providers, storeLyrics, type Page, type Sheet, type TextQuery } from './Lyrics';
  import { viewPage } from './Catalog';
  import { knownCopies } from './Editions';
  import { artistLabel, performers } from './UploadCredit';
  import { descriptionLyrics } from './DescriptionLyrics';
  import { estimateLines, lyricPlan, mapPerformance, sungText, validStarts } from './LyricTiming';
  import type { CloudTrack } from './SoundCloud';

  let {player,song,back,from,showArtist,speed,sleeveIntensity,sync,restoreRepeats}:{player:Session;song:Song;back:()=>void;from:string;showArtist:(t:CloudTrack)=>void;speed:number;sleeveIntensity:number;sync:boolean;restoreRepeats:boolean}=$props();
  let sheet=$state.raw<Sheet>();
  let page=$state.raw<Page>();
  let loading=$state(true), picking=$state(false), following=$state(true), searching=$state(false);
  let removing=$state(false);
  let editing=$state(false), draft=$state(''), genius=$state('');
  let suggestion=$state.raw<Sheet>(), reviewing=$state(false);
  let editor=$state<HTMLTextAreaElement>();
  let message=$state(''), warning=$state(''), artist=$state(''), title=$state('');
  let viewport=$state<HTMLDivElement>(), verse=$state<HTMLDivElement>();
  let height=$state(0), width=$state(0);
  let marking=$state(false), marks=$state.raw<number[]>([]);
  let repeatOrder=$state.raw<number[]>(), manualOrder=$state.raw<number[]>([]);
  let editingLine=$state<number>();
  let aligning=$state(false), preview=$state.raw<Sheet>();
  let estimate=$state<'duration'|'voice'>();
  let unmatched=$state.raw<number[]>();
  let uncertain=$state.raw<number[]>([]);
  let version=0, online=false, disposed=false;
  let saveTimer:number|undefined;
  const active=$derived(player.current?.id===song.id);
  let sleeve:HTMLDivElement;
  let hidden=$state(document.hidden);
  const moving=$derived(active && !!speed && sleeveIntensity>0 && !hidden && player.playing && !player.busy && !!player.volume);
  $effect(()=>{
    if (!moving) return;
    player.frameKey;
    player.seekVersion;
    return sleeveMotion(sleeve,player,speed,sleeveIntensity);
  });
  const timed=$derived(sync && !!page?.lines.length);
  const shown=$derived(preview??sheet);
  const sourceText=$derived(shown?.format==='plain' ? plainTimeline(shown.text,shown.order,shown.marks,shown.skipped,shown.source==='soundcloud') : undefined);
  const reading=$derived(!sync && page?.lines.length ? (sourceText?.display ?? page.lines.map(row=>row.content).join('\n')) : page?.plain);
  const words=$derived(!!page?.words && !sheet?.linesOnly);
  const shift=$derived(preview?.shiftMs??sheet?.shiftMs??0);
  const plain=$derived(sourceText?.rows ?? []);
  const savedOrder=$derived(sourceText?.order?.filter((i):i is number=>i!==null));
  const manualRows=$derived(manualOrder.map(i=>sungText(plain[i])));
  const extraRows=$derived.by(()=>{
    const order=(preview??sheet)?.order?.filter((i):i is number=>i!==null)??[];
    return order.length-new Set(order).size;
  });
  const current=$derived(page && timed && active && !hidden ? atTime(page,player.position,shift) : {index:-1,word:-1});
  const index=$derived(marking ? marks.length : current.index);
  const canTime=$derived(sync && plain.length>0 && plain.length<=2000 && plain.every(line=>line.length<=2048));
  const partial=$derived(!!sourceText?.marks?.length && !timed);
  const label=$derived(song.local!==undefined && song.artist===song.format ? 'На компьютере' : song.cloud ? performers(song.cloud) : song.artist);
  const privateTrack=$derived(!!song.cloud?.fromLikes);
  const recording=untrack(()=>song.id);
  const automatic=$derived(lyricsQuery(song,song.cloud && !privateTrack ? [
    active && !player.audioOverride(recording) ? player.playingSource:undefined,player.copySources.get(recording),player.preparedCopies.get(recording),
    song.cloud.editionFile,...(song.cloud.copies ? []:knownCopies(song.cloud))
  ]:[]));
  const canAutoSync=$derived(canTime && !partial && sheet?.format==='plain');
  const vocalId=$derived(active ? player.audioId ?? recording : recording);
  const vocalAvailable=$derived(!privateTrack && !player.widgetId && player.duration<=360000);

  function cancel() {
    version++;
    unmatched=undefined;
    if(aligning) void alignLyrics().catch(()=>{});
    aligning=false;
    if(online) void lookupLyrics(null).catch(()=>{});
    online=false;
  }
  function persist() {
    clearTimeout(saveTimer);
    saveTimer=undefined;
    const saved=sheet;
    if(!saved) return;
    void storeLyrics(recording,saved).catch(()=>{
      if(!disposed && sheet===saved) warning='Не удалось сохранить текст на компьютере.';
    });
  }
  function settings(change:Partial<Sheet>) {
    if(!sheet) return;
    if(online) cancel();
    sheet={...sheet,...change};
    clearTimeout(saveTimer);
    saveTimer=window.setTimeout(persist,240);
  }
  function adjust(value:number) {
    settings({shiftMs:Math.max(-10000,Math.min(value,10000))});
  }
  async function accept(data:Sheet,token:number,save:boolean,timedOnly=false) {
    const parsed=await parseSheet(data);
    if(disposed || token!==version || timedOnly && !parsed.lines.length) return false;
    sheet=parsed.plain && data.format!=='plain' ? {...data,text:parsed.plain,format:'plain',fallback:undefined} : data;
    page=parsed;
    preview=undefined;
    editingLine=undefined;
    repeatOrder=undefined;
    manualOrder=[];
    estimate=undefined;
    unmatched=undefined;
    uncertain=[];
    following=true;
    marking=false;
    marks=[];
    removing=false;
    searching=false;
    editing=reviewing=false;
    if(data.source==='soundcloud' || data.source==='genius' || data.manual || parsed.lines.length || data.source==='file' || data.source==='paste') suggestion=undefined;
    genius=draft='';
    message=warning='';
    if(viewport) viewport.scrollTop=0;
    if(save) persist();
    return true;
  }

  function originalOrder() {
    if(!sheet) return [];
    const order=lyricPlan(sheet.text,restoreRepeats,sheet.source==='soundcloud').order;
    if(!order.length) throw Error('Не удалось найти строки песни. Проверьте текст.');
    return order;
  }

  function openRepeats() {
    if(!canAutoSync || !sheet) return;
    cancel();
    warning='';
    try {repeatOrder=savedOrder ?? originalOrder();}
    catch(e) {warning=String(e);}
  }

  async function autoSync(custom?:number[],draftOnly=false,quick=false) {
    if(!sheet || !canAutoSync || !active || aligning || picking) return;
    cancel();
    const token=version;
    const original=sheet;
    const source=vocalId;
    warning='';
    try {
      const input=custom ?? originalOrder();
      const rows=input.map(row=>sungText(plain[row]));
      const canAlign=!draftOnly && vocalAvailable && rows.length>=2 && rows.length<=200;
      if(quick && !canAlign) throw Error('Быстрая разметка доступна для 2–200 строк и записей до 6 минут.');
      const restore=restoreRepeats && !custom && !quick;
      aligning=canAlign;
      let result;
      if(canAlign) {
        try {result=await alignLyrics(source,rows,restore,Math.round(player.duration),quick);}
        catch(e) {
          if(quick || original.marks?.length) throw e;
        }
      }
      if(disposed || token!==version || !active || sheet!==original) return;
      if(source!==vocalId) throw Error('Источник звука изменился. Повторите синхронизацию.');
      if(result===null) {
        if(quick) throw Error('Не удалось выделить голос. Попробуйте полную автосинхронизацию.');
        if(original.marks?.length) {
          warning='Сохранённые метки оставлены. Проверьте «Повторы» или исправьте время строк.';
        } else {
          unmatched=input;
        }
        return;
      }
      if(custom && result?.skipped?.length) throw Error('Вокал не совпал с выбранными строками. Проверьте повторы.');
      const order=mapPerformance(input,result?.order,restore,result?.skipped);
      const skipped=custom ? original.skipped : result?.skipped?.map(i=>input[i]).sort((a,b)=>a-b);
      const unchanged=order.length===plain.length && order.every((row,i)=>row===i && rows[i]===plain[i]);
      const starts=result?.marks ?? estimateLines(unchanged ? original.text : rows.join('\n'),player.duration,player.completeWaveform);
      if(!starts || !validStarts(starts,order.length,player.duration)) throw Error('Не удалось определить время строк. Используйте ручную разметку.');
      const draftSheet={...original,marks:starts,order:unchanged?undefined:order,skipped,shiftMs:0,manual:true};
      const parsed=await parseSheet(draftSheet);
      if(disposed || token!==version || !active || sheet!==original) return;
      preview=draftSheet;
      estimate=!result ? 'duration' : result.estimated ? 'voice' : undefined;
      uncertain=result?.uncertain ?? order.map((_,i)=>i);
      page=parsed;
      following=true;
      if(draftOnly) editingLine=0;
    } catch(e) {
      if(token===version) warning=e instanceof Error ? e.message : String(e);
    } finally {if(token===version) aligning=false;}
  }

  async function upgrade(saved:Sheet,query:TextQuery,token:number) {
    const description=saved.source==='soundcloud';
    const last=description ? saved.geniusCheckedAt:saved.checkedAt;
    if(saved.manual || saved.marks?.length || saved.order?.length || saved.lineEdits?.length || saved.skipped?.length || saved.shiftMs || saved.linesOnly ||
      (!description && (saved.format!=='plain' || !['ovh','lrclib','genius'].includes(saved.source))) || Date.now()-(last??0)<86400000) return;
    online=true;
    try {
      const result=await lookupLyrics(query,!description);
      if(token!==version || sheet!==saved) return;
      if(result && !('genius' in result)) {
        if(description && result.source==='genius' && !conflictingLyrics(saved.text,result.text)) {
          await accept({...result,checkedAt:Date.now()},token,true);
          return;
        }
        if(await accept(result,token,true,true)) return;
      } else if(result && description) {
        genius=result.genius;
        return;
      }
      if(token===version && sheet===saved) {
        markChecked(saved);
      }
    } catch {}
    finally {if(token===version) online=false;}
  }

  function markChecked(saved:Sheet) {
    const checkedAt=Date.now();
    sheet={...saved,checkedAt,...(saved.source==='soundcloud' && {geniusCheckedAt:checkedAt})};
    persist();
  }

  async function load(query?:TextQuery,refresh=false) {
    cancel();
    const token=version;
    loading=true;
    genius=message='';
    try {
      if(!refresh) {
        const saved=await cachedLyrics(recording).catch(()=>null);
        if(token!==version) return;
        if(saved) {
          await accept(saved,token,false);
          if(token===version && query && !privateTrack) {
            loading=false;
            await upgrade(saved,query,token);
          }
          return;
        }
      }
      if(privateTrack || (!query && (song.local!==undefined || !song.cloud))) return;
      const manual=searching;
      online=true;
      const showDescription=manual ? undefined : descriptionLyrics(song).then(async found=>{
        if(!found || disposed || token!==version) return;
        if(!found.automatic) {suggestion=found.sheet;return;}
        await accept(found.sheet,token,true);
        if(token===version) loading=false;
      }).catch(()=>{});
      const {result,error}=query ? await lookupLyrics(query).then(result=>({result,error:''}),err=>({result:null,error:String(err)})) : {result:null,error:''};
      if(token!==version) return;
      if(result && !('genius' in result) && !['plain','instrumental'].includes(result.format)) {
        try {
          if(await accept({...result,...(manual && {manual:true})},token,true,true)) {
            version++;
            online=loading=false;
            return;
          }
        } catch {}
      }
      await showDescription;
      if(token!==version) return;
      if(!manual && sheet?.source==='soundcloud') {
        if(result && 'genius' in result) {
          genius=result.genius;
          return;
        }
        if(result?.source==='genius' && !conflictingLyrics(sheet.text,result.text)) {
          await accept({...result,checkedAt:Date.now()},token,true);
          return;
        }
        if(query && !error) markChecked(sheet);
        return;
      }
      if(error) {message=error;return;}
      if(!result) {message='Уточните исполнителя и название или добавьте свой текст.';return;}
      if('genius' in result) {
        genius=result.genius;
        message='Откройте страницу в браузере, скопируйте текст и вставьте его сюда.';
        return;
      }
      await accept({...result,...(manual && {manual:true}),...(result.format==='plain' && {checkedAt:Date.now()})},token,true);
    } catch(e) {if(token===version) message=e instanceof Error ? e.message : String(e);}
    finally {if(token===version) {online=false;loading=false;}}
  }

  function openSource(url:string) {
    void viewPage(url).catch(e=>{if(!disposed) warning=String(e);});
  }

  async function showEditor(review=false) {
    cancel();
    loading=searching=removing=false;
    message=warning='';
    reviewing=review;
    if(review && suggestion) draft=suggestion.text;
    editing=true;
    await tick();
    editor?.focus();
  }

  async function saveDraft() {
    try {
      const data=reviewing && suggestion && draft===suggestion.text ? {...suggestion,manual:true} : pastedSheet(draft);
      await accept(data,version,true);
      suggestion=undefined;
    }
    catch(e){warning=e instanceof Error ? e.message : String(e);}
  }

  async function pick() {
    if(picking) return;
    picking=true;
    try {
      const data=await pickLyrics();
      if(!data || disposed) return;
      cancel();
      loading=false;
      await accept(data,version,true);
    } catch(e){if(!disposed) warning=e instanceof Error ? e.message:String(e);}
    finally {picking=false;}
  }

  function showSearch() {
    cancel();
    loading=false;
    removing=false;
    if(searching) {searching=false;genius=message='';return;}
    artist=automatic?.artist??'';
    title=automatic?.title??'';
    message='';
    searching=true;
  }

  function searchText() {
    const by=artist.trim(), name=title.trim();
    if(loading || !by || !name) return;
    const query=automatic?.artist===by && automatic.title===name ? automatic :
      {artist:by,title:name,durationMs:song.durationMs||undefined};
    void load(query,true);
  }

  async function clearText() {
    cancel();
    clearTimeout(saveTimer);
    saveTimer=undefined;
    const token=version;
    try {
      await storeLyrics(recording,null);
      if(disposed || token!==version) return;
      sheet=page=undefined;
      warning=message='';
    } catch {warning='Не удалось удалить сохранённый текст.';}
    finally {removing=false;}
  }

  let attempted='';
  $effect(()=>{
    if (hidden) return;
    const query=automatic;
    const key=JSON.stringify(query??null);
    if(attempted===key || sheet || editing || picking || searching || removing) return;
    attempted=key;
    untrack(()=>void load(query));
  });
  onMount(()=>{
    return ()=>{
      disposed=true;
      cancel();
      if(saveTimer!==undefined) persist();
    };
  });

  function center(animate=true) {
    const row=verse?.children[Math.max(0,index)] as HTMLElement|undefined;
    if(hidden || !viewport || !row || !following) return;
    const top=row.offsetTop+(row.offsetHeight-viewport.clientHeight)/2;
    viewport.scrollTo({top,behavior:animate && document.documentElement.dataset.motion==='on' ? 'smooth':'instant'});
  }
  $effect(()=>{
    const ready=verse && height && width;
    if(ready) untrack(()=>center(false));
  });
  $effect(()=>{
    index;
    if(following && verse) void tick().then(()=>center());
  });
  $effect(()=>{player.seekVersion;following=true;});

  function seek(i:number) {
    if(!active || !page || !timed || player.busy) return;
    player.seek(linePosition(page,i,shift));
    following=true;
  }

  function openLineEditor(i=Math.max(0,index)) {
    if(!active || !timed || !page?.lines[i] || aligning || picking || marking) return;
    cancel();
    warning='';
    editingLine=i;
  }
  async function applyLineTimes(times:number[],fixed?:number[]) {
    if(!shown || !page || !active || editingLine===undefined) return;
    const token=version;
    const before=lineStarts(page);
    const edited=editLineTimes(shown,page,times,player.duration);
    const parsed=await parseSheet(edited);
    if(disposed || token!==version || !active) return;
    if(parsed.lines.length!==times.length || lineStarts(parsed).some((t,i)=>t!==times[i])) throw Error('Не удалось применить метки.');
    if(preview) {
      preview=edited;
      uncertain=uncertain.filter(i=>fixed ? !fixed.includes(i) : times[i]===before[i]);
    } else {
      clearTimeout(saveTimer);
      saveTimer=undefined;
      try {await storeLyrics(recording,edited);}
      catch {throw Error('Не удалось сохранить метки на компьютере.');}
      if(disposed || token!==version || !active) return;
      sheet=edited;
    }
    page=parsed;
    following=true;
    editingLine=undefined;
  }

  function startMarking(custom?:number[]) {
    if(!canTime) return;
    cancel();
    try {
      manualOrder=custom ?? savedOrder ?? (partial ? plain.map((_,i)=>i) : originalOrder());
    } catch(e) {warning=String(e);return;}
    marks=partial ? sourceText?.marks??[] : [];
    following=true;
    marking=true;
    message='';
  }
  function stamp() {
    if(!sheet || !marking || !active || player.busy || marks.length>=manualOrder.length) return;
    const ms=Math.round(player.position);
    if(ms<=(marks.at(-1)??-1)){message='Время должно быть позже предыдущей отметки.';return;}
    message='';
    marks=[...marks,ms];
    following=true;
    if(marks.length===manualOrder.length) {
      void accept({...sheet,marks,order:manualOrder,manual:true,shiftMs:0},version,true).catch(()=>warning='Не удалось применить разметку.');
    } else if(!timed) settings({marks,order:manualOrder,manual:true});
  }
</script>

<svelte:document onvisibilitychange={()=>hidden=document.hidden} />

<section class="lyricsPage" aria-label="Текст песни">
  <div class="left">
    <button class="minor goBack" aria-label="Назад" title="Назад · Esc" onclick={back}><ArrowLeft /><span>{from}</span></button>
    <div class="record">
      <div class={['sleeve',{moving}]} bind:this={sleeve}>
        <div class="disc"></div>
        <img alt="" referrerpolicy="no-referrer" fetchpriority="high" {...trackImage(song.id,song.artwork,'large')} />
      </div>
      <div class="songCaption">
        <div class="eyebrow"><PlayingMeter active={player.playing} />{player.paused?'На паузе':player.playing?'Сейчас играет':'Текст песни'}</div>
        <h1 title={song.title} dir="auto">{song.title}</h1>
        {const profile=$derived(song.cloud ?? song.fileMatch?.profile)}
        {#if profile}<button class="performer" title="Профиль: {song.artist}" onclick={()=>profile && showArtist(profile)}>{artistLabel(label,song.cloud)}</button>
        {:else}<p class="performer">{label}</p>{/if}
      </div>
    </div>
    <div class="toolsRow" inert={!!repeatOrder || editingLine!==undefined}>
      <button class="minor" disabled={picking || marking || removing || editing || aligning || !!preview} title="LRC, ESLRC, TTML или TXT" onclick={pick}><FolderOpen />{picking?'Выбор…':'Свой текст'}</button>
      {#if !privateTrack}<button class="minor" disabled={picking || marking || editing || aligning || !!preview} aria-pressed={searching} onclick={showSearch}><Search />Найти</button>{/if}
      {#if sheet && !searching && !marking && !removing && !editing && !aligning && !preview}<button class="minor forget" aria-label="Убрать текст" title="Убрать сохранённый текст" disabled={picking} onclick={()=>{cancel();removing=true;}}><X /></button>{/if}
    </div>
  </div>
  <div class="stage">
    {#if editingLine!==undefined && page}
      <LineTimingEditor {player} {page} initial={editingLine} {shift} {uncertain} preview={!!preview} draft={!!preview && estimate==='duration'}
        close={()=>editingLine=undefined} apply={applyLineTimes} />
    {:else if repeatOrder}
      <RepeatEditor rows={plain} initial={repeatOrder} close={()=>repeatOrder=undefined} autoAvailable={!!player.duration || vocalAvailable}
        apply={(order,manual)=>{repeatOrder=undefined;if(manual) startMarking(order);else void autoSync(order);}} />
    {:else if editing}
      <form class="editor" onsubmit={e=>{e.preventDefault();if(draft.trim()) void saveDraft();}}>
        <div class="row"><h2>{reviewing?'Из описания SoundCloud':'Вставить текст'}</h2><button class="icon" type="button" aria-label="Закрыть редактор" onclick={()=>{if(reviewing) draft='';editing=reviewing=false;warning='';}}><X /></button></div>
        <textarea bind:this={editor} aria-label="Строки для этой песни" placeholder="Вставьте текст или LRC с таймкодами (Ctrl+V)" spellcheck="false" bind:value={draft}></textarea>
        <small>{sheet?'При сохранении текущий текст и его метки будут заменены.':'Текст сохранится на этом компьютере. Метки времени можно добавить позже.'}</small>
        <div class="row"><button class="solid" type="submit" disabled={!draft.trim()}>Сохранить текст</button>
          {#if genius}<button class="minor" type="button" onclick={()=>openSource(genius)}><PlatformLogo source="genius" />Genius <ExternalLink /></button>{/if}
        </div>
      </form>
    {:else if removing}
      <div class="missing">
        <h2>Убрать текст?</h2><p>Текст и метки времени удалятся из Sealify. Песня и исходный файл сохранятся.</p>
        <div class="row"><button class="solid" onclick={()=>removing=false}>Отмена</button><button class="minor" onclick={clearText}>Убрать текст</button></div>
      </div>
    {:else if searching}
      <form onsubmit={e=>{e.preventDefault();searchText();}}>
        <div class="row"><h2>Найти текст</h2><button class="icon" type="button" aria-label="Закрыть поиск текста" onclick={showSearch}><X /></button></div>
        <label>Исполнитель<input type="text" bind:value={artist} maxlength="250" autocomplete="off" /></label>
        <label>Название трека<input type="text" bind:value={title} maxlength="250" autocomplete="off" /></label>
        {#if !message}<small>Длительность сверяется в Sealify. {sheet?'Найденный текст заменит сохранённый.':''}</small>{/if}
        <div class="row"><button class="solid" type="submit" disabled={loading || !artist.trim() || !title.trim()}>{#if loading}<Loader class="spin" />Ищем…{:else}<Search />Найти текст{/if}</button>
          <button class="minor" type="button" onclick={()=>showEditor()}><Clipboard />Вставить текст</button>
        </div>
        {#if message}<small role="status">{message}</small>{/if}
        {#if suggestion}<button class="minor" type="button" onclick={()=>showEditor(true)}>Проверить текст из описания</button>{/if}
          {#if genius}<button class="minor" type="button" onclick={()=>openSource(genius)}><PlatformLogo source="genius" />Открыть Genius <ExternalLink /></button>{/if}
      </form>
    {:else if loading || !page || sheet?.format==='instrumental'}
      <div class="missing" role="status">
        {#if loading}<Loader class="spin" /><h2>Ищем текст…</h2>
        {:else}
          <Mic /><h2>{suggestion?'Похоже на текст песни':genius?'Текст найден на Genius':sheet?.format==='instrumental'?'Инструментальная запись':'Текста пока нет'}</h2>
          <p>{suggestion?'Нашли строки в описании SoundCloud. Проверьте, что текст полный, и уберите лишнее перед сохранением.':message || (genius?'Откройте страницу в браузере и вставьте текст сюда.':privateTrack?'Для лайков SoundCloud можно добавить текст вручную.':'Добавьте файл через «Свой текст» или вставьте строки прямо в плеер.')}</p>
          <div class="row choicesRow">
            {#if suggestion}<button class="solid" onclick={()=>showEditor(true)}>Проверить текст из описания</button>{/if}
            {#if genius}<button class="solid" onclick={()=>openSource(genius)}><PlatformLogo source="genius" />Открыть Genius <ExternalLink /></button>{/if}
            <button class={genius || suggestion?'minor':'solid'} onclick={()=>showEditor()}><Clipboard />Вставить текст</button>
            {#if message && automatic && !genius && !suggestion}<button class="minor" onclick={()=>load(automatic,true)}>Повторить поиск</button>{/if}
          </div>
        {/if}
      </div>
    {:else if sheet}
      <div class="row toolbar">
        {#if aligning}
          <span role="status">Проверяем вокал и паузы…</span><button class="minor" onclick={cancel}>Отмена</button>
        {:else if preview}
          <span class="previewKind" role="status" title={preview.skipped?.map(i=>plain[i]).join('\n') ?? (estimate==='voice'?'Начало и паузы по голосу. Проверьте примерные строки.':estimate==='duration'?'Черновик по длительности и длине строк. Время вокала не подтверждено.':undefined)}>{estimate==='duration'?'Примерные метки':estimate==='voice'?'По голосу ≈':'По вокалу'}{#if extraRows} · +{extraRows}{/if}{#if preview.skipped?.length} · пропущено: {preview.skipped.length}{/if}</span>
          <button class="minor" onclick={()=>sheet && accept(sheet,version,false)}>Отмена</button>
          <button class="minor saveMarks" onclick={()=>preview && accept(preview,version,true)}>Сохранить метки</button>
        {:else if marking}
          <span>Строка {Math.min(marks.length+1,manualRows.length)} из {manualRows.length}</span>
          <button class="minor" aria-label="Отменить отметку" disabled={!marks.length} onclick={()=>{marks=marks.slice(0,-1);if(!timed)settings({marks,order:manualOrder});message='';following=true;}}><Undo />Назад</button>
          <button class="minor" onclick={()=>{marking=false;message='';if(viewport)viewport.scrollTop=0;}}>{timed?'Отмена':'Закрыть'}</button>
        {:else if timed}
          <div class="modes" role="group" aria-label="Подсветка">
            <button aria-pressed={!words} onclick={()=>settings({linesOnly:true})}>По строкам</button>
            <button aria-pressed={words} disabled={!page.words} title={page.words?'Подсветка слов':'Нет отдельных меток времени для слов'} onclick={()=>settings({linesOnly:false})}>По словам</button>
          </div>
          <div class="offset" role="group" aria-label="Сдвиг текста">
            <button class="icon" disabled={shift<=-10000} aria-label="Показать на 0,1 секунды раньше" title="Раньше на 0,1 с" onclick={()=>adjust(shift-100)}><Minus /></button>
            <button class="value" title="Сбросить сдвиг текста" onclick={()=>adjust(0)}>{shift>0?'+':''}{(shift/1000).toFixed(1).replace('.',',')} с</button>
            <button class="icon" disabled={shift>=10000} aria-label="Показать на 0,1 секунды позже" title="Позже на 0,1 с" onclick={()=>adjust(shift+100)}><Plus /></button>
          </div>
        {:else}
          <h2 class={{withSync:canAutoSync}}>Текст песни</h2>
          {#if canAutoSync}
            <button class="minor autoSync" disabled={picking || !active || (!player.duration && !vocalAvailable)} onclick={()=>autoSync()}
              title={vocalAvailable?'Сверить текст с записью и выделенным вокалом, проверить паузы и повторы':player.duration?'Рассчитать примерные метки по длительности трека и длине строк':'Ожидаем длительность трека'}>
              <WandSparkles aria-hidden="true" />Автосинхронизация
            </button>
          {/if}
          {#if canTime}<button class="minor" onclick={()=>startMarking()}><AudioLines />{partial?'Продолжить разметку':'Разметить строки'}</button>{/if}
        {/if}
      </div>
      <div class={['viewport',{synced:timed || marking}]} role="region" aria-label="Строки песни" bind:this={viewport} bind:clientHeight={height} bind:clientWidth={width}
        onwheel={()=>following=false} ontouchmove={()=>following=false}>
        {#if timed || marking}
          <div class="verse" bind:this={verse} style:padding-block="{height/2}px">
            {#if marking}
              {#each manualRows as line,i}<p class="line" aria-current={index===i?'true':undefined} dir="auto">{line}</p>{/each}
            {:else}
              {#each page.lines as line,i}
                <button class={['line',{uncertain:uncertain.includes(i),rest:!line.content}]} dir="auto" aria-current={index===i?'true':undefined}
                  title={(uncertain.includes(i)?'Проверьте начало строки · ':'')+formatTime(linePosition(page,i,shift))+' · ПКМ — изменить время'} disabled={!player.duration || player.busy} onclick={()=>seek(i)}
                  oncontextmenu={e=>{e.preventDefault();openLineEditor(i);}}>
                  {#if words && index===i && line.wordTimestamps}
                    {#each line.wordTimestamps as w,j}<span class={{sung:j<current.word,now:j===current.word}}>{w.content}</span>{/each}
                  {:else}{line.content || '···'}{/if}
                </button>
              {/each}
            {/if}
          </div>
        {:else}<p class="plain" dir="auto">{reading}</p>{/if}
      </div>
      <div class={['row bottom',{recovery:!!unmatched && sync}]}>
        {#if timed && !marking && !aligning}
          <button class="minor editTimes" aria-label="Исправить метки" title="Исправить метки · ПКМ по строке" disabled={picking} onclick={()=>openLineEditor()}><Pencil /><span>Исправить метки</span></button>
        {/if}
        {#if unmatched && sync}
          <small role="status">Не удалось сверить слова с вокалом.</small>
          <button class="minor draftTimes" disabled={!player.duration || picking || !active} onclick={()=>autoSync(unmatched,true)} title="Расставить примерные метки по длительности и открыть редактор"><Pencil />Создать черновик</button>
          <button class="icon" aria-label="Скрыть сообщение" onclick={()=>unmatched=undefined}><X /></button>
        {:else if marking}
          <button class="solid" disabled={player.busy} onclick={stamp}>Отметить · {formatTime(player.position)}</button>
          <small>{message || 'Нажимайте в начале каждой строки'}</small>
        {:else if preview && uncertain.length}
          <button class="minor reviewMarks" title="Перейти к следующей неточной метке" onclick={()=>seek(uncertain.find(i=>i>index) ?? uncertain[0])}>Проверить метки: {uncertain.length}</button>
        {:else if timed && !following}
          <button class="minor" onclick={()=>following=true}><AudioLines />К текущей строке</button>
        {:else}
          {#if canAutoSync && !aligning && !preview}
            {#if vocalAvailable}
              <button class="minor quickSync" aria-label="Быстро" disabled={picking || !active} onclick={()=>autoSync(undefined,false,true)} title="Быстро оценить время строк по голосу и паузам без распознавания слов"><Zap /><span>Быстро</span></button>
            {/if}
            <button class="minor repeats" disabled={picking} onclick={openRepeats} title="Добавить повтор строки или припева"><Repeat />Повторы</button>
            {#if timed}<button class="minor recalculate" onclick={()=>autoSync()} disabled={picking || !active} title="Заново сопоставить исходный текст с вокалом">Пересчитать</button>{/if}
          {:else if suggestion && !timed && !aligning && !partial}<button class="minor" onclick={()=>showEditor(true)}>Из описания SoundCloud</button>
          {:else if !timed || aligning}<small>{!sync?'Режим чтения':aligning?'Анализ вокала':'Без синхронизации'}</small>{/if}
          {#if sync && sheet.marks?.length && !preview && !aligning}<button class="minor" onclick={()=>{if(timed) startMarking();else settings({marks:[],order:undefined,skipped:undefined});}}>{timed?'Разметить заново':'Сбросить метки'}</button>{/if}
        {/if}
        {#if !marking && !(unmatched && sync) && !(canAutoSync && timed && following && !preview)}
          {#if sheet.origin}<button class="minor sourceName" title="Открыть источник в браузере" onclick={()=>sheet?.origin && openSource(sheet.origin)}><PlatformLogo source="genius" />Genius <ExternalLink /></button>
          {:else if genius && sheet.source==='soundcloud'}<button class="minor sourceName" title="Текст из описания SoundCloud · Открыть Genius" onclick={()=>openSource(genius)}>Из описания · Genius <ExternalLink /></button>
          {:else}<small class="sourceName" title={page.author ?? providers[sheet.source]}>{providers[sheet.source]}{page.author?' · '+page.author:''}</small>{/if}
        {/if}
      </div>
    {/if}
    {#if warning}<div class="warning" role="status">{warning}<button class="icon" aria-label="Скрыть сообщение" onclick={()=>warning=''}><X /></button></div>{/if}
  </div>
</section>

<style>
  .lyricsPage{display:grid;height:100%;min-height:0;grid-template-columns:38% minmax(0,1fr);column-gap:7%;padding-inline:max(0px,calc((100% - 1360px)/2));position:relative;isolation:isolate}
  .left,.stage{display:grid;grid-template-rows:2.9rem minmax(0,1fr) 2.9rem;min-width:0;min-height:0;padding-block:clamp(10px,2.7vh,38px) 1rem;position:relative}
  .goBack{justify-self:start;max-width:100%}.goBack span,h1,.performer,.sourceName{overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
  .record{min-width:0;align-self:center;padding-left:4%}
  .sleeve{width:min(87%,42vh,calc(100dvh - var(--top) - var(--bottom) - 16rem));aspect-ratio:1;position:relative;isolation:isolate}
  .sleeve.moving{will-change:transform}
  .sleeve:not(.moving){transition:transform var(--quick) ease-out}
  .sleeve img{width:100%;height:100%;border-radius:6%;box-shadow:0 20px 44px -12px #3624294d,0 3px 8px #2914131f}
  .disc{position:absolute;z-index:-1;inset:4% -13% 4% auto;aspect-ratio:1;border-radius:50%;background:repeating-radial-gradient(circle,transparent 0 2px,#fff2 2px 2.5px),conic-gradient(#191514,#544944,#201b1b,#171513,#554948,#191514);box-shadow:0 10px 24px #37232024}
  .songCaption{margin-top:clamp(12px,3.8vh,42px)}.eyebrow{color:var(--accent-ink);letter-spacing:.09em}.eyebrow :global(svg){height:1.2em}
  h1{font-size:clamp(22px,3vw,44px);letter-spacing:-.052em;line-height:1.35;margin:.26em 0 .1em}
  .performer{display:block;text-align:left;max-width:100%;font-size:1.13rem;color:var(--muted)}button.performer:hover{color:var(--accent-ink);text-decoration:underline}
  .toolsRow,.row,.modes,.offset,.warning{display:flex;align-items:center}.toolsRow{gap:1.3rem}.toolsRow button{height:100%}.forget{width:2rem;flex:none}.forget:hover{color:var(--accent)}
  .row{justify-content:space-between;gap:.6rem;min-width:0}.modes{padding:4px;border-radius:24px;background:var(--panel-surface);box-shadow:var(--panel-shadow)}
  .modes button{font-size:.92rem;font-weight:680;padding:.6em 1em;border-radius:18px;letter-spacing:-.015em}
  .modes button[aria-pressed=true]{background:#302923;color:#fffaf5}
  :global(:root[data-tone=dark]) .modes button[aria-pressed=true]{background:#383838;color:var(--accent-ink)}
  .offset{color:var(--muted);font-variant-numeric:tabular-nums}.offset .icon{width:2.25rem;height:2.25rem}.value{width:4.65em;font-size:.95rem}.value:hover{color:var(--accent-ink)}
  .viewport{min-height:0;overflow:auto;overscroll-behavior:contain;margin-block:1rem;overflow-anchor:none}
  .synced{scrollbar-width:none;mask-image:linear-gradient(transparent,black 18%,black 82%,transparent)}
  :global(:root[data-tone=dark]) .synced{mask-image:none}
  .verse{position:relative;display:grid;gap:clamp(12px,3.2vh,36px);padding-inline:5px;overflow-wrap:anywhere}
  .line{white-space:pre-wrap;display:block;min-width:0;text-align:start;font-size:clamp(22px,min(3.04vw,5.35vh),46px);line-height:1.27;letter-spacing:-.045em;font-weight:780;transform-origin:left center;transform:scale(.88);color:color-mix(in srgb,currentColor 48%,transparent);transition:transform var(--reveal) var(--ease),color var(--smooth)}
  .line:dir(rtl){transform-origin:right center}.line:hover{color:var(--muted)}.line[aria-current]{transform:scale(1);color:inherit}
  .line span{transition:color var(--quick)}.sung{color:var(--accent-ink)}.now{color:var(--accent)}
  :global(:root[data-tone=dark]) .line{transition-property:transform}
  :global(:root[data-tone=dark]) .line span{transition:none}
  .plain{white-space:pre-wrap;overflow-wrap:anywhere;line-height:1.65;font-size:clamp(18px,1.7vw,30px);font-weight:650;letter-spacing:-.025em;user-select:text}
  .bottom{font-size:.95rem;color:var(--muted)}small{font-size:.92em;line-height:1.45}.sourceName{margin-left:auto;min-width:0;max-width:54%}.bottom .solid{height:2.6rem;padding-inline:1rem}
  .stage{container-type:inline-size}
  .saveMarks,.autoSync,.reviewMarks,.draftTimes{color:var(--accent-ink)}
  .recovery{gap:.6rem}.recovery small{min-width:0;line-height:1.2}.recovery .icon{width:2rem;height:2rem}.draftTimes{margin-left:auto;flex:none}
  .editTimes{color:var(--accent-ink);height:100%;min-width:2rem;flex:none}
  @container(max-width:36rem){.bottom:has(.recalculate) .editTimes span,.bottom:has(.reviewMarks) .editTimes span{display:none}.bottom:has(.editTimes){gap:.4rem}.bottom:has(.editTimes) .minor{font-size:.86rem}}
  @container(max-width:25rem){.bottom:has(.editTimes) .minor:not(.editTimes,.quickSync) :global(svg){display:none}.bottom:has(.editTimes) .minor{font-size:.79rem}.bottom:has(.editTimes){gap:.25rem}}
  .autoSync{margin-left:auto;margin-right:.85rem;height:100%}
  .previewKind{font-weight:650}
  @container(max-width:43rem){.bottom:has(.recalculate) .quickSync span{display:none}.bottom:has(.quickSync) .sourceName{overflow:hidden;white-space:nowrap;text-overflow:ellipsis}}
  @container(max-width:30rem){.bottom:has(.recalculate) .quickSync :global(svg){display:block;flex:none}.bottom:has(.recalculate) .quickSync{padding-inline:.1rem}.bottom:has(.recalculate) .repeats :global(svg),.bottom:has(.recalculate) .editTimes span{display:none}}
  @container (max-width:33rem){.withSync{display:none}.autoSync{margin:0}.toolbar .minor{font-size:.87rem;gap:.35rem}}
  @container (max-width:23rem){.toolbar .minor :global(svg){display:none}.toolbar{gap:.3rem}.previewKind{font-size:.82rem}}
  .line.uncertain{box-shadow:inset 3px 0 var(--accent);padding-left:.55em}
  form,.missing{grid-row:1/-1;align-self:center;display:grid;gap:1.15rem;justify-items:start;max-width:29rem;line-height:1.5;color:var(--muted)}
  .choicesRow{gap:1rem;flex-wrap:wrap}.choicesRow :global(svg){width:1.1em;height:1.1em;color:inherit}
  .editor{height:100%;max-width:42rem;grid-template-rows:auto minmax(0,1fr) auto auto}
  textarea{width:100%;height:100%;resize:none;user-select:text;outline:none;font:inherit;font-size:1.1rem;line-height:1.55;caret-color:var(--accent);color:var(--text,#302923);background:var(--card);border:1px solid var(--rule);border-radius:14px;padding:.9rem 1rem}
  textarea:focus{border-color:var(--accent)}
  h2{font-size:clamp(1.25rem,2vw,2rem);letter-spacing:-.04em;color:var(--text,#302923)}.missing>:global(svg){width:2rem;height:2rem;color:var(--accent-ink)}
  form{width:100%}form .row,label,input{width:100%}label{font-size:.86rem}input{display:block;font-size:1.1rem;margin-top:.35rem;padding:.7rem 1rem;background:var(--panel-surface);border:1px solid var(--rule);border-radius:12px;user-select:text;color:var(--text,#302923)}input:focus{border-color:var(--accent)}
  .warning{position:absolute;bottom:1rem;left:0;right:0;justify-content:space-between;background:var(--card);padding:.35rem .85rem;border-radius:12px;box-shadow:var(--panel-shadow);font-size:.9rem}
  @media(max-width:910px){.lyricsPage{grid-template-columns:35% minmax(0,1fr);gap:6%}.modes button{padding-inline:.72em}.offset .icon{width:1.9rem}.toolsRow{gap:.95rem}.bottom,.toolbar{font-size:.87rem}.sleeve{width:min(86%,40vh,calc(100dvh - var(--top) - var(--bottom) - 16rem))}}
  @media(max-height:630px){form,.missing{gap:.6rem}.left,.stage{padding-block:8px}.songCaption{margin-top:12px}.viewport{margin-block:.5rem}.verse{gap:clamp(14px,4.2vh,24px)}}
</style>
