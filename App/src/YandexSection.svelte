<script lang="ts">
  import { catalogPage, musicPage, uniqueTracks, yandexTrack } from './Catalog';
  import Download from '@lucide/svelte/icons/download';
  import LoaderCircle from '@lucide/svelte/icons/loader-circle';
  import type { Session } from './Session.svelte';
  import { downloadsTitle } from './Player';

  let { player }: { player: Session } = $props();
  const yandex = $derived(player.yandex);

  let downloadUrl = $state('');
  let downloading = $state(false);
  let downloadDone = $state('');

  async function download(url: string) {
    if (downloading || player.batch || !yandex.musicAccess) return;
    const page=catalogPage(/^\d+$/.test(url) ? `https://music.yandex.ru/track/${url}` : url);
    if (!page || !/^https:\/\/music\.yandex\.ru\/(?:album\/[1-9]\d*(?:\/track\/[1-9]\d*)?|track\/[1-9]\d*)$/.test(page)) {
      player.error='Вставьте ссылку на трек или альбом Яндекс Музыки.';
      return;
    }
    downloading = true;
    downloadDone = '';
    player.error='';
    try {
      const data=await musicPage(page);
      if (!yandex.musicAccess) return;
      if (data.provider!=='yandex' || !data.tracks.length || !data.tracks.every(yandexTrack)) throw 'Яндекс Музыка не вернула треки.';
      const tracks=uniqueTracks(data.tracks).filter(t=>!player.offline.has(t.url));
      if (!tracks.length) {downloadDone=`Уже в «${downloadsTitle}»`;return;}
      if (player.batch || player.confirmation) throw 'Дождитесь завершения текущей загрузки.';
      if (tracks.length===1) await player.save(tracks[0]);
      else await player.downloadPlan({id:page,title:data.title,tracks});
      const saved=tracks.filter(track=>player.offline.has(track.url)).length;
      downloadDone=`Добавлено: ${saved}${saved<tracks.length ? ` · Осталось: ${tracks.length-saved}` : ''}`;
      if (saved===tracks.length) downloadUrl = '';
    } catch (error) {
      player.error = String(error);
    } finally { downloading = false; }
  }
</script>

{#if !yandex.username}
  <small>Поиск доступен без входа. Вход откроет Яндекс Музыку в браузере — если вы уже вошли, привязка произойдёт сама.</small>
{/if}

{#if yandex.username && !yandex.musicAccess}
  <small>Яндекс ID подтверждает профиль. Доступ к музыке и подписке определяет плеер Яндекса.</small>
{:else if yandex.username && yandex.musicAccess}
  <small>Кнопка «Скачать» есть в поиске и в нижнем плеере. Сохранённые треки появятся в «Медиатека → Все плейлисты → {downloadsTitle}».</small>
  <div class="yandexDownload">
    <label>Ссылка на альбом или трек
      <input type="text" bind:value={downloadUrl} disabled={downloading} placeholder="https://music.yandex.ru/album/33010065" />
    </label>
    <button disabled={downloading || !!player.batch || !downloadUrl.trim()} onclick={() => download(downloadUrl.trim())}>
      {#if downloading}<LoaderCircle class="spin" />Скачиваем…{:else}<Download />Скачать в медиатеку{/if}
    </button>
  </div>
{/if}
{#if downloadDone}<small>{downloadDone}</small>{/if}

<style>
  .yandexDownload{display:flex;align-items:end;gap:.6rem;flex-wrap:wrap;margin:.6rem 0}
  .yandexDownload label{flex:1;min-width:min(100%,15rem)}
  .yandexDownload label{display:grid;gap:.3rem;font-size:.94rem;font-weight:700}
  input{padding:.7rem;border-radius:11px;border:1px solid var(--rule);font:inherit;color:inherit;background:var(--card)}
  input:focus-visible{outline:2px solid var(--accent-ink)}
  small{display:block;font-size:.87rem;color:var(--muted);line-height:1.55;overflow-wrap:anywhere;user-select:text}
</style>
