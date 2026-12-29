<script lang="ts">
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import Power from '@lucide/svelte/icons/power';
  import Download from '@lucide/svelte/icons/download';
  import Plug from '@lucide/svelte/icons/plug';
  import type { Preferences } from './Preferences.svelte';
  import type { Session } from './Session.svelte';
  import type { ProfileService } from './Catalog';
  import StoragePaths from './StoragePaths.svelte';
  import UpdateSettings from './UpdateSettings.svelte';
  import AccountPanel from './AccountPanel.svelte';
  import DiscordLink from './DiscordLink.svelte';
  import { statusText, type DiscordUpdate } from './Discord';

  let {player,preferences,openProfile}:{player:Session;preferences:Preferences;openProfile:(id:ProfileService)=>void}=$props();
  const discord=$derived(preferences.discord);
  const saving=$derived(preferences.updatingDiscord);
  const refresh=()=>preferences.refreshDiscord().catch(e=>preferences.discordError=String(e));
  type LoginStatus='disabled'|'enabled'|'other';
  let login=$state<LoginStatus>();
  let loginBusy=$state(false);
  let loginError=$state('');
  async function autostart(enabled?:boolean){
    if(loginBusy)return;
    loginBusy=true;
    loginError='';
    try{login=await invoke<LoginStatus>('windows_autostart',{enabled});}
    catch(error){loginError=String(error);}
    finally{loginBusy=false;}
  }
  onMount(()=>{void refresh();void autostart();});
  $effect(()=>{
    if(!discord?.enabled || discord.status==='unconfigured')return;
    const timer=window.setInterval(refresh,1500);
    return ()=>clearInterval(timer);
  });
  function update(patch:DiscordUpdate){
    void preferences.refreshDiscord(patch).catch(e=>player.error=String(e));
  }
</script>
<svelte:window onfocus={()=>void autostart()} />
<div class="services">
  <section class="glassPanel downloads" aria-labelledby="downloads-heading">
    <div class="panelTitle"><h2 id="downloads-heading"><Download />Загрузки</h2></div>
    <StoragePaths />
  </section>
  <section class="glassPanel windows" aria-labelledby="windows-heading">
    <div class="panelTitle"><h2 id="windows-heading"><Power />Автоматически</h2></div>
    <button class="prefRow autostart" role="switch" aria-label="Запускать при входе в Windows" aria-checked={login==='enabled'}
      aria-busy={loginBusy} disabled={loginBusy || !login} onclick={()=>void autostart(login!=='enabled')}>
      <span>Запускать при входе в Windows
        {#if loginBusy && !login}<small>Проверяем автозапуск…</small>
        {:else if login==='other'}<small>В автозапуске другая копия Sealify. Включите, чтобы запускать эту.</small>{/if}
      </span><i aria-hidden="true"></i>
    </button>
    <button class="prefRow archive" role="switch" aria-checked={player.autoArchive} aria-label="Автозагрузка из Internet Archive" aria-describedby="settings-archive-rights"
      disabled={player.updatingArchive} onclick={()=>void player.setArchiveDownloads(!player.autoArchive)}>
      <span>Скачивать из Internet Archive<small id="settings-archive-rights">Включая, подтверждаю право кэшировать и скачивать записи при воспроизведении и лайке.</small></span><i aria-hidden="true"></i>
    </button>
    {#if loginError}<small role="alert">{loginError}</small><button class="retry" onclick={()=>void autostart()}>Проверить снова</button>{/if}
  </section>
  <section class="glassPanel connections" aria-labelledby="connections-heading">
    <div class="panelTitle"><h2 id="connections-heading"><Plug />Подключения</h2></div>
    <div class="accounts">
      <AccountPanel {player} {openProfile} service="yandex" />
      <div class="discordAccount" data-account="discord">
        <DiscordLink {preferences} />
        {#if discord?.username && discord.status!=='unconfigured'}
          <button class="prefRow discord" role="switch" aria-checked={discord.enabled} aria-label="Показывать музыку в Discord" title={statusText[discord.status]}
            disabled={saving} onclick={()=>update({enabled:!discord?.enabled})}>Показывать музыку в статусе<i aria-hidden="true"></i></button>
          {#if discord.enabled}
            <button class="prefRow voiceIcon" role="switch" aria-checked={discord.voiceIcon} aria-label="Значок Sealify в голосовом канале"
              title="Со значком Discord показывает «Играет», без него — «Слушает»." disabled={saving}
              onclick={()=>update({voiceIcon:!discord?.voiceIcon})}>Значок в голосовом канале<i aria-hidden="true"></i></button>
          {/if}
          {#if ['waiting','mismatch','rejected'].includes(discord.status)}<small role="status">{statusText[discord.status]}</small>{/if}
        {:else if discord?.status==='unconfigured'}<small>{statusText.unconfigured}</small>
        {:else}<small>Подключите Discord, чтобы показывать текущий трек в статусе.</small>{/if}
        {#if preferences.discordError}<small role="alert">{preferences.discordError}</small>{/if}
      </div>
    </div>
  </section>
  <UpdateSettings />
</div>
<style>
  .services{display:grid;grid-template-columns:minmax(0,1.17fr) minmax(0,1fr);gap:var(--gap)}
  section{padding:1.45rem var(--pad) 1.1rem}.panelTitle{margin-bottom:1rem}
  .windows .prefRow{min-height:4.65rem;padding-block:.55rem;font-size:.95rem}
  .connections{grid-column:1/-1}.connections .panelTitle{margin-bottom:1.65rem}
  .accounts{display:grid;grid-template-columns:repeat(2,minmax(0,1fr))}
  .discordAccount{border-left:1px solid var(--rule);padding-left:2rem;min-width:0}
  .discordAccount .prefRow{min-height:2.9rem}
  small{display:block;font-size:.83rem;font-weight:550;color:var(--muted);margin-top:.25rem;line-height:1.4;overflow-wrap:anywhere}
  .retry,small[role=alert]{color:var(--accent-ink)}
  @media(max-width:850px){.services,.accounts{grid-template-columns:1fr}.discordAccount{padding:1.1rem 0 0;margin-top:1.2rem;border:0;border-top:1px solid var(--rule)}}
  @media(max-height:700px){section{padding-block:.9rem}.connections .panelTitle,.panelTitle{margin-bottom:.65rem}.windows .prefRow{min-height:4rem}}
</style>
