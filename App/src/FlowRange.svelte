<script lang="ts">
  let {title,name,display,value,min=0,max,step,disabled=false,adjust,start,mark}:{
    title:string;name:string;display:string;value:number;min?:number;max:number;step:number|'any';disabled?:boolean;
    adjust:(value:number)=>void;start?:()=>void;mark?:string;
  }=$props();
  const fill=$derived(max>min ? Math.min(100,Math.max(0,(value-min)/(max-min)*100)) : 0);
</script>

<label class="parameter" style:--mark={mark}>
  {title}
  <span class="readout" style:--fill="{fill}%">
    <b>{display}</b>
    <input type="range" aria-label={name} aria-valuetext={display} {min} {max} {step} {value} {disabled}
      onpointerdown={start} oninput={e=>adjust(e.currentTarget.valueAsNumber)} />
  </span>
</label>

<style>
  .parameter{cursor:ew-resize}
  .parameter:has(:disabled){cursor:default}
  .parameter .readout:has(:active){transition-duration:min(var(--quick),60ms)}
  .readout::before{content:'';position:absolute;inset:0;z-index:-1;border-radius:inherit;
    background:linear-gradient(90deg,var(--wash) var(--fill),transparent var(--fill)),
      repeating-linear-gradient(90deg,var(--rule) 0 1px,transparent 1px 5%) center bottom 4px / calc(100% - 16px) 4px no-repeat}
  b{font-size:1.2em;font-weight:750;letter-spacing:-.025em;padding-bottom:4px;pointer-events:none}
  input{position:absolute;inset:0;width:100%;height:100%;margin:0;appearance:none;cursor:inherit;touch-action:none}
  input::-webkit-slider-thumb{appearance:none;width:1px;height:100%;opacity:0}
  input::after{content:'';position:absolute;bottom:4px;left:clamp(7px,var(--fill),100% - 7px);translate:-50% 0;width:3px;height:7px;border-radius:2px;background:var(--mark);transition:height var(--quick) var(--ease)}
  input:enabled:hover::after{height:10px}
  @media(forced-colors:active){input::after{background:Highlight}}
</style>
