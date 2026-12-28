<script lang="ts">
  import { services, type ProfileService } from './Catalog';
  import { openAccount } from './SoundCloud';
  import type { Session } from './Session.svelte';
  import YandexSection from './YandexSection.svelte';
  import PlatformLogo from './PlatformLogo.svelte';
  import ExternalLink from '@lucide/svelte/icons/external-link';
  import LogOut from '@lucide/svelte/icons/log-out';
  import X from '@lucide/svelte/icons/x';

  let {player, service, openProfile}:{player:Session;service:ProfileService;openProfile?:(id:ProfileService)=>void}=$props();
  const account=$derived(player.yandex);
  const title=$derived(services[service]);
  const status=$derived(account.pending==='login' ? 'Ожидает входа' : account.pending==='disconnect' ? 'Отключение…' :
    account.pending ? 'Проверка…' : account.username ? 'Подключён' : account.saved ? 'Проверьте вход' : 'Не подключён');

  async function connect(action:'login'|'disconnect') {
    try {
      const status=await account.update(action);
      const warning=typeof status==='object' ? status?.warning : status;
      if (warning) player.error=warning;
    } catch { player.error=account.error || 'Не удалось выполнить действие.'; }
  }
</script>

<section class={['accountPanel',{glassPanel:!openProfile,settingsAccount:!!openProfile}]} data-account={service} aria-label={`Аккаунт ${title}`}>
  {#if openProfile}
    <div class="identity">
      <PlatformLogo source={service} tile />
      <div>
        <h2><button class="profileLink" aria-label={`Профиль ${title}`} onclick={()=>openProfile?.(service)}>{title}</button></h2>
        <span class={['status',{linked:!!account.username && !account.pending}]} role="status">{status}</span>
      </div>
      {#if account.pending==='login'}
        <button class="connect" aria-label="Отменить вход в Яндекс Музыку" onclick={()=>account.cancel().catch(e=>player.error=String(e))}>Отменить</button>
      {:else if account.username || account.saved}
        <button class="connect" aria-label="Отключить Яндекс Музыку" disabled={!!account.pending} onclick={()=>connect('disconnect')}>Отключить</button>
      {:else}
        <button class="connect" aria-label="Войти через Яндекс ID" disabled={!!account.pending} onclick={()=>connect('login')}>Подключить</button>
      {/if}
    </div>
    <small>Музыка из аккаунта и любимые треки в медиатеке Sealify.</small>
    {#if account.error}<small role="alert">{account.error}</small>{/if}
  {:else}
  <div class="actions">
    <div class="links">
      {#if account.pending==='login'}
        <button aria-label="Отменить вход в Яндекс Музыку" onclick={()=>account.cancel().catch(e=>player.error=String(e))}>
          <X /><span>Отменить вход<small>Ждём подтверждения в браузере…</small></span>
        </button>
      {:else}
        {#if !account.username}
          <button class="primaryLink" aria-label="Войти через Яндекс ID" disabled={!!account.pending} onclick={()=>connect('login')}>
            <ExternalLink />Войти через Яндекс ID
          </button>
        {/if}
        <button class={['siteLink',{primaryLink:!!account.username}]} aria-label="Открыть Яндекс Музыку в браузере" onclick={()=>void openAccount().catch(error=>player.error=String(error))}>
          <ExternalLink />
          {#if account.username}
            <span class="profileName" title={account.username}>{account.username}<small>{title} в браузере</small></span>
          {:else}
            {title} в браузере
          {/if}
        </button>
        {#if account.username || account.saved}
          <button aria-label="Отключить Яндекс Музыку" disabled={!!account.pending} onclick={()=>connect('disconnect')}><LogOut />Отключить</button>
        {/if}
      {/if}
    </div>
    {#if !account.pending}
      <YandexSection {player} />
    {/if}
    {#if account.error}<small role="alert">{account.error}</small>{/if}
  </div>
  {/if}
</section>

<style>
  .accountPanel{min-width:0;padding:1.2rem clamp(16px,2vw,32px)}
  .accountPanel.settingsAccount{padding:0 2rem 0 0}
  .identity{display:flex;align-items:center;gap:1rem;min-height:3.5rem;margin-bottom:1.65rem;flex-wrap:wrap}
  .connect{margin-left:auto;border:1px solid var(--rule);border-radius:.8rem;padding:.55rem .85rem;font-size:.88rem;font-weight:650}
  .linked{color:var(--success,#258460)}
  .settingsAccount small{font-size:.91rem}
  h2{font-size:1.18rem;line-height:1.45}
  .profileLink{font-weight:760;letter-spacing:-.035em;gap:.42rem;border-radius:6px}
  .status{font-size:.85rem;color:var(--muted)}
  .linked::before{display:inline-block;content:'';width:.5rem;aspect-ratio:1;border-radius:50%;margin-right:.38rem;background:var(--success,#258460)}
  .actions{min-width:0;overflow-wrap:anywhere}
  .links{display:flex;flex-wrap:wrap;align-items:center;gap:.45rem}
  .links button{max-width:100%}
  .primaryLink{color:var(--accent-ink);background:var(--accent-soft)}
  small{display:block;color:var(--muted);font-size:.86rem;line-height:1.5;margin:.42rem 0}
  small[role=alert]{color:var(--accent-ink)}
  .actions :global(button:not(.icon,.text)){padding:.58rem .68rem;min-height:2.55rem;font-weight:650;border-radius:11px;white-space:normal;gap:.65rem;text-align:left}
  .accountPanel :global(button:enabled:hover){background:var(--tint);color:var(--accent-ink)}
  .accountPanel :global(.lucide){width:1.2rem;color:var(--accent-ink)}
  .accountPanel :global(.profileName){min-width:0;overflow:hidden;white-space:nowrap;text-overflow:ellipsis}
  .accountPanel :global(button small){display:block;color:var(--muted);margin-top:.18rem;line-height:1.45;font-weight:550}
  @media(max-width:850px){.accountPanel.settingsAccount{padding:0}.identity{margin-bottom:.85rem}}
  @media(max-height:650px){.accountPanel{padding-block:.7rem}}
</style>
