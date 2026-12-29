<script lang="ts">
  import Refresh from '@lucide/svelte/icons/refresh-cw';
  import ExternalLink from '@lucide/svelte/icons/external-link';
  import PlatformLogo from './PlatformLogo.svelte';
  import TagEditor from './TagEditor.svelte';
  import { services, sourceName, sourceOf } from './Catalog';
  import { matchRequest } from './FileMatching';
  import type { FileInfo } from './FileMetadata';
  import type { Session, Song } from './Session.svelte';
  import { analyseAudio, keyName, type Acoustics } from './Acoustics';
  import { recording } from './DiscoveryContext';

  let {player,song,file,visit}:{player:Session;song:Song;file?:FileInfo;visit:(url:string)=>void}=$props();
  let audio=$state.raw<Acoustics|null>();
  const origin=$derived(file?.origin);
  const links=$derived(player.files.links);
  const match=$derived(song.fileMatch);
  const status=$derived(links.status(song.id));
  const matching=$derived(status==='waiting' || status==='searching');
  const eligible=$derived(song.local!==undefined && file && !file.edits && !!matchRequest(file,song.durationMs));
  const tags=$derived(file?.tags);
  const key=$derived(audio?.harmony?.key);
  const sound=$derived([song.format,tags?.sampleRate && `${tags.sampleRate/1000} кГц`,
    tags?.channels===2?'Стерео':tags?.channels===1?'Моно':tags?.channels && `${tags.channels} кан.`,
    file?.bytes && `${(file.bytes/1048576).toFixed(1)} МБ`].filter(Boolean).join(' · '));
  const fields:Record<string,string>={title:'Название',artist:'Исполнитель / канал',album:'Альбом',albumArtist:'Исполнитель альбома',
    composer:'Композитор',genre:'Жанр',date:'Дата',track:'Номер',label:'Издатель',isrc:'ISRC',bpm:'BPM',source:'URL',
    comment:'Комментарий',encoder:'Кодировщик',sampleRate:'Частота, Гц',channels:'Каналы'};
  const entries=$derived(Object.entries(file?.originalTags??{}).filter(([name,value])=>fields[name] && value!=null && value!==''));
  $effect(()=>{
    const profile=player.discoverySettings.profile('system:tracks');
    audio=undefined;
    if(!file || !player.discoverySettings.enabled || !profile.sound)return;
    const task=new AbortController();
    void analyseAudio(recording(song),true,task.signal,profile).then(value=>{
      if(!task.signal.aborted)audio=value??null;
    }).catch(()=>{if(!task.signal.aborted)audio=null;});
    return ()=>task.abort();
  });
</script>

