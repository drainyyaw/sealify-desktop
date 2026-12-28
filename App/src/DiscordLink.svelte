<script lang="ts">
  import { statusText } from './Discord';
  import PlatformLogo from './PlatformLogo.svelte';
  import type { Preferences } from './Preferences.svelte';
  let {preferences}:{preferences:Preferences}=$props();
  const discord=$derived(preferences.discord);
  const username=$derived(discord?.username);
  const busy=$derived(preferences.linkingDiscord);
  const action=$derived(username?'Отвязать Discord':'Привязать Discord');
  const state=$derived(!discord?'Проверка…':discord.status==='unconfigured'?statusText.unconfigured:
    busy?(username?'Отключение…':'Подключение…'):username?'Подключено':'Не подключено');
</script>
<div class="identity">
  <PlatformLogo source="discord" tile />
  <div><h2>Discord</h2><small class={{linked:!!username}} role="status" title={username??''}>{state}</small></div>
  <button class="discordLink" aria-label={action} aria-busy={busy} disabled={!discord || preferences.updatingDiscord || discord.status==='unconfigured'}
    title={username?`${action} · @${username}`:action} onclick={()=>preferences.toggleDiscordLink()}>{username?'Отключить':'Подключить'}</button>
</div>
<style>
  .identity{display:flex;align-items:center;gap:1rem;margin-bottom:1rem;flex-wrap:wrap}
  h2{font-size:1.18rem;letter-spacing:-.035em}
  small{display:block;font-size:.85rem;color:var(--muted);margin-top:.12rem}.linked{color:var(--success,#258460)}
  .linked::before{display:inline-block;content:'';width:.48rem;aspect-ratio:1;border-radius:50%;margin-right:.38rem;background:currentColor}
  button{margin-left:auto;border:1px solid var(--rule);border-radius:.8rem;padding:.55rem .85rem;font-size:.88rem;font-weight:650}
  button:enabled:hover{background:var(--tint);color:var(--accent-ink)}
</style>
