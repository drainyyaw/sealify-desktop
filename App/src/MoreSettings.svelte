<script lang="ts">
  import { musicServices, playbackProviders, providers, services, type Service } from './Catalog';
  import type { Preferences } from './Preferences.svelte';
  import type { Session } from './Session.svelte';
  import RecentSettings from './RecentSettings.svelte';
  import RotationSettings from './RotationSettings.svelte';
  import PlatformLogo from './PlatformLogo.svelte';
  const shortcuts=['soundcloud','spotify',...musicServices] as const;
  let {player,preferences,openSource,openRecommendations}:{player:Session;preferences:Preferences;openSource:(id:Service)=>void;openRecommendations:()=>void}=$props();
  const shuffle=[['enabled','Перемешивать треки'],['randomStart','Начинать со случайного трека'],['separateArtists','Чередовать исполнителей']] as const;
</script>

<RecentSettings {player} />
<details class="shuffleSettings">
  <summary>Перемешивание</summary>
  {#each shuffle as [key,label]}
    <button class="prefRow" role="switch" aria-checked={preferences.shuffle[key]} disabled={!preferences.ready}
      onclick={()=>preferences.setShuffle({[key]:!preferences.shuffle[key]})}>{label}<i aria-hidden="true"></i></button>
  {/each}
  <RotationSettings {player} {preferences} />
</details>
<button class="prefRow" onclick={openRecommendations}>Рекомендации<span aria-hidden="true">→</span></button>
<details>
  <summary>Поиск и воспроизведение</summary>
  <button class="prefRow" id="lyrics-repeats" role="switch" aria-checked={!preferences.value.disableLyricRepeats} disabled={!preferences.ready}
    onclick={()=>preferences.toggleLyricRepeats()}>Автоматически восстанавливать повторы<i aria-hidden="true"></i></button>
  <label class="prefRow">Искать по умолчанию
    <select disabled={!preferences.ready} value={preferences.searchSource} onchange={e=>preferences.setSource('searchSource',e.currentTarget.value)}>
      {#each providers as source}<option value={source}>{services[source]}</option>{/each}
    </select>
  </label>
  <label class="prefRow">Включать в первую очередь
    <select data-playback disabled={!preferences.ready} value={preferences.playbackSource} onchange={e=>preferences.setSource('playbackSource',e.currentTarget.value)}>
      {#each playbackProviders as source}<option value={source}>{source==='all'?'Автоматически':services[source]}</option>{/each}
    </select>
  </label>
  <button class="prefRow" role="switch" aria-checked={!preferences.value.disableFailover} disabled={!preferences.ready} onclick={()=>preferences.toggleFailover()}>Автоматически менять источник<i aria-hidden="true"></i></button>
  <button class="prefRow" role="switch" aria-checked={!preferences.value.disableFileMatching} disabled={!preferences.ready} onclick={()=>preferences.toggleFileMatching()}>Искать оформление файлов в каталогах<i aria-hidden="true"></i></button>
  <small>Поиск по названию и исполнителю из тегов. Звук остаётся на компьютере.</small>
  <div class="catalogs">
    {#each shortcuts as source}
      <button onclick={()=>openSource(source)}><PlatformLogo {source} />{services[source]}</button>
    {/each}
    {#each preferences.vkPlaylists as list (list)}
      <button onclick={()=>preferences.setVKPlaylist(list,false)}>Убрать из поиска VK · {list.split('/').at(-1)}</button>
    {/each}
  </div>
</details>
<style>
  details{padding-block:.4rem;border-bottom:1px solid var(--rule)}
  summary{cursor:pointer;padding:.6rem 0;font-weight:710}
  summary:hover,.catalogs button:hover{color:var(--accent-ink)}
  .catalogs{display:flex;flex-wrap:wrap;gap:.5rem}
  select,.catalogs button{color:inherit;background:var(--tint);border:1px solid var(--rule);padding:.55rem .8rem;border-radius:.7rem;font:inherit;cursor:pointer}
</style>
