<script lang="ts" module>
  import SlidersHorizontal from '@lucide/svelte/icons/sliders-horizontal';
  import Waves from '@lucide/svelte/icons/waves';
  import Sparkles from '@lucide/svelte/icons/sparkles';
  import Palette from '@lucide/svelte/icons/palette';
  import Bell from '@lucide/svelte/icons/bell';
  import Plug from '@lucide/svelte/icons/plug';
  const tabs=[
    {id:'sound',label:'Звук',icon:SlidersHorizontal},
    {id:'flow',label:'Переходы',icon:Waves},
    {id:'recommendations',label:'Рекомендации',icon:Sparkles},
    {id:'custom',label:'Кастомизация',icon:Palette},
    {id:'notifications',label:'Уведомления',icon:Bell},
    {id:'services',label:'Сервисы',icon:Plug},
  ] as const;
  export type SettingsTab=typeof tabs[number]['id'];
</script>

<script lang="ts">
  import Check from '@lucide/svelte/icons/check';
  import Ellipsis from '@lucide/svelte/icons/ellipsis';
  import X from '@lucide/svelte/icons/x';
  import type { Preferences } from './Preferences.svelte';
  import type { Session } from './Session.svelte';
  import type { ProfileService, Service } from './Catalog';
  import SoundSettings from './SoundSettings.svelte';
  import FlowSettings from './FlowSettings.svelte';
  import RecommendationSettings from './RecommendationSettings.svelte';
  import GlassSettings from './GlassSettings.svelte';
  import NoticeSettings from './NoticeSettings.svelte';
  import ServiceSettings from './ServiceSettings.svelte';
  import MoreSettings from './MoreSettings.svelte';
  let {player,preferences,tab,select,openProfile,openSource}:{
    player:Session;preferences:Preferences;tab:SettingsTab;select:(tab:SettingsTab)=>void;
    openProfile:(id:ProfileService)=>void;openSource:(id:Service)=>void;
  }=$props();
  let more:HTMLDialogElement;
  function changeTab(event:KeyboardEvent,index:number) {
    if(event.altKey || event.ctrlKey || event.metaKey)return;
    const count=tabs.length;
    const next=event.key==='Home'?0:event.key==='End'?count-1:event.key==='ArrowLeft'?(index+count-1)%count:
      event.key==='ArrowRight'?(index+1)%count:-1;
    if(next<0)return;
    event.preventDefault();
    document.getElementById('settings-'+tabs[next].id)?.focus({preventScroll:true});
    select(tabs[next].id);
  }
</script>

