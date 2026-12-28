<script lang="ts">
  import Loader from '@lucide/svelte/icons/loader-circle';
  import Download from '@lucide/svelte/icons/arrow-down-to-line';
  import ListChecks from '@lucide/svelte/icons/list-checks';
  import Alert from '@lucide/svelte/icons/circle-alert';
  import { services } from './Catalog';
  import type { Session } from './Session.svelte';

  let {player,showTransfer,showDownload}:{player:Session;showTransfer:()=>void;showDownload:(page:string)=>void}=$props();
  const transfer=$derived(player.playlistTransfer);
  const batch=$derived(player.downloadPage && player.batch);
  const status=$derived.by(()=>{
    const {link,checking,progress,report,saving,error}=transfer;
    if (!link || !(checking || report || error)) return;
    const service=services[link.service];
    const name=report?.playlist.title || progress?.title || (transfer.likes ? 'Лайки' : 'Плейлист');
    const done=progress?.checked ?? progress?.received;
    const total=progress?.checked!=null ? progress.received : progress?.total;
    const count=done==null ? '' : total ? `${done}/${total}` : String(done);
    const found=report?.playlist.tracks.length ?? progress?.found;
    const label=error ? 'Ошибка' : saving ? 'Сохраняем' : report ? (found ? 'Подтвердить' : 'Нет треков') :
      progress?.checked!=null || progress?.individual ? 'Проверка' : 'Загрузка';
    const title=[`Перенос · ${service}`,name,label,checking && count,found!=null && `Найдено: ${found}`].filter(Boolean).join(' · ');
    return {title,name,label,icon:error ? Alert : report && !saving ? ListChecks : Loader,
      count:checking ? count : report && !error && !saving ? String(found) : '',
      fraction:checking && total && done!=null ? Math.min(1,done/total) : 0};
  });
</script>

{#if status || batch}
  <div class="transferTabs">
    {#if status}
      <button class="transferTab" title={status.title} aria-label={status.title} onclick={showTransfer}>
        <status.icon class={status.icon===Loader ? 'spin' : ''} />
        <span class="captionText"><bdi>{status.name}</bdi><span>{status.label}</span></span>
        {#if status.count}<strong>{status.count}</strong>{/if}
        <i style:transform="scaleX({status.fraction})"></i>
      </button>
    {/if}
    {#if batch && player.downloadPage}
      {const title=$derived(`Скачивание · ${player.downloadPage.title} · Загружено: ${batch.done} из ${batch.total}`)}
      <button class="downloadTab" {title} aria-label={title} onclick={()=>batch && showDownload(batch.id)}>
        <Download />
        <span class="captionText"><bdi>{player.downloadPage.title}</bdi><span>{batch.cancelled ? 'Остановка' : 'Скачивание'}</span></span>
        <strong>{batch.done}/{batch.total}</strong>
        <i style:transform="scaleX({batch.done/batch.total})"></i>
      </button>
    {/if}
  </div>
{/if}

<style>
  .transferTabs{display:contents}
  button{position:relative;overflow:hidden;
    padding-inline:.65rem;gap:.5rem;background:var(--accent-soft);color:var(--accent-ink);font-size:.88rem}
  button:hover{background:color-mix(in srgb,var(--accent) 19%,transparent)}
  button :global(svg){width:1.22rem;height:1.22rem;stroke-width:2.1}
  .captionText{display:grid;grid-template-columns:minmax(0,1fr);flex:1;min-width:0;text-align:left;line-height:1.2;font-size:.81rem}
  .captionText>*{overflow:hidden;text-overflow:ellipsis}
  bdi{font-size:.91rem;font-weight:750;color:var(--text,CanvasText)}
  strong{font-variant-numeric:tabular-nums}
  i{position:absolute;bottom:0;left:0;width:100%;height:3px;background:var(--accent);transform-origin:left;transition:transform var(--quick)}
  @container (max-width:10rem){.captionText{display:none}}
  @container (max-width:8rem){strong{font-size:.8rem}button :global(svg){flex-shrink:1}}
  @container (max-width:5rem){strong{display:none}}
</style>
