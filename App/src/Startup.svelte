<script lang="ts">
  import { onDestroy } from 'svelte';
  import { center, createBrand } from './Startup/Brand';
  import { smooth } from './Startup/Variants';
  import { pickSound, pickVariant } from './Startup/Selection';
  import { playStartupSound } from './Startup/Sound';

  let { icon, speed, progress, brand, volume }: {
    icon:string; speed:number; progress:number; brand:HTMLButtonElement | undefined; volume:number;
  } = $props();
  const kind = pickVariant();
  const clip = pickSound(kind);
  let seal:HTMLDivElement, logo:HTMLImageElement, word:HTMLElement;
  let canvas:HTMLCanvasElement, background:HTMLDivElement, bar:HTMLProgressElement;
  let resize:ResizeObserver | undefined;
  onDestroy(() => resize?.disconnect());

  function finish(_node:HTMLElement) {
    const target = brand?.querySelector('img');
    const name = brand?.querySelector('span');
    if (!speed || document.hidden || !brand || !target || !name || !logo.naturalWidth) return { duration:0 };
    const animation = createBrand(seal, word, canvas, logo, true);
    const measure = () => {
      seal.style.transform = word.style.transform = 'none';
      const title = center(name);
      title.y -= parseFloat(getComputedStyle(name).paddingBottom) / 2;
      const label = center(word);
      animation.resize();
      return { start:center(seal), end:center(target), label, title, labelScale:label.width / title.width };
    };
    let layout = measure();
    let changed = false;
    resize = new ResizeObserver(() => { changed = true; });
    resize.observe(canvas);
    resize.observe(brand);
    // The first 800 ms in the preview are replaced by actual startup progress.
    const start = 800, length = 1200, rate = Math.max(.75, speed / 100);
    let first = true;
    return {
      duration: length / rate,
      tick(_:number, elapsed:number) {
        if (changed) { layout = measure(); changed = false; }
        const time = start + elapsed * length;
        if (first) playStartupSound(kind, clip, volume, rate, time);
        first = false;
        bar.style.opacity = String(1 - smooth(1030, 1230, time));
        background.style.opacity = String(1 - smooth(1150, 1710, time));
        animation.render(kind, time, layout);
      }
    };
  }
</script>

<div class="startup" data-transition={kind} out:finish|global>
  <div bind:this={background} class="background"></div>
  <canvas bind:this={canvas} aria-hidden="true"></canvas>
  <div bind:this={seal} class="seal"><img bind:this={logo} src={icon} alt="" /></div>
  <strong bind:this={word}>sealify</strong>
  <progress bind:this={bar} aria-label="Загрузка Sealify" value={progress} max="1"></progress>
</div>

<style>
  .startup{position:fixed;inset:0;z-index:3;display:flex;flex-direction:column;align-items:center;justify-content:center;
    pointer-events:none;padding-bottom:3vh}
  .background,canvas{position:absolute;inset:0;width:100%;height:100%}
  .background{background:rgb(var(--window-rgb))}
  .seal{width:clamp(74px,11vh,102px);aspect-ratio:1;position:relative;isolation:isolate;--disc:0;--roundness:0}
  .seal::before{content:'';position:absolute;inset:0;border-radius:24%;box-shadow:0 6px 18px #2816091c,0 0 0 1px var(--rim);opacity:var(--shadow,1)}
  img{width:100%;height:100%;position:relative;transform:scale(calc(1 - .31 * var(--disc)));clip-path:inset(0 round calc(23% + 27% * max(var(--disc),var(--roundness))))}
  [data-transition=vinyl] .seal::after{content:'';position:absolute;inset:-22%;z-index:-1;border-radius:50%;opacity:var(--disc);
    transform:scale(calc(.67 + var(--disc) * .33));box-shadow:0 2px 7px #0003,inset 0 0 0 .6px #ffffff45;
    background:radial-gradient(circle,#ffb18e 0 38%,transparent 39%),repeating-radial-gradient(circle,#fff2 0 .6px,transparent .8px 3px),
      conic-gradient(#121214,#484649 13%,#151517 25%,#111 50%,#514e54 64%,#151515 75%,#121214)}
  strong{position:relative;margin-top:.5em;font-size:clamp(32px,4.7vh,46px);line-height:1.12;letter-spacing:-.07em;font-weight:800}
  progress{position:absolute;bottom:clamp(32px,8vh,84px);width:clamp(230px,36vw,390px);height:5px;
    appearance:none;border:0;border-radius:5px;overflow:hidden;background:var(--rule);accent-color:var(--accent)}
  progress::-webkit-progress-bar{background:transparent}
  progress::-webkit-progress-value{background:var(--accent);border-radius:5px}
  @media(forced-colors:active){progress{appearance:auto}}
</style>
