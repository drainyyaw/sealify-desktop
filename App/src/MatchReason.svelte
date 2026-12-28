<script lang="ts">
  import AudioLines from '@lucide/svelte/icons/audio-lines';
  import Info from '@lucide/svelte/icons/info';
  import type { Match } from './Affinity';
  let {match,title,reject}:{match:Match;title:string;reject?:()=>void}=$props();
  const id=$props.id();
  let panel:HTMLDivElement;
  function position(){
    if(!panel?.isConnected || !panel.matches(':popover-open'))return;
    const button=panel.previousElementSibling?.getBoundingClientRect();
    if(!button)return;
    panel.style.left=Math.max(10,Math.min(innerWidth-panel.offsetWidth-10,button.right-panel.offsetWidth))+'px';
    panel.style.top=Math.max(10,button.bottom+panel.offsetHeight+12<innerHeight ? button.bottom+5 : button.top-panel.offsetHeight-5)+'px';
  }
</script>

<button class="icon why" popovertarget={id} aria-label="Почему этот трек: {title}" title="{match.reasons.join(' · ')}">
  {#if match.audio}<AudioLines />{:else}<Info />{/if}
</button>
<div class="glassPopup whyPanel" popover="auto" {id} bind:this={panel} ontoggle={position}>
  <strong>Почему этот трек</strong>
  {#if match.anchor}<p>Ближе всего к «{match.anchor}»</p>{/if}
  <ul>{#each match.reasons as reason}<li>{reason}</li>{/each}</ul>
  <small>{match.audio?'Сравнили форму волны':'Без сравнения аудиоволн'}</small>
  {#if reject}<button class="minor dismiss" onclick={()=>{panel.hidePopover();reject?.();}}>Не рекомендовать в этом плейлисте</button>{/if}
</div>

<style>
  .dismiss{display:block;padding:.7rem 0 .1rem;color:var(--accent-ink);white-space:normal;text-align:left}
  .why{color:var(--accent-ink)}.whyPanel[popover]{inset:auto;width:min(23rem,90vw);max-height:65vh;padding:1.1rem 1.3rem;line-height:1.5;overflow-wrap:anywhere;font-size:.92rem}
  .whyPanel strong{font-size:1.05rem}.whyPanel p{margin-top:.4rem}.whyPanel small{color:var(--muted)}
  ul{padding-left:1.25rem;margin:.7rem 0}li::marker{color:var(--accent)}
</style>
