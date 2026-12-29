<script lang="ts">
  import ListMusic from '@lucide/svelte/icons/list-music';
  import Heart from '@lucide/svelte/icons/heart';
  import ArrowRight from '@lucide/svelte/icons/arrow-right';
  import Check from '@lucide/svelte/icons/check';
  import Loader from '@lucide/svelte/icons/loader-circle';
  import Search from '@lucide/svelte/icons/search';
  import { services, sourceName, viewPage } from './Catalog';
  import { artistLabel, uploadCredit } from './UploadCredit';
  import PlatformLogo from './PlatformLogo.svelte';
  import { accounts, likeTrackKey, likesLimit, likesLink } from './Likes';
  import type { Session } from './Session.svelte';
  import type { CloudTrack } from './SoundCloud';
  import TrackFilters from './TrackFilters.svelte';
  import { emptyFilters,trackView,type Filters } from './TrackFilters';
  import PopularityBadge from './PopularityBadge.svelte';

  let {player,open}:{player:Session;open:()=>void}=$props();
  const store=$derived(player.playlists);
  const transfer=$derived(player.playlistTransfer);
  const {likes,link,checking,report,progress,saved,error}=$derived(transfer);
  const profileInput=$derived(transfer.profileMode && !link || likes?.service==='soundcloud');
  const busy=$derived(store.busy);
  const sources=['soundcloud','yandex','spotify'] as const;
  let picker=$state<HTMLInputElement>();
  let input=$state<HTMLInputElement>();
  let expanded=$state(false);
  let missingExpanded=$state(false);
  let foundFilters=$state(emptyFilters());
  let missingFilters=$state(emptyFilters());
  const isLikes=$derived(!!likes || profileInput || !!(saved && likesLink(saved.url)));
  const previous=$derived(report && store.lists.find(item=>item.url===report?.playlist.url));
  const retryable=$derived(report?.issues.some(issue=>issue.reason!=='restricted'));
  const tracks=$derived(report?.playlist.tracks ?? []);
  const found=$derived(tracks.length);
  const retained=$derived.by(()=>{
    if (!likes || !previous) return 0;
    const old=new Set(previous.tracks.map(t=>likeTrackKey(t.url)));
    return tracks.reduce((n,t)=>n+Number(old.has(likeTrackKey(t.url))),0);
  });
  const skipped=$derived(report ? report.total-found-report.duplicates : 0);
  const unavailable=$derived(report ? skipped-report.missing.length-report.unchecked-report.issues.length : 0);
  const reasons={restricted:'Ограничение SoundCloud',incomplete:'Нет полных данных',network:'Сервис не ответил'};

  function reset() {
    transfer.reset();
    resetPreview();
  }
  function resetPreview(){
    expanded=missingExpanded=false;
    foundFilters=emptyFilters();missingFilters=emptyFilters();
  }

  function choose(service:typeof sources[number]) {
    reset();
    transfer.profileMode=service==='soundcloud';
    transfer.input=transfer.profileMode ? '' : accounts[service];
    if (transfer.profileMode) input?.focus();
  }

  function check(retry=false,selected?:File) {
    resetPreview();
    void transfer.check(retry,selected);
  }
</script>

