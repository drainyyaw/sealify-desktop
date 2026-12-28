<script lang="ts">
  import { fade } from 'svelte/transition';
  let { icon, speed, progress }: { icon:string; speed:number; progress:number } = $props();
</script>

<div class="startup" out:fade|global={{duration:speed ? Math.min(230,18000/speed) : 0}}>
  <img src={icon} alt="" />
  <strong>sealify</strong>
  <progress aria-label="Загрузка Sealify" value={progress} max="1"></progress>
</div>

<style>
  .startup{position:fixed;inset:0;z-index:3;display:flex;flex-direction:column;align-items:center;justify-content:center;
    pointer-events:none;padding-bottom:3vh;background:rgb(var(--window-rgb))}
  img{width:clamp(74px,11vh,102px);aspect-ratio:1;border-radius:24%;box-shadow:0 6px 18px #2816091c,0 0 0 1px var(--rim)}
  strong{margin-top:.5em;font-size:clamp(32px,4.7vh,46px);line-height:1.12;letter-spacing:-.07em;font-weight:800}
  progress{position:absolute;bottom:clamp(32px,8vh,84px);width:clamp(230px,36vw,390px);height:5px;
    appearance:none;border:0;border-radius:5px;overflow:hidden;background:var(--rule);accent-color:var(--accent)}
  progress::-webkit-progress-bar{background:transparent}
  progress::-webkit-progress-value{background:var(--accent);border-radius:5px}
  @media(forced-colors:active){progress{appearance:auto}}
</style>
