<script lang="ts">
  import { onDestroy, untrack } from 'svelte';
  import { invoke, isTauri } from '@tauri-apps/api/core';
  import type { Preferences } from './Preferences.svelte';
  import type { Session } from './Session.svelte';
  import { noticeSize, pieceLabels, type Piece, type NoticeAction, type NoticeData, type NoticeClock, type NoticeMessage } from './Notice';
  import { demoCard, demos, demoWave } from './NoticeDemo';

  let {player,preferences,speed,active=$bindable(false),configure}:{player:Session;preferences:Preferences;speed:number;active?:boolean;configure:(piece:Piece)=>void}=$props();
  let card=$state.raw<NoticeData>();
  let example=$state(0);
  let demoPlaying=$state(true);
  let serial=0, announced=-1, previewed=0;
  let previousOptions:NoticeData['options']|undefined;
  let bus:BroadcastChannel|undefined;
  let watchdog:number|undefined;
  let pending=Promise.resolve();
  let shown=0;
  const movingCover=$derived(preferences.notice.shake!=='off' && preferences.notice.strength>0);
  const animating=$derived(!!speed && (preferences.notice.showWave || movingCover));
  $effect(()=>{active=!!card && !card.demo && animating;});
  const clock=$derived.by<NoticeClock>(()=>{
    if (!card) return {playing:false,position:0};
    if (card.demo) return {playing:demoPlaying,position:0,waveform:demoWave};
    if (!animating && !preferences.notice.showWave) return {playing:player.playing,position:0};
    return {playing:player.playing,position:animating?player.position:0,waveform:player.waveform,rhythm:player.rhythm};
  });

  function publish(full:boolean) {
    if (!card || !bus) return;
    const message:NoticeMessage={serial:card.serial,clock};
    if (full) message.card=card;
    bus.postMessage(message);
  }
  function connect() {
    if (bus) return bus;
    const key='sealify-notice-channel';
    const name=sessionStorage.getItem(key) ?? Array.from(crypto.getRandomValues(new Uint8Array(18)),
      byte=>byte.toString(16).padStart(2,'0')).join('');
    sessionStorage.setItem(key,name);
    bus=new BroadcastChannel(name);
    bus.onmessage=({data})=>{
      if (!card) return;
      if (data==='ready') {publish(true);return;}
      if (data?.serial===card.serial && data.action==='configure' && typeof data.piece==='string' && Object.hasOwn(pieceLabels,data.piece)) {
        void invoke('focus_notice_editor').catch(()=>{preferences.noticeError='Откройте настройки уведомлений в плеере.';});
        configure(data.piece);
        return;
      }
      if (data?.serial===card.serial && data.action==='shown') {
        shown=card.serial;
        clearTimeout(watchdog);
        return;
      }
      if (data?.serial===card.serial && ['prev','next','toggle','closed'].includes(data.action)) action(data.action);
    };
    return bus;
  }
  function close() {
    if (!card) return;
    card=undefined;
    clearTimeout(watchdog);
    bus?.postMessage({hide:true});
    if (bus) {
      const channel=bus.name;
      pending=pending.then(()=>invoke<void>('track_notice',{channel,size:null})).catch(()=>{});
    }
  }
  function failed() {
    preferences.noticeError='Не удалось показать уведомление на рабочем столе.';
    close();
  }
  function show(preview=false) {
    const options=preferences.notice;
    const tone=preferences.value.glass.tone;
    const item=player.current;
    if (options.mode==='off' || (!preview && !item)) return close();
    if (!isTauri()) return;
    preferences.noticeError='';
    const content=item && (!preview || options.coverAccent || preferences.noticeMaterial) ? {
      id:item.id,title:item.title,artist:item.artist,artwork:item.artwork,duration:player.duration,color:'#ff7549',demo:false,
      fallbackArtwork:item.artwork!==item.embeddedArtwork ? item.embeddedArtwork : undefined,
    } : demoCard(example,options.look,tone);
    const request=++serial;
    card={...content,color:preferences.noticeColor(content.id)??preferences.value.accent??content.color,
      material:preferences.noticeMaterial,palette:preferences.noticePalette(content.id),
      manual:preferences.accent,serial:request,options,preview,speed,tone};
    pending=pending.then(async()=>{
      if (card?.serial!==request) return;
      const channel=connect().name;
      await invoke<void>('track_notice',{channel,size:noticeSize,scale:options.scale,position:options.position});
      if (card?.serial!==request) return;
      clearTimeout(watchdog);
      watchdog=window.setTimeout(()=>{if(card?.serial===request && shown!==request) failed();},8000);
      publish(true);
    }).catch(error=>{
      console.warn('Не удалось открыть уведомление',error);
      if(card?.serial===request) failed();
    });
  }
  function action(type:NoticeAction) {
    if (type==='closed') return close();
    if (card?.demo) {
      if (type==='toggle') demoPlaying=!demoPlaying;
      else {
        example=(example+(type==='prev'?-1:1)+demos.length)%demos.length;
        show(true);
      }
    } else if (type==='toggle') player.toggle();
    else player.skip(type==='prev'?-1:1);
  }
  $effect(()=>{
    if (!preferences.ready) return;
    const options=preferences.notice;
    const preview=preferences.noticePreview!==previewed;
    const changed=previousOptions!==options;
    const modeChanged=previousOptions?.mode!==options.mode;
    previousOptions=options;
    previewed=preferences.noticePreview;
    const selection=player.selection;
    const ready=!!player.current && !player.busy && (player.playing || player.paused);
    const started=ready && player.playing && selection!==announced;
    if (started) announced=selection;
    const busy=player.busy;
    untrack(()=>{
      if (options.mode==='off') {preferences.noticeError='';close();return;}
      if (started || (ready && options.mode==='always' && (changed || preview))) {
        show();
      } else if (preview) {
        demoPlaying=true;
        show(true);
      } else if (modeChanged || (!ready && !busy && !card?.demo)) {
        close();
      }
    });
  });
  $effect(()=>{
    if(!card)return;
    const tone=preferences.value.glass.tone;
    const manual=preferences.accent;
    const color=preferences.noticeColor(card.id)??preferences.value.accent??(card.demo?demos[example][3]:'#ff7549');
    const item=!card.demo && player.current?.id===card.id ? player.current : undefined;
    const artwork=item ? item.artwork : card.artwork;
    const fallbackArtwork=item ? (artwork!==item.embeddedArtwork ? item.embeddedArtwork : undefined) : card.fallbackArtwork;
    const material=preferences.noticeMaterial,palette=preferences.noticePalette(card.id);
    if(card.speed===speed && card.tone===tone && card.color===color && card.manual===manual && card.artwork===artwork
      && card.fallbackArtwork===fallbackArtwork && card.material===material && card.palette===palette)return;
    card={...card,speed,tone,color,manual,artwork,fallbackArtwork,material,palette};
    untrack(()=>publish(true));
  });
  $effect(()=>{
    if (!card) return;
    void clock;
    untrack(()=>publish(false));
  });
  function dismissPreview(event:KeyboardEvent) {
    if (!card?.preview || event.key!=='Escape' || document.querySelector('dialog[open],:popover-open,.fixedNotice[data-dragging]')) return;
    event.preventDefault();event.stopImmediatePropagation();
    if (shown===card.serial) bus?.postMessage({dismiss:card.serial});
    else close();
  }
  window.addEventListener('keydown',dismissPreview,true);
  onDestroy(()=>{window.removeEventListener('keydown',dismissPreview,true);close();bus?.close();});
</script>

<svelte:window onpagehide={close} />