<section class="settingsPage" aria-labelledby="settings-heading">
  <div class="heading">
    <h1 id="settings-heading">Настройки</h1>
    <span class="saveState" role="status">
      {#if preferences.error}{preferences.error}
      {:else if tab==='recommendations' && player.discoverySettings.error}{player.discoverySettings.error}
      {:else if !preferences.ready}Загрузка…
      {:else if preferences.saving || player.savingRecentLimit}Сохранение…
      {:else}<Check /> Сохраняется автоматически{/if}
    </span>
  </div>
  <div class="tabBar">
    <div class="settingsTabs" role="tablist" aria-label="Разделы настроек">
      {#each tabs as item,i (item.id)}
        <button role="tab" id="settings-{item.id}" aria-controls="settings-content" aria-selected={tab===item.id}
          tabindex={tab===item.id ? 0 : -1} onclick={()=>select(item.id)} onkeydown={e=>changeTab(e,i)}>
          <item.icon aria-hidden="true" />{item.label}
        </button>
      {/each}
    </div>
    <button class="icon" title="Дополнительно: история, перемешивание, рекомендации и источники" aria-label="Дополнительные настройки" aria-haspopup="dialog" onclick={()=>more.showModal()}><Ellipsis /></button>
  </div>
  {#key tab}
    <div class="settingsPanel" id="settings-content" role="tabpanel" aria-labelledby="settings-{tab}" tabindex="0">
      {#if tab==='sound'}<SoundSettings {player} {preferences} />
      {:else if tab==='flow'}
        <section class="flowPanel flowSurface glassPanel" aria-label="Сведение треков"><FlowSettings {player} /></section>
      {:else if tab==='recommendations'}<RecommendationSettings {player} />
      {:else if tab==='custom'}<GlassSettings {player} {preferences} />
      {:else if tab==='notifications'}<NoticeSettings {player} {preferences} />
      {:else}<ServiceSettings {player} {preferences} {openProfile} />{/if}
    </div>
  {/key}
  <dialog class="settingsDialog" aria-labelledby="more-heading" bind:this={more}>
    <div class="dialogTitle"><h2 id="more-heading">Дополнительно</h2><button class="icon" aria-label="Закрыть" onclick={()=>more.close()}><X /></button></div>
    <MoreSettings {player} {preferences} openSource={source=>{more.close();openSource(source);}}
      openRecommendations={()=>{more.close();select('recommendations');document.getElementById('settings-recommendations')?.focus({preventScroll:true});}} />
  </dialog>
</section>

<style>
  .settingsPage{max-width:1450px;margin:auto;--gap:clamp(12px,1.8vh,22px);--pad:clamp(16px,2vw,30px);--ink:var(--text,#382d28);color:var(--ink);letter-spacing:-.014em}
  .heading,.saveState,.tabBar,.settingsTabs{display:flex;align-items:center}
  .heading,.tabBar{justify-content:space-between;gap:.6rem;margin-bottom:var(--gap)}
  .heading{margin-top:.22rem}
  h1{font-size:clamp(2rem,3.2vw,3.3rem);letter-spacing:-.06em;font-weight:790;line-height:1.15}
  .saveState{color:var(--muted);font-size:.86rem;gap:.45rem;text-align:right;max-width:60%}
  .saveState :global(svg){width:1rem;color:var(--accent-ink)}
  .tabBar{position:sticky;top:0;z-index:2;isolation:isolate;container-type:scroll-state}
  .tabBar::before{content:'';position:absolute;inset:-3px;background:var(--floating-surface,var(--card));box-shadow:var(--panel-shadow);border-radius:var(--round);z-index:-1}
  @container scroll-state(stuck: none){.tabBar::before{content:none}}
  .settingsTabs{gap:.35rem;flex-wrap:wrap}
  .settingsTabs button{gap:.55rem;min-height:2.8rem;padding:0 1.1rem;font-size:.97rem;font-weight:680;letter-spacing:-.02em;border-radius:99px;color:var(--muted);transition-property:transform}
  .settingsTabs button :global(svg){width:1.2rem;height:1.2rem}
  .settingsTabs button:hover{color:var(--ink);background:var(--tint)}
  .settingsTabs button[aria-selected=true]{color:var(--accent-ink);background:var(--accent-soft);box-shadow:inset 0 0 0 1px var(--accent-soft)}
  .tabBar .icon{width:2.5rem;height:2.5rem;color:var(--muted);flex:none}
  .settingsPanel:focus-visible{outline:2px solid var(--accent-ink);outline-offset:2px;border-radius:var(--panel-radius)}
  .settingsPage :global(.glassPanel){border-color:var(--rule);border-radius:min(20px,var(--panel-radius));min-width:0}
  .settingsPage :global(.panelTitle),.settingsPage :global(.dialogTitle){display:flex;align-items:center;gap:.55rem}
  .settingsPage :global(.panelTitle h2),.settingsPage :global(.dialogTitle h2){display:flex;align-items:center;gap:.55rem;font-weight:760;font-size:1.22rem;letter-spacing:-.035em;margin-right:auto}
  .settingsPage :global(.panelTitle h2 svg){color:var(--accent-ink);width:1.25rem}
  .settingsPage :global(.panelTitle .icon){width:2rem;height:2rem;color:var(--muted)}
  .settingsPage :global(.panelTitle .icon svg){width:1.1rem}
  .settingsPage :global(.settingsDialog){margin:auto;padding:1.25rem 1.6rem;border:1px solid var(--rule);border-radius:var(--panel-radius);color:var(--ink);background:var(--floating-surface,var(--card));width:min(860px,93vw);max-height:88vh;box-shadow:0 18px 60px #0004;overscroll-behavior:contain}
  .settingsPage :global(.dialogTitle){margin-bottom:1rem}
  .settingsPage :global(.settingsDialog::backdrop){background:#09070966}
  .settingsPage :global(.prefRow){display:flex;align-items:center;justify-content:space-between;width:100%;min-height:3.42rem;gap:.45rem;text-align:left;font-size:.92rem;font-weight:650;white-space:normal;letter-spacing:-.015em}
  .settingsPage :global(.prefRow+.prefRow){border-top:1px solid var(--rule)}
  .settingsPage :global(button.prefRow:enabled:active){transform:none}
  .settingsPage :global(button.prefRow:enabled:hover){color:var(--accent-ink)}
  .settingsPage :global(.settingsSelect){appearance:none;min-width:0;max-width:100%;padding:.55rem 1.9rem .55rem .85rem;font:inherit;font-size:.92rem;color:inherit;background:var(--tint);border:1px solid var(--rule);border-radius:.85rem;cursor:pointer}
  .settingsPage :global(option){background:var(--card);color:var(--ink)}
  @media(max-width:920px){.settingsTabs button{padding-inline:.68rem;font-size:.9rem}.settingsPage{--pad:1.05rem}}
  @media(max-width:760px){.settingsTabs{gap:0}.settingsTabs button{padding-inline:.58rem}.settingsTabs button :global(svg){display:none}}
  @media(max-height:700px){.settingsPage{--gap:.7rem}.settingsTabs button{min-height:2.4rem}.heading{margin-top:0}h1{font-size:2rem}.settingsPage :global(.prefRow){min-height:3rem}}
  @media(forced-colors:active){.settingsPage :global(:is([aria-selected=true],[aria-pressed=true])){outline:2px solid Highlight;outline-offset:-2px}}
</style>
