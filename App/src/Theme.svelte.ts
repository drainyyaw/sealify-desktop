import { untrack } from 'svelte';
import { quadOut } from 'svelte/easing';
import { Tween } from 'svelte/motion';
import { interpolatePalette, plainPalette, rgbParts, type MaterialPalette, type MaterialSettings } from './Accent';

export function themeTween(target:()=>MaterialPalette|undefined,manual:()=>string,dark:()=>boolean,duration:()=>number){
  const palette=$derived(target() ?? plainPalette(manual(),dark()));
  const tween=new Tween(untrack(()=>palette),{easing:quadOut,interpolate:interpolatePalette});
  let previousTone=untrack(dark);
  $effect(()=>{
    const night=dark();
    const ms=duration();
    if(!ms || palette!==untrack(()=>tween.target))void tween.set(palette,{duration:night===previousTone ? ms : 0});
    previousTone=night;
  });
  return tween;
}

export function materialSurface(root:HTMLElement,colors:MaterialPalette,settings:MaterialSettings,manual:string,duration:number){
  root.toggleAttribute('data-material',true);
  root.toggleAttribute('data-material-glass',settings.tintGlass);
  root.toggleAttribute('data-material-wave',settings.tintWaveform);
  const values={
    window:rgbParts(colors.window),card:rgbParts(colors.card),glass:rgbParts(colors.glass),
    text:colors.text,muted:colors.muted,rest:colors.rest,wave:settings.tintWaveform?colors.secondary:manual,
    strength:String(settings.backgroundStrength/100*Math.min(1,settings.saturation/100)),duration:`${duration}ms`,
  };
  for(const [key,value] of Object.entries(values))root.style.setProperty(`--material-${key}`,value);
}

export function clearMaterial(root:HTMLElement){
  if(!root.hasAttribute('data-material'))return;
  for(const name of ['data-material','data-material-glass','data-material-wave'])root.removeAttribute(name);
  for(const name of Array.from(root.style))if(name.startsWith('--material-'))root.style.removeProperty(name);
}
