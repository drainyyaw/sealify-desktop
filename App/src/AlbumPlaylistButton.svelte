<script lang="ts">
  import { getContext } from 'svelte';
  import ListPlus from '@lucide/svelte/icons/list-plus';
  import ListChecks from '@lucide/svelte/icons/list-checks';
  import Loader from '@lucide/svelte/icons/loader-circle';
  import { playlistNavigation, type AlbumSelection } from './AlbumPlaylist';
  import { albumKey, type AlbumRef } from './AlbumRef';
  import type { Session } from './Session.svelte';

  let {player,item,tracks,rows,set}:{player:Session;item:AlbumRef}&AlbumSelection=$props();
  const open=getContext<(key:string)=>void>(playlistNavigation);
  const shelves=$derived(player.playlists.shelves);
  const id=$derived(albumKey(item.page));
  const existing=$derived(shelves.albums.get(id));
  const loading=$derived(player.savingAlbum===id);
  const action=$derived(existing?'Открыть плейлист':loading?'Создаём плейлист':'Сохранить альбом как плейлист');
  function save(){
    if(existing)open(existing.key);
    else void player.saveAlbum(item,{tracks,rows,set});
  }
</script>

<button type="button" class={['icon','albumPlaylist',{saved:!!existing}]} aria-busy={loading}
  disabled={!shelves.ready||(!existing&&(!!player.savingAlbum||shelves.saving))}
  title={shelves.ready?action:shelves.error||'Загрузка плейлистов…'} aria-label="{action}: {existing?.title??item.title}" onclick={save}>
  {#if loading}<Loader class="spin" />{:else if existing}<ListChecks />{:else}<ListPlus />{/if}
</button>
