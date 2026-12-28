<script lang="ts">
  import { onDestroy } from 'svelte';
  import type { Preferences } from './Preferences.svelte';
  import { widgetVolume } from './Widget';
  import { pickPicture } from './Screamer';
  import favorite from './Assets/Screamer/Screamer1.webp';
  import clip from './Assets/Screamer/Screamer.mp3';

  let {preferences,volume}:{preferences:Preferences;volume:number}=$props();
  const frequent=Object.values(import.meta.glob<string>('./Assets/Screamer/Frequent/*.webp',{eager:true,import:'default'}));
  const others=Object.values(import.meta.glob<string>('./Assets/Screamer/*.webp',{eager:true,import:'default'})).filter(url=>url!==favorite);
  const fadeSeconds=2;
  const silentSeconds=7.38;
  let overlay:HTMLDialogElement;
  let src=$state('');
  let last='';
  let pending:HTMLImageElement|undefined;
  let audio:AudioContext|undefined;
  let sound:Promise<AudioBuffer|undefined>|undefined;
  let player:AudioBufferSourceNode|undefined;
  let timer:number|undefined;

  function stopPlayback() {
    clearTimeout(timer);
    player?.stop();
    player=undefined;
  }

  function dismiss() {
    pending=undefined;
    stopPlayback();
    overlay?.close();
    src='';
    void audio?.close();
    audio=undefined;
  }
  onDestroy(dismiss);

  function blocked() {
    return document.hidden || document.querySelector('dialog[open]:not(.screamer), :popover-open');
  }

  async function decode(context:AudioContext) {
    const response=await fetch(clip,{signal:AbortSignal.timeout(1500)});
    if (!response.ok) return;
    return context.decodeAudioData(await response.arrayBuffer());
  }

  async function trigger() {
    stopPlayback();
    const picture=new Image();
    pending=picture;
    const next=pickPicture(favorite,frequent,others,last);
    picture.src=next;
    if (volume && !audio) {
      try { audio=new AudioContext(); }
      catch {}
    }
    if (audio && volume) sound??=decode(audio).catch(()=>undefined);
    try { await picture.decode(); }
    catch { if (pending===picture) dismiss(); return; }
    const buffer=await sound;
    if (pending!==picture) return;
    pending=undefined;
    if (blocked()) return dismiss();
    if (!buffer) sound=undefined;
    const duration=buffer?.duration ?? silentSeconds;
    const fadeStart=Math.max(0,duration-fadeSeconds);
    overlay.style.setProperty('--fade-start',`${fadeStart}s`);
    overlay.style.setProperty('--fade-length',`${duration-fadeStart}s`);
    last=src=next;
    if (!overlay.open) overlay.showModal();
    timer=window.setTimeout(dismiss,duration*1000);
    preferences.setScreamer(true);
    if (!audio || !buffer || !volume) return;
    player=audio.createBufferSource();
    player.buffer=buffer;
    const gain=audio.createGain();
    const start=audio.currentTime;
    const level=widgetVolume(volume)/100;
    gain.gain.setValueAtTime(level,start);
    gain.gain.setValueAtTime(level,start+fadeStart);
    gain.gain.linearRampToValueAtTime(0,start+duration);
    player.connect(gain).connect(audio.destination);
    player.start(start);
  }

  function shortcut(e:KeyboardEvent) {
    if (e.code!=='KeyG' || e.defaultPrevented || e.repeat || e.isComposing || e.ctrlKey || e.altKey || e.shiftKey || e.metaKey) return;
    if (e.target instanceof HTMLElement && e.target.closest('input:not([type=range]),textarea,select,[contenteditable]')) return;
    if (blocked()) return;
    e.preventDefault();
    void trigger();
  }
</script>

<svelte:window onkeydown={shortcut} />
<svelte:document onvisibilitychange={()=>{if (document.hidden) dismiss();}} />

<dialog class="screamer" bind:this={overlay} oncancel={dismiss} aria-label="Скример">
  <button aria-label="Закрыть скример" onclick={dismiss}>
    {#key src}
      {#if src}<img class={['picture',{lemon:src===favorite}]} {src} alt="" />{/if}
    {/key}
  </button>
</dialog>

<style>
  .screamer{position:fixed;inset:0;width:100%;height:100%;max-width:none;max-height:none;margin:0;padding:0;border:0;border-radius:var(--window-radius);overflow:hidden;background:transparent;transition:none}
  :global(#app) .screamer::backdrop{background:transparent;transition:none}
  .screamer[open] .picture{animation:popIn var(--smooth) var(--ease),fadeOut var(--fade-length) linear var(--fade-start) forwards}
  @keyframes popIn{from{transform:scale(1.09)}to{transform:scale(1)}}
  @keyframes fadeOut{from{opacity:1}to{opacity:0}}
  button, img{position:absolute;inset:0;width:100%;height:100%}
  button:enabled:active{transform:none}
  .picture{object-fit:fill}
  .lemon{object-view-box:inset(26% 10% 9% 10%)}
</style>
