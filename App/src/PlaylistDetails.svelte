<script lang="ts">
  import type {Details} from './Shelves.svelte';
  let {info}:{info?:Details}=$props();
</script>

{#if info?.description}<p dir="auto">{info.description}</p>{/if}
{#if info?.tags.length}
  <div class="playlistTags" aria-label="Метки плейлиста">
    {#each info.tags as tag}<span dir="auto">{tag}</span>{/each}
  </div>
{/if}

<style>
  p{font-size:.95rem;color:inherit;line-height:1.5;white-space:pre-wrap;overflow-wrap:anywhere;user-select:text;margin-top:.4rem}
  .playlistTags{display:flex;flex-wrap:wrap;gap:.38rem;margin-top:.6rem}.playlistTags span{background:var(--tint);border:1px solid var(--rule);padding:.22rem .68rem;border-radius:3rem;font-size:.82rem;overflow-wrap:anywhere;font-weight:650}
</style>
