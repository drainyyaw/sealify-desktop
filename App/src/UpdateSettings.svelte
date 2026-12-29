<script lang="ts">
  import CircleArrowUp from '@lucide/svelte/icons/circle-arrow-up';
  import Refresh from '@lucide/svelte/icons/refresh-cw';
  import ExternalLink from '@lucide/svelte/icons/external-link';
  import { updates } from './Updates.svelte';

  const status=$derived(updates.status);
  const busy=$derived(updates.busy || status?.checking || status?.progress!=null);
</script>

<section class="glassPanel updates" aria-labelledby="updates-heading">
  <div class="summary">
    <div class="panelTitle"><h2 id="updates-heading"><CircleArrowUp />Обновления</h2>
      {#if status}<span>Sealify {status.current}</span>{/if}
    </div>
    <p role="status">
      {#if status?.checking}Проверяем обновления…
      {:else if status?.available}{updates.label}
      {:else if status?.checked && !status.error}Установлена последняя версия
      {:else if !status?.error && !updates.error}Sealify проверяет обновления при запуске и каждые 6 часов.{/if}
    </p>
    {#if status?.progress!=null}<progress aria-label="Загрузка обновления" max="100" value={status.progress}></progress>{/if}
    {#if updates.error || status?.error}<small class="failure">{updates.error || status?.error}</small>{/if}
  </div>
  <button class="prefRow" role="switch" aria-checked={!!status?.automatic} aria-label="Автообновление Sealify"
    aria-describedby="update-policy" disabled={!status || updates.busy} onclick={()=>void updates.run(status?.automatic?'disable':'enable')}>
    <span>Автообновление Sealify<small id="update-policy">
      {#if status?.automatic}Обновление скачается в фоне и установится при выходе из плеера.
      {:else}Сообщать о новых версиях. Когда скачать и установить обновление, решаете вы.{/if}
    </small></span><i aria-hidden="true"></i>
  </button>
  <div class="actions">
    <button class="minor" disabled={busy} onclick={()=>void updates.run('check')}><Refresh class={status?.checking?'spin':''} />Проверить сейчас</button>
    {#if status?.available}
      <button class="minor" onclick={()=>void updates.run('release')}>Открыть релиз <ExternalLink /></button>
      {#if status.ready}
        <button class="solid" disabled={busy} onclick={()=>void updates.run('restart')}>Обновить и перезапустить</button>
      {:else if status.progress==null}
        <button class="solid" disabled={busy} onclick={()=>void updates.run('download')}>Скачать обновление</button>
      {/if}
    {/if}
  </div>
</section>

<style>
  .updates{grid-column:1/-1;display:grid;grid-template-columns:minmax(0,1.17fr) minmax(0,1fr);gap:.85rem calc(2 * var(--pad));align-items:center;padding:1.2rem var(--pad) 1rem}
  .panelTitle{flex-wrap:wrap}.panelTitle h2{margin-right:.25rem!important}
  .panelTitle span{font-size:.84rem;font-weight:700;color:var(--muted)}
  p{font-size:.92rem;color:var(--accent-ink);margin-top:.35rem;font-weight:650}
  small{display:block;color:var(--muted);font-weight:550;font-size:.83rem;line-height:1.45;margin-top:.22rem}
  .failure{color:var(--accent-ink);overflow-wrap:anywhere}
  .actions{grid-column:1/-1;display:flex;gap:.8rem 1.6rem;align-items:center;flex-wrap:wrap;border-top:1px solid var(--rule);padding-top:.65rem}
  .actions :global(svg){width:1.05rem}.actions .minor{min-height:2.4rem}.actions .solid{margin-left:auto;height:2.65rem;padding-inline:1.25rem;font-size:.9rem}
  progress{display:block;margin-top:.6rem;accent-color:var(--accent);width:100%;height:.55rem}
  @media(max-width:850px){.updates{grid-template-columns:1fr;gap:.6rem}.actions{column-gap:1.1rem}}
</style>
