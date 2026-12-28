<script lang="ts">
  import type {Snippet} from 'svelte';
  import ArrowLeft from '@lucide/svelte/icons/arrow-left';
  import Search from '@lucide/svelte/icons/search';
  import { services, type ProfileService } from './Catalog';
  import type { Session } from './Session.svelte';
  import type { CloudTrack } from './SoundCloud';
  import AccountPanel from './AccountPanel.svelte';
  import PlatformLogo from './PlatformLogo.svelte';
  import TrackWindow from './TrackWindow.svelte';
  import FilteredTracks from './FilteredTracks.svelte';

  let {player,service,favorites,back,from,openSource,musicRow}:{
    favorites:CloudTrack[];
    player:Session;service:ProfileService;back:()=>void;from:string;
    openSource:(service:ProfileService)=>void;
    musicRow:Snippet<[CloudTrack,number]>;
  }=$props();
</script>

<section class="serviceProfile" aria-label={`Профиль ${services[service]}`}>
  <button class="minor goBack" aria-label="Назад" onclick={back}><ArrowLeft />{from}</button>
  <div class="sectionHead">
    <h1><PlatformLogo source={service} />{services[service]}</h1>
    <button class="solid" onclick={()=>openSource(service)}><Search />Искать в {service==='yandex' ? 'Яндекс Музыке' : services[service]}</button>
  </div>
  <AccountPanel {player} {service} />
  <div class="sectionHead"><h2>Любимые в Sealify <span class="count">{favorites.length}</span></h2></div>
  {#if !favorites.length}
    <p class="hint">Отметьте сердечком трек этого сервиса, чтобы он появился здесь.</p>
  {:else}
    <FilteredTracks {player} items={favorites} source={{kind:'profile',title:services[service]}}>
      <TrackWindow items={favorites} keyOf={track=>track.url} children={musicRow} />
    </FilteredTracks>
  {/if}
</section>

<style>
  .goBack{padding:.45rem 0}
  h1{display:flex;align-items:center;gap:.4em;--logo-size:1em;font-size:clamp(1.9rem,3vw,3rem);letter-spacing:-.055em}
  .solid{height:2.75rem;padding-inline:1rem;font-size:.92rem}
  .sectionHead{flex-wrap:wrap;margin-block:1.4rem .8rem}
</style>
