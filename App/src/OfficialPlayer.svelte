<script lang="ts">
  import { onMount } from 'svelte';
  import X from '@lucide/svelte/icons/x';
  import ExternalLink from '@lucide/svelte/icons/external-link';
  import Loader from '@lucide/svelte/icons/loader-circle';
  import { services, viewPage } from './Catalog';
  import { artistLabel } from './UploadCredit';
  import PlatformLogo from './PlatformLogo.svelte';
  import { otherPlayers, type ServicePlayer } from './ServicePlayers';
  import type { Session } from './Session.svelte';

  let {player,request}:{player:Session;request:NonNullable<Session['serviceDialog']>}=$props();
  let dialog:HTMLDialogElement;
  let options=$state.raw<ServicePlayer[]>([]);
  let selected=$state.raw<ServicePlayer>();
  let loading=$state(false);
  let error=$state('');
  let sequence=0;
  const controller=new AbortController();

  async function select(option:ServicePlayer) {
    const id=++sequence;
    error='';
    await player.pauseForService();
    if (id===sequence && !controller.signal.aborted && player.serviceDialog===request) selected=option;
  }
  function close() {
    controller.abort();
    if (player.serviceDialog===request) player.serviceDialog=undefined;
  }
  onMount(()=>{
    dialog.showModal();
    if (request.initial) {
      options=[request.initial];
      void select(request.initial);
    }
    if (request.track?.durationMs) {
      loading=true;
      void otherPlayers(request.track,controller.signal,option=>{
        if (!options.some(p=>p.service===option.service || p.src===option.src)) options=[...options,option];
      }).finally(()=>loading=false);
    }
    return ()=>controller.abort();
  });
</script>

<dialog class="removeCopy servicePlayer" bind:this={dialog} aria-labelledby="service-heading" oncancel={close}>
  <div class="heading">
    <h2 id="service-heading">{request.track?.title || (request.initial ? services[request.initial.service] : 'Другие площадки')}</h2>
    <button class="icon" onclick={close} aria-label="Закрыть плеер площадки"><X /></button>
  </div>
  {#if request.track}<small>{artistLabel(request.track.artist)}</small>{/if}
  <div class="options" aria-label="Площадки">
    {#each options as option (option.src)}
      <button aria-pressed={selected===option} onclick={()=>select(option)}><PlatformLogo source={option.service} />{services[option.service]}</button>
    {/each}
    {#if loading}<Loader class="spin" aria-label="Ищем на других площадках" />{/if}
  </div>
  {#if selected}
    {#key selected.src}
      <iframe title="Плеер: {services[selected.service]}" sandbox="allow-scripts allow-same-origin" referrerpolicy="origin"
        allow="encrypted-media; fullscreen" src={selected.src}></iframe>
    {/key}
    <p>{selected.service==='vk' ? 'Выберите трек в плейлисте VK.' : 'Нажмите ▶ в плеере площадки.'} Сервис может предложить только фрагмент или запросить вход на сайте.</p>
    <button class="minor" onclick={()=>selected && void viewPage(selected.page).catch(e=>error=String(e))}>Открыть на сайте <ExternalLink /></button>
  {:else if !options.length && !loading}
    <p role="status">Не удалось подтвердить эту запись на других площадках. Попробуйте поиск по названию или ссылку на трек.</p>
  {:else}
    <p role="status">Выберите площадку, чтобы открыть её плеер. Текущая музыка встанет на паузу.</p>
  {/if}
  {#if error}<p role="alert">{error}</p>{/if}
</dialog>

<style>
  .servicePlayer{width:min(620px,92vw);max-height:92vh;padding:1.25rem 1.5rem;color:inherit}
  .heading,.options{display:flex;align-items:center;gap:.6rem}
  h2{flex:1;font-size:1.3rem;white-space:nowrap;text-overflow:ellipsis;overflow:hidden}
  small,p{color:var(--muted);overflow-wrap:anywhere}
  .options{margin:1rem 0;flex-wrap:wrap}
  .options button{padding:.5rem .8rem;border-radius:1rem;font-weight:650;background:var(--tint)}
  .options button:hover,.options button[aria-pressed=true]{color:var(--accent-ink);background:var(--accent-soft)}
  iframe{display:block;width:100%;height:clamp(230px,46vh,410px);border:0;border-radius:12px}
  .servicePlayer .minor{margin:0}
</style>
