<script lang="ts">
  import type { Snippet } from 'svelte';
  import FileMusic from '@lucide/svelte/icons/file-music';
  import FolderOpen from '@lucide/svelte/icons/folder-open';
  import FileArchive from '@lucide/svelte/icons/file-archive';
  import ArrowRight from '@lucide/svelte/icons/arrow-right';
  import LoaderCircle from '@lucide/svelte/icons/loader-circle';
  import Check from '@lucide/svelte/icons/check';
  import ListMusic from '@lucide/svelte/icons/list-music';
  import { trackCount } from './Artists';
  import type { Session, Song } from './Session.svelte';
  import { downloadsTitle } from './Player';
  import FilteredTracks from './FilteredTracks.svelte';

  let {player,rows,downloads,openPlaylists}:{player:Session;rows:Snippet<[Song[]]>;downloads:()=>void;openPlaylists:(key:string)=>void}=$props();
  const sources=[
    {id:'files',icon:FileMusic,title:'Файлы',hint:'Один или несколько треков'},
    {id:'folder',icon:FolderOpen,title:'Папки',hint:'Включая все подпапки'},
    {id:'zip',icon:FileArchive,title:'ZIP-архивы',hint:'Без ручной распаковки'},
  ] as const;
  const report=$derived(player.importReport);
  const progress=$derived(player.importProgress);
  const summary=$derived(report && [report.cancelled && 'Импорт остановлен', `Добавлено: ${report.tracks.length}`,
    report.duplicates && `Уже есть: ${report.duplicates}`, report.skipped && `Пропущено: ${report.skipped}`].filter(Boolean).join(' · '));
  const latest=$derived(player.lastImport);
  const shelves=$derived(player.playlists.shelves);
  const automatic=$derived(player.importAsPlaylists);
  const busy=$derived(!!player.importing || player.arranging || !!player.removingLocal);
  const lists=$derived.by(()=>{
    if(!player.importLists.length)return [];
    const byKey=new Map(shelves.data.personal.map(item=>[item.key,item]));
    return player.importLists.flatMap(({key,created})=>{
      const list=byKey.get(key);
      return list?[{list,created,cover:shelves.data.details[key]?.cover}]:[];
    });
  });
</script>