<section class="fileDetails" aria-label="Сведения из файла">
  <div class="heading">
    <h2>Из файла</h2>
    <button class="minor" disabled={player.files.busy} onclick={()=>player.files.scan([song.id],true)}>
      <Refresh class={player.files.busy?'spin':''} />{player.files.busy?'Читаем теги…':'Обновить теги'}
    </button>
  </div>
  {#if player.files.error}<p role="status">{player.files.error}</p>{/if}
  {#if file}
    <div class="fileSound">
      {#if origin}
        <button class="origin" title={origin.url} onclick={()=>visit(origin.url)}>
          <PlatformLogo source={origin.provider} />Открыть в {services[origin.provider]}<ExternalLink />
        </button>
      {/if}
      {#if file.channel}<div class="channel">Канал · <bdi>{file.channel}</bdi></div>{/if}
      {#if file.channelOnly}<small>Исполнитель не указан в файле</small>
      {:else if file.inferred}<small>Имя взято из названия {file.tagged?'записи':'файла'}</small>{/if}
      {#if audio}
        <div class="dynamics" aria-hidden="true">{#each audio.shape as height}<i style:height={`${Math.max(4,height*100)}%`}></i>{/each}</div>
        <div class="measured">По фрагменту{#if audio.bpm} · ≈ {audio.bpm} BPM{/if}{#if key!=null} · {keyName(key)}{/if}</div>
      {/if}
      <small>{sound}</small>
    </div>
    {#if song.local!==undefined}
      <TagEditor files={player.files} {song} {file} />
    {/if}
    {#if eligible}
      <div class="recordingLinks" aria-label="Совпадения в каталогах" aria-busy={matching}>
        {#if match?.tracks.length}
          <strong>Эта запись на площадках</strong>
          <div class="locations">
            {#each match.tracks as track (track.url)}
              <button class="minor matchedPage" title="{track.artist} — {track.title}{track.albumTitle?' · '+track.albumTitle:''}" onclick={()=>visit(track.url)}>
                <PlatformLogo source={sourceOf(track)} />{sourceName(track)}<ExternalLink />
              </button>
            {/each}
          </div>
          <small>{#if match.cover}Обложка · {sourceName(match.tracks[0])}. {/if}Звук · локальный файл.</small>
        {:else if match?.profile}<small>Совпал исполнитель. Для этой версии сохранили оформление файла.</small>
        {:else if status==='disabled'}<small>Используется оформление файла.</small>
        {:else if status==='done'}<small>Точного совпадения в каталогах нет.</small>
        {:else if status==='failed'}<small>Каталоги не ответили.</small>{/if}
        <div class="locations">
          {#if matching}<small role="status">{status==='waiting'?'В очереди на поиск…':'Сверяем запись с каталогами…'}</small>
          {:else}<button class="minor retryMatch" onclick={()=>links.retry(song.id)}>{status==='disabled' || !status?'Найти оформление онлайн':'Проверить снова'}</button>{/if}
          {#if match?.profile || matching}<button class="minor resetMatch" onclick={()=>links.reset(song.id)}>{match?.profile?'Вернуть оформление файла':'Отменить поиск'}</button>{/if}
        </div>
        {#if links.error}<small role="status">{links.error}</small>{/if}
      </div>
    {/if}
    {#if tags?.description}
      <details class="fileDescription"><summary>Описание</summary><p dir="auto">{tags.description}</p></details>
    {/if}
    {#if entries.length}
      <details class="fileTags"><summary>Исходные теги</summary>
        {#if (match?.cover || file.edits) && song.originalArtwork}<img class="embeddedPreview" alt="Обложка из файла" src={song.originalArtwork} />{/if}
        <dl>{#each entries as [name,value]}<div><dt>{fields[name]}</dt><dd dir="auto">{value}</dd></div>{/each}</dl>
      </details>
    {/if}
  {:else if !player.files.busy}<p>Теги файла недоступны.</p>{/if}
</section>

<style>
  .recordingLinks{padding:.6rem 0 .8rem;border-bottom:1px solid var(--rule);line-height:1.45}
  .locations{display:flex;flex-wrap:wrap;gap:.45rem .85rem;margin-top:.55rem;align-items:center}
  .locations .minor{font-size:.85rem;white-space:normal;text-align:left;color:var(--accent-ink)}
  .locations .matchedPage{padding:.38rem .68rem;border-radius:2rem;background:var(--tint);gap:.4rem}
  .matchedPage>:global(svg){width:.9rem;height:.9rem}.locations .minor:hover{text-decoration:underline}
  .embeddedPreview{width:min(100%,18rem);border-radius:.8rem;margin-bottom:.7rem}
  .fileDetails{min-width:0;user-select:text}.heading,.origin,.dynamics{display:flex;align-items:center;gap:.5rem}
  .heading{justify-content:space-between;flex-wrap:wrap}.fileSound{background:var(--tint);padding:1.2rem;margin:1.15rem 0 .5rem;border-radius:var(--round);line-height:1.5}
  .origin{color:var(--accent-ink);font-weight:740;--logo-size:1.5rem}.origin:hover{text-decoration:underline}.origin>:global(svg){width:1rem}
  .channel,.measured{margin-top:.4rem;font-weight:650}.dynamics{height:2rem;gap:.26rem;margin:.8rem 0 .45rem}
  i{flex:1;background:var(--accent);border-radius:.22rem;opacity:.75}small,dt{color:var(--muted);font-size:.86rem}small{display:block;margin-top:.3rem}
  summary{padding:.78rem 0;cursor:pointer;font-weight:680;color:var(--accent-ink)}details+details{border-top:1px solid var(--rule)}
  dl,p{margin:0 0 .8rem;font-size:.91rem;line-height:1.52}p,dd{white-space:pre-wrap;overflow-wrap:anywhere}
  dl>div{display:grid;grid-template-columns:minmax(5rem,32%) minmax(0,1fr);gap:.5rem;padding:.3rem 0}dd{margin:0}
</style>
