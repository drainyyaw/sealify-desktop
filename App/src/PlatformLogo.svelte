<script lang="ts">
  import marks from './Assets/Platforms/marks.json';
  import type { Service } from './Catalog';

  let {source,tile=false}:{source:Exclude<Service,'all'>|'discord'|'genius';tile?:boolean}=$props();
  const mark=$derived(marks[source]);
</script>

<span class={['platformLogo',{tile}]} data-logo-source={source} aria-hidden="true">
  <svg viewBox={mark.viewBox} focusable="false" fill="currentColor"><path d={mark.d} /></svg>
</span>

<style>
  .platformLogo{display:inline-grid;place-items:center;vertical-align:middle;flex:none;align-self:center;
    width:var(--logo-size,1.16rem);height:var(--logo-size,1.16rem);color:var(--accent);line-height:0;
    pointer-events:none;user-select:none;transform:none;scale:none;rotate:none;transition:none;animation:none}
  .platformLogo[data-logo-source=soundcloud]{width:var(--cloud-width,1.65rem)}
  .platformLogo.tile{width:3.5rem;height:3.5rem;border-radius:26%;background:var(--accent-soft);box-shadow:inset 0 0 0 1px color-mix(in srgb,var(--accent) 24%,transparent)}
  .platformLogo svg{display:block;width:100%;height:100%;pointer-events:none;color:inherit;fill:currentColor;stroke:none;transform:none;scale:none;rotate:none;transition:none;animation:none}
  .platformLogo.tile svg{width:64%;height:64%}
  .platformLogo.tile[data-logo-source=yandex] svg{width:68%;height:68%}
  @media(forced-colors:active){.platformLogo{color:CanvasText}}
</style>