<section class="importPanel" aria-label="Импорт музыки">
  <div class="localHead">
    <h2>С компьютера</h2>
    <button class="minor autoLists" role="checkbox" aria-checked={automatic} disabled={busy}
      onclick={()=>player.importAsPlaylists=!automatic}>
      <span>{#if automatic}<Check class="selectionCheck" />{/if}</span>Сразу создать плейлисты
    </button>
  </div>
  <div class="choices">
    {#each sources as source (source.id)}
      {const Icon=$derived(source.icon)}
      <button class={source.id} data-import={source.id} disabled={busy}
        onclick={()=>player.addFiles(source.id,false)}>
        <span class="symbol">{#if player.importing===source.id}<LoaderCircle class="spin" />{:else}<Icon />{/if}</span>
        <strong>{source.title}</strong><small>{!automatic?source.hint:source.id==='files'?'Выбранные треки вместе':source.id==='folder'?'По плейлисту на папку':'По плейлисту на архив'}</small><ArrowRight />
      </button>
    {/each}
  </div>
  <p class="note">Можно перетащить папки и файлы прямо в окно. {#if automatic}Название и обложку подберём автоматически.{/if} Оригиналы останутся на месте.</p>
  {#if player.files.links.busy}<p class="note" role="status">Ищем совпадения по тегам в музыкальных каталогах…</p>{/if}
  <div aria-live="polite">
    {#if player.arranging}
      <div class="status"><p>Подбираем названия и обложки…</p><LoaderCircle class="spin" /></div>
    {:else if player.importing}
      <div class="status">
        {#if progress}
          <p>Проверено: {progress.checked} · Добавлено: {progress.added}</p>
          <button class="minor" disabled={player.stoppingImport} onclick={()=>player.stopImport()}>{player.stoppingImport ? 'Останавливаем…' : 'Остановить'}</button>
        {:else}<p>{player.importing==='drop'?'Открываем файлы…':'Выберите музыку в окне Windows…'}</p>{/if}
      </div>
    {:else if report}
      <div class="status">
        <p>{summary}</p>
        <button class="minor" onclick={downloads}>{downloadsTitle} <ArrowRight /></button>
      </div>
      {#if report.error}<p class="hint">{report.error}</p>
      {:else if report.limited}<p class="hint">Достигнут лимит импорта. Выберите оставшиеся файлы отдельно.</p>
      {:else if !report.cancelled && !report.tracks.length && !report.duplicates}<p class="hint">Не нашли доступных аудиофайлов. Проверьте формат и убедитесь, что архив открывается без пароля.</p>
      {:else if report.skipped}<p class="hint">Некоторые файлы недоступны, повреждены или превышают лимит в 512 МБ.</p>{/if}
      {#if player.importListError}<p class="hint" role="alert">Треки остались в медиатеке. {player.importListError}</p>{/if}
      {#if lists.length}
        <div class="importLists">
          {#each lists as {list,cover,created},index (list.key)}
            <button class="importList" title="Открыть плейлист: {list.title}" onclick={()=>openPlaylists(list.key)}>
              {#if cover}<img alt="" src={cover} loading={index<6?'eager':'lazy'} />{:else}<ListMusic />{/if}
              <span class="text"><strong dir="auto">{list.title}</strong><small>{created?'Создан':'Уже в медиатеке'} · {trackCount(list.tracks.length)}</small></span><ArrowRight />
            </button>
          {/each}
        </div>
      {:else if report.groups?.length && !report.error && !report.cancelled && !report.limited}
        <button class="minor makeLists" disabled={busy || !shelves.ready || shelves.saving} onclick={()=>player.saveImportLists()}><ListMusic />{player.importListError?'Повторить сохранение':report.groups.length===1?'Сохранить как плейлист':'Сохранить отдельными плейлистами'}</button>
      {/if}
    {/if}
  </div>
  {#if latest.length && !player.importing && !player.arranging}
    <FilteredTracks {player} items={latest} source={{kind:'playlist',title:'Импорт'}}>
      {@render rows(latest)}
    </FilteredTracks>
  {/if}
</section>

<style>
  .localHead{display:flex;align-items:center;justify-content:space-between;gap:.75rem;flex-wrap:wrap;margin-top:1.6rem}
  .localHead h2{font-size:1.35rem}.autoLists{gap:.5rem}.autoLists span{display:grid;place-items:center;width:1.32rem;height:1.32rem;border-radius:.38rem;box-shadow:inset 0 0 0 1px var(--rule)}
  .autoLists[aria-checked=true],.makeLists{color:var(--accent-ink)}.autoLists[aria-checked=true] span{background:var(--accent-soft);box-shadow:inset 0 0 0 1px var(--accent-light)}
  .importLists{display:grid;grid-template-columns:repeat(auto-fit,minmax(min(100%,19rem),1fr));gap:.6rem;margin:.75rem 0 1rem}
  .importList{justify-content:start;gap:.85rem;text-align:left;border-radius:var(--round);padding:.7rem 1rem .7rem .7rem;background:var(--panel-surface);box-shadow:var(--panel-shadow)}
  .importList:hover{background:var(--accent-soft)}.importList .text{flex:1}.importList img{flex:none;width:3.6rem;aspect-ratio:1;border-radius:.68rem}.importList :global(svg){color:var(--accent-ink)}
  .importList strong{font-size:1.02rem}.importList small{color:var(--muted)}.makeLists{padding:.7rem 0}
  .choices{display:grid;grid-template-columns:repeat(3,minmax(0,1fr));gap:clamp(10px,1.5vw,24px);margin:clamp(14px,2.7vh,32px) 0 1rem}
  .choices button{--paper:#ffe2cd;--ink:#a34524;position:relative;display:flex;flex-direction:column;align-items:flex-start;justify-content:center;gap:.22rem;padding:clamp(16px,2vw,35px);text-align:left;white-space:normal;border-radius:var(--round);border:1px solid #68432412;background:linear-gradient(120deg,var(--paper),#fffaf4 120%);box-shadow:inset 0 1px #fffa,0 2px 6px #48231306}
  .choices .folder{--paper:#dbeadf;--ink:#316452}
  .choices .zip{--paper:#e9e2f5;--ink:#67508c}
  .choices button:enabled:hover{transform:translateY(-3px);border-color:color-mix(in srgb,var(--ink) 35%,transparent)}
  .symbol{color:var(--ink);background:#fff9;width:3.15rem;aspect-ratio:1;display:grid;place-items:center;border-radius:30%;margin-bottom:.75rem}
  .symbol :global(svg){width:1.65rem;height:1.65rem}
  .symbol{transition:transform var(--smooth) var(--ease)}
  .choices button:enabled:hover .symbol{transform:rotate(-6deg) scale(1.05)}
  .choices button > :global(svg){position:absolute;right:1.3rem;top:1.4rem;width:1.2rem;color:var(--ink);transform:rotate(-45deg)}
  strong{font-size:1.35rem;font-weight:770;letter-spacing:-.035em}
  small,.note{font-size:.92rem;line-height:1.5;color:#655d58}
  .note{margin:0 0 1rem}
  .status{display:flex;align-items:center;justify-content:space-between;gap:10px;flex-wrap:wrap;padding:.9rem 1.1rem;background:var(--tint);border-radius:12px;font-variant-numeric:tabular-nums;margin-bottom:.65rem}
  .status .minor{color:var(--accent-ink)}
  @media(max-width:850px),(max-height:650px){
    .choices button{padding:13px;justify-content:flex-start}
    .choices button > :global(svg){top:1rem;right:.85rem}
    .symbol{width:2.45rem;margin-bottom:.35rem}
    .symbol :global(svg){width:1.35rem;height:1.35rem}
    strong{font-size:1.16rem}small,.note{font-size:.85rem}
  }
</style>
