<script lang="ts">
  import Disc from '@lucide/svelte/icons/disc-3';
  import { services } from './Catalog';
  import { coverImage } from './Artwork';
  import { trackCount } from './Artists';
  import type { AlbumCard } from './AlbumSearch';
  import TrackTitle from './TrackTitle.svelte';
  import { artistLabel } from './UploadCredit';
  import PlatformLogo from './PlatformLogo.svelte';
  import AlbumPlaylistButton from './AlbumPlaylistButton.svelte';
  import { albumRef } from './AlbumRef';
  import type { Session } from './Session.svelte';

  let {items,openAlbum,player}:{items:AlbumCard[];openAlbum:(card:AlbumCard)=>void;player:Session}=$props();
</script>

<div class="albumResults">
  {#each items as card (card.page)}
    {const meta=$derived([services[card.provider],card.date?.slice(0,4),card.count && trackCount(card.count)].filter(Boolean).join(' · '))}
    <div class="albumResult">
      <button class="artistCard glassTile" data-album={card.page} aria-label={`Открыть альбом: ${card.artist} — ${card.title} · ${services[card.provider]}`}
        title={`${card.artist} — ${card.title} · ${meta}`} onclick={()=>openAlbum(card)}>
        <span class="sleeve"><Disc />{#if card.artwork}<img alt="" loading="lazy" referrerpolicy="no-referrer" {...coverImage(card.artwork,'card')} />{/if}</span>
        <span class="text"><TrackTitle item={card} /><small>{artistLabel(card.artist)}</small><small><PlatformLogo source={card.provider} /> {meta}</small></span>
      </button>
      <AlbumPlaylistButton {player} item={albumRef(card)} />
    </div>
  {/each}
</div>

<style>
  .albumResults{display:grid;grid-template-columns:repeat(auto-fit,minmax(min(100%,19rem),1fr));gap:.7rem}
  .artistCard{min-width:0;gap:.8rem}
  .sleeve{position:relative;flex:none;display:grid;place-items:center;width:4rem;aspect-ratio:1;background:var(--accent-soft);color:var(--accent-ink);border-radius:9px;overflow:hidden}
  img{position:absolute;inset:0;width:100%;height:100%;object-fit:cover}
  .text{display:block;min-width:0}
  .text small:last-child{font-size:.78rem;color:var(--accent-ink)}
</style>