{#snippet preview(items:CloudTrack[],filters:Filters,missing:boolean)}
  {const view=$derived(trackView(items,filters,player,t=>t))}
  <TrackFilters bind:filters={()=>filters,next=>{if(missing)missingFilters=next;else foundFilters=next;}} popularity={view.popularity}
    label={missing?'Поиск среди треков без совпадения':'Поиск в списке к переносу'} total={items.length} found={view.items.length} ready={player.counts.ready} />
  <ol>{#each view.items as row,i (row.url)}
    {const label=$derived(uploadCredit(row) ?? row)}
    <li value={(view.indices?.[i] ?? i)+1}>{artistLabel(label.artist,row)} — {label.title}{#if !missing}<small>{' · '}{sourceName(row)}</small>{/if}{#if view.popularity}
      {' · '}<PopularityBadge row={view.popularity.byId.get(row.url)} selected={filters.order?.source} />{/if}</li>
  {/each}</ol>
{/snippet}

<section class="transfer" aria-label="Перенос плейлистов и лайков">
  <div class="head">
    <span class="symbol">{#if isLikes}<Heart />{:else}<ListMusic />{/if}</span>
    <div><h2>{isLikes ? 'Лайки в отдельный плейлист' : 'Перенос плейлистов и лайков'}</h2><p>Яндекс Музыка · Spotify · SoundCloud</p></div>
  </div>
  {#if saved}
    <div class="actions">
      <strong class="queued" role="status">«{saved.title}» в медиатеке · Перенесено: {saved.tracks.length}</strong>
      <button class="minor" onclick={reset}>Ещё плейлист</button>
      <button class="solid" onclick={()=>{if (saved) store.selected=saved.url;reset();open();}}>Открыть плейлист <ArrowRight /></button>
    </div>
  {:else}
    <form onsubmit={e=>{e.preventDefault();if (checking || report) return; if (likes?.service==='spotify') picker?.click(); else check();}}>
      <input bind:this={input} type="text" aria-label="Ссылка на плейлист или лайки" placeholder={profileInput ? 'Имя профиля или soundcloud.com/имя/likes' : 'Ссылка на плейлист или soundcloud.com/имя/likes'} maxlength="2048"
        autocomplete="off" spellcheck="false" value={transfer.fileName || transfer.input} disabled={busy} readonly={checking}
        oninput={e=>{if (profileInput) transfer.profileMode=true;reset();transfer.input=e.currentTarget.value;}} />
      {#if checking || report}
        <button class="minor" type="button" disabled={busy} onclick={reset}>Отмена</button>
      {:else}
        {#if error}<button class="minor" type="button" onclick={reset}>Отмена</button>{/if}
        <button class="solid" disabled={!transfer.input.trim() || busy}><Search />{likes?.service==='spotify' ? 'Выбрать JSON' : 'Найти треки'}</button>
      {/if}
    </form>
    <input bind:this={picker} type="file" accept=".json,application/json" hidden aria-label="YourLibrary.json" onchange={e=>{
      const selected=e.currentTarget.files?.[0];
      e.currentTarget.value='';
      if (selected && likes?.service==='spotify' && !busy && !checking && !report) check(false,selected);
    }} />
    {#if checking}
      <div class="checking" role="status"><Loader class="spin" />
        {#if progress?.individual!=null}
          {progress.individual ? `Проверено: ${progress.received} из ${progress.total}` : 'Загружаем треклист SoundCloud'} · Найдено: {progress.found} из {progress.total}
        {:else if progress?.checked!=null}
          Проверено: {progress.checked} из {progress.received} · Найдено: {progress.found}
        {:else if progress}Получено: {progress.received}{#if progress.total!=null} из {progress.total}{/if}{#if progress.found!=null} · Найдено: {progress.found}{/if}
        {:else}Получаем треклист…{/if}
      </div>
    {:else if report && link}
      <div class="summary" role="status">
        <div class="name"><strong>{report.playlist.title}</strong>
          {#if link.service==='spotify' && !likes}<button class="minor" onclick={()=>link && void viewPage(link.url).catch(e=>player.error=String(e))}>Открыть в Spotify</button>
          {:else}<span><PlatformLogo source={link.service} /> {services[link.service]}</span>{/if}
        </div>
        <div class="numbers"><strong>Найдено треков: {found} из {report.total}</strong>
          {#if likes && previous}<span>Новых: {found-retained}</span><span>Уже в плейлисте: {retained}</span>{/if}
          <span>Пропущено: {likes ? skipped-report.unchecked : skipped}</span>{#if report.duplicates}<span>Повторы: {report.duplicates}</span>{/if}
        </div>
        <div class="meter"><i style:width="{found / (report.total || 1) * 100}%"></i></div>
      </div>
      {#if report.guestSpotify}<p>Без регистрации Spotify отдаёт часть списка, до 100 позиций.</p>{/if}
      {#if report.issues.length}
        <details><summary>Пропуски SoundCloud · {report.issues.length}</summary>
          <ol>{#each report.issues as issue (issue.position)}<li value={issue.position}>{issue.title || 'Трек'} · {reasons[issue.reason]}</li>{/each}</ol>
        </details>
        {#if retryable}
          <button class="minor" disabled={store.busy} onclick={()=>check(true)}>Повторить проверку</button>
        {/if}
      {/if}
      {#if likes?.handle && report.unchecked>Math.max(0,report.total-likesLimit)}
        <p>SoundCloud показал {report.total-report.unchecked} из {report.total} лайков. Сервис не вернул остальные: {report.unchecked}.</p>
        {#if !retryable}<button class="minor" disabled={busy} onclick={()=>check(true)}>Повторить проверку</button>{/if}
      {:else if report.unchecked}<p>За пределами лимита проверки: {report.unchecked}.</p>{/if}
      {#if report.failures}<p>Каталоги не ответили для части треков: {report.failures}. Попробуйте ещё раз позже.</p>{/if}
      {#if found}
        <details ontoggle={e=>expanded=e.currentTarget.open}><summary>К переносу · {found}</summary>
          {#if expanded}{@render preview(tracks,foundFilters,false)}{/if}
        </details>
      {/if}
      {#if report.missing.length}
        <details ontoggle={e=>missingExpanded=e.currentTarget.open}><summary>Без совпадения · {report.missing.length}</summary>
          {#if missingExpanded}{@render preview(report.missing,missingFilters,true)}{/if}
        </details>
      {/if}
      {#if unavailable>0}<p>Недоступные или неподдерживаемые позиции: {unavailable}.</p>{/if}
      {#if found}
        {#if previous && likes && retained<previous.tracks.length}
          <p role="alert">При замене из плейлиста исчезнут треки, которых нет в новом списке: {previous.tracks.length-retained}.</p>
        {:else if previous && found<previous.tracks.length}
          <p role="alert">Сейчас найдено меньше треков, чем сохранено. При замене останутся только найденные записи.</p>
        {/if}
        <div class="actions">
          <p>{previous ? `Заменить сохранённый плейлист «${previous.title}» (${previous.tracks.length})?` : 'Сохранить найденные треки отдельным плейлистом в Sealify?'}
            {#if likes} «Любимые» останутся без изменений.{/if}</p>
          <button class="solid" disabled={busy} onclick={()=>transfer.confirm()}>
            {#if transfer.saving}<Loader class="spin" />Сохраняем…{:else}<Check />{previous ? 'Подтвердить замену' : 'Подтвердить перенос'} · {found}{/if}
          </button>
        </div>
      {:else if likes}<p role="status">Не нашли доступных треков в лайках.</p>
      {:else}<p>{report.total ? 'Не нашли подходящих записей для переноса.' : 'В доступной части плейлиста нет треков.'}</p>{/if}
    {:else}
      <div class="likesSources" role="group" aria-label="Перенос лайков">
        <span><Heart />Лайки в плейлист</span>
        {#each sources as service}
          <button disabled={busy} aria-label={`Лайки · ${services[service]}`} aria-pressed={service==='soundcloud' ? profileInput : likes?.service===service}
            onclick={()=>choose(service)}><PlatformLogo source={service} />{services[service]}</button>
        {/each}
      </div>
      <p>{#if likes?.handle}Проверим публичные лайки @{likes.handle}. Все найденные треки попадут в отдельный плейлист.
      {:else if likes?.service==='soundcloud'}Замените «you» на имя из адреса своего профиля SoundCloud.
      {:else if profileInput}Введите имя из адреса профиля SoundCloud или вставьте ссылку на публичные лайки.
      {:else if likes?.service==='spotify'}Выберите YourLibrary.json из экспорта Spotify. Файл обрабатывается на компьютере. В плейлисте сохранятся ссылки на треки, доступность звука проверяется при запуске.
      {:else if likes}Проверим лайки подключённого аккаунта {services[likes.service]}. Все найденные треки попадут в отдельный плейлист.
      {:else if link?.service==='spotify'}Для поиска совпадений Sealify отправит исполнителей и названия в Яндекс Музыку, Deezer и YouTube Music.
      {:else if link?.service==='soundcloud'}Нужен открытый плейлист с разрешённым встраиванием.
      {:else}Сначала покажем совпадения. После подтверждения сохраним список без скачивания аудио.{/if}</p>
    {/if}
  {/if}
  {#if error}<p role="alert">{error}</p>{/if}
</section>

<style>
  .transfer{margin:1.25rem 0;padding:1.3rem 1.45rem;border-radius:var(--round);border:1px solid var(--rule);background:linear-gradient(115deg,var(--accent-faint),transparent 85%),var(--panel-surface);box-shadow:var(--panel-shadow);font-variant-numeric:tabular-nums}
  .head,form,.actions,.checking,.name,.numbers{display:flex;align-items:center;gap:1rem}
  .symbol{background:var(--accent-soft);color:var(--accent-ink);padding:.75rem;display:grid;place-items:center;border-radius:14px}
  .symbol :global(svg){width:1.65rem;height:1.65rem}
  h2{font-size:1.35rem;letter-spacing:-.035em;margin-bottom:.14rem}
  p,small,.numbers span,.name span{font-size:.9rem;color:var(--muted);line-height:1.45}
  p,strong,li{overflow-wrap:anywhere}
  form,.actions,.checking{margin-top:1rem}
  input{flex:1;min-width:0;font:inherit;color:inherit;background:var(--card);border:1px solid var(--rule);padding:.72rem 1rem;border-radius:12px}
  input:focus-visible{outline:2px solid var(--accent);outline-offset:1px}
  .solid{height:2.9rem;padding:0 1.25rem}
  .minor{padding:.5rem;flex-shrink:0}
  .transfer>p{margin-top:.65rem}
  .likesSources,.likesSources span{display:flex;align-items:center;gap:.5rem;flex-wrap:wrap}
  .likesSources{margin-top:.8rem;font-size:.89rem;font-weight:680}
  .likesSources span{margin-right:.25rem}
  .likesSources>span :global(svg){width:1.1rem;color:var(--accent);fill:currentColor}
  .likesSources button{border-radius:99px;padding:.5rem .85rem;background:var(--tint)}
  .likesSources button:hover,.likesSources button[aria-pressed=true]{background:var(--accent-soft);color:var(--accent-ink)}
  .summary{margin:1rem 0 .7rem}
  .name,.actions,.numbers{justify-content:space-between;flex-wrap:wrap;gap:.4rem 1rem}
  .name strong{font-size:1.15rem}
  .numbers{margin:.55rem 0;justify-content:flex-start}
  .numbers strong,.checking{color:var(--accent-ink)}
  .meter{height:.42rem;border-radius:12px;background:var(--rule);overflow:hidden}
  .meter i{display:block;height:100%;background:var(--accent);border-radius:inherit}
  details{margin-top:.65rem;font-size:.91rem}
  summary{cursor:pointer;font-weight:680}
  ol{padding-left:2.35rem;line-height:1.9;max-height:12rem;overflow:auto;user-select:text}
  .actions p,.actions strong{flex:1;min-width:12rem}
  [role=alert]{color:var(--accent-ink);user-select:text}
  @media(max-height:650px),(max-width:820px){.transfer{padding:1rem;margin:.85rem 0}.solid{height:2.6rem;padding:0 1rem;font-size:.9rem}form,.actions{margin-top:.65rem}}
</style>
