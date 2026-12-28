<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import { getCurrentWindow } from '@tauri-apps/api/window';
  import Minus from '@lucide/svelte/icons/minus';
  import Square from '@lucide/svelte/icons/square';
  import Copy from '@lucide/svelte/icons/copy';
  import X from '@lucide/svelte/icons/x';
  import { lookupAlbum, publishTrack } from './Discord';
  import type { Preferences } from './Preferences.svelte';
  import type { Session } from './Session.svelte';

  let { player, preferences, speed }: { player: Session; preferences: Preferences; speed:number } = $props();
  const appWindow = getCurrentWindow();
  let maximized = $state(false);
  let maximizeLabel = $derived(maximized ? 'Восстановить' : 'Развернуть');
  const discord = $derived(preferences.discord);

  let closing=false;
  async function operate(action: 'minimize' | 'toggleMaximize' | 'close') {
    if (closing) return;
    let exit:Animation|undefined;
    if (action==='close' && speed && !document.hidden) {
      const app=document.getElementById('app');
      if (app) {
        closing=true;
        const duration=Math.min(110,9000/speed);
        let deadline:number|undefined;
        try {
          exit=app.animate([{opacity:1,transform:'scale(1)'},{opacity:0,transform:'scale(.98)'}],
            {duration,easing:'ease-in',fill:'forwards'});
          await Promise.race([exit.finished,new Promise(resolve=>{deadline=window.setTimeout(resolve,duration+30);})]);
        } catch {}
        finally { clearTimeout(deadline); }
      }
    }
    try {
      await appWindow[action]();
    } catch {
      exit?.cancel();
      closing=false;
      player.error = 'Не удалось изменить состояние окна.';
    }
  }

  const sharing = $derived(!!discord?.username && discord.enabled && discord.status !== 'unconfigured');
  const sharedSong = $derived(sharing && (player.playing || player.paused) && !player.current?.cloud?.fromLikes ? player.current : undefined);
  let foundAlbum = $state.raw<{url:string; title:string}>();
  $effect(() => {
    const track=sharedSong?.cloud;
    if (!track || track.albumTitle?.trim() || track.catalog || !track.durationMs) return;
    const job=new AbortController();
    const timer=window.setTimeout(()=>{
      void lookupAlbum(track,job.signal).then(title=>{
        if (title && !job.signal.aborted && sharedSong?.cloud===track) foundAlbum={url:track.url,title};
      }).catch(()=>{});
    },450);
    return ()=>{clearTimeout(timer);job.abort();};
  });

  $effect(() => {
    if (!sharing) return;
    const song = sharedSong;
    if (song) {
      void player.seekVersion;
      void player.frameKey;
      const album=foundAlbum?.url===song.id ? foundAlbum.title : player.playingSource?.albumTitle;
      publishTrack(song, untrack(() => player.position), player.duration, player.paused, album);
    } else {
      const timer = window.setTimeout(() => publishTrack(), player.busy ? 350 : 0);
      return () => clearTimeout(timer);
    }
  });

  onMount(() => {
    let changed = false;
    const subscription = appWindow.listen<boolean>('frame-maximized', ({payload}) => {
      changed = true;
      maximized = payload;
    });
    const scale=appWindow.listen<number>('ui-scale',({payload})=>preferences.scaleApplied(payload));
    void subscription.then(() => appWindow.isMaximized()).then(value => {
      if (!changed) maximized = value;
    }).catch(() => { player.error = 'Не удалось получить состояние окна.'; });
    void preferences.refreshDiscord().catch(()=>{});
    void player.yandex.update('status').catch(()=>{});
    return () => {
      for (const listener of [subscription,scale]) void listener.then(unlisten=>unlisten()).catch(()=>{});
    };
  });
</script>

<div class={['caption', { maximized }]} role="group" aria-label="Управление окном">
  <button aria-label="Свернуть" title="Свернуть" onclick={() => operate('minimize')}><Minus /></button>
  <button class="maximize" aria-label={maximizeLabel} title={maximizeLabel} onclick={() => operate('toggleMaximize')}>
    {#if maximized}<Copy />{:else}<Square />{/if}
  </button>
  <button class="close" aria-label="Закрыть Sealify" title="Закрыть Sealify" onclick={() => operate('close')}><X /></button>
</div>

<style>
  .caption{display:flex;position:relative;align-items:center;padding-left:clamp(9px,1vw,18px);gap:2px}
  .caption::before{content:'';position:absolute;left:0;width:1px;height:1.4rem;background:var(--rule)}
  .caption button{width:clamp(34px,3.15vw,48px);height:2.55rem;border-radius:10px;color:#514942}
  .caption :global(svg){width:1.18rem;height:1.18rem;stroke-width:1.8}
  .maximize :global(svg){width:.94rem;height:.94rem;stroke-width:2.15}
  .caption button:hover{background:#48322012;color:#30251c}
  .caption .close:hover{color:white;background:#d54834}
  @media(max-width:920px){.caption{padding-left:6px;gap:0}.caption button{width:32px}}
</style>
