<script lang="ts">
  import type { Snippet } from 'svelte';
  import type { PlaybackList,Session } from './Session.svelte';
  import type { CloudTrack } from './SoundCloud';
  import { trackInfo } from './TrackInfo';
  import { playlistLayout } from './IntelligentQueue';
  import FlowLink from './FlowLink.svelte';
  import TrackWindow from './TrackWindow.svelte';

  let {player,tracks,musicRow}:{player:Session;tracks:CloudTrack[];musicRow:Snippet<[CloudTrack,number,PlaybackList?]>}=$props();
  const view=$derived(playlistLayout(tracks,t=>t.url,player.flow.pairs));
</script>

<TrackWindow items={view.items} keyOf={t=>t.url} links={view.links}>
  {#snippet children(track,i,playback)}
    {@render musicRow(track,i,playback)}
    {#if !playback && view.links?.target(i)}
      <FlowLink {player} from={trackInfo(track)} to={trackInfo(view.items[i+1])} />
    {/if}
  {/snippet}
</TrackWindow>
