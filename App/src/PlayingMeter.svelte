<script lang="ts">
  let {active=true}:{active?:boolean}=$props();
</script>

<span class={['playing',{active}]} aria-hidden="true"><i></i><i></i><i></i><i></i><i></i><i></i></span>

<style>
  .playing{display:flex;align-items:center;justify-content:space-around;width:1.35rem;height:1.35rem;flex:none}
  i{width:9%;height:22%;border-radius:2px;background:currentColor}
  .active i{animation:meter calc(440ms / var(--motion-speed)) ease-in-out infinite alternate}
  i:nth-child(2){height:55%}i:nth-child(3){height:82%}i:nth-child(4){height:38%}i:nth-child(5){height:63%}
  i:nth-child(even){animation-delay:calc(-290ms / var(--motion-speed))}
  i:nth-child(3n){animation-duration:calc(320ms / var(--motion-speed))}
  @keyframes meter{from{transform:scaleY(.42)}to{transform:scaleY(1.05)}}
</style>
