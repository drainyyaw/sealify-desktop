<script lang="ts">
  import { modes,type Discovery } from './Affinity';
  import type { Session } from './Session.svelte';
  let {player,disabled=false,change}:{player:Session;disabled?:boolean;change?:()=>void}=$props();
  const keys=Object.keys(modes) as Discovery[];
  const hints={balanced:'Звук, общие участники, стили и похожие записи',sound:'Больше веса темпу, динамике и частотному балансу',explore:'Выше новые исполнители, ниже недавние и любимые треки'};
  function select(mode:Discovery){
    if(player.discovery===mode)return;
    player.discovery=mode;
    change?.();
  }
</script>

<div class="discoveryMode" role="group" aria-label="Режим рекомендаций">
  {#each keys as mode}
    <button {disabled} title={hints[mode]} aria-pressed={player.discovery===mode} onclick={()=>select(mode)}>{modes[mode]}</button>
  {/each}
</div>

<style>
  .discoveryMode{display:flex;align-items:center;gap:.2rem;padding:.25rem;background:var(--tint);border-radius:2rem;max-width:100%}
  button{padding:.54rem .9rem;border-radius:2rem;color:var(--muted);font-size:.86rem;font-weight:700}
  button:hover{color:var(--text)}button[aria-pressed=true]{background:var(--card);box-shadow:0 1px 4px #0002;color:var(--accent-ink)}
  @media(max-width:850px){button{padding:.5rem .65rem}}
  @media(forced-colors:active){button[aria-pressed=true]{outline:2px solid Highlight}}
</style>
