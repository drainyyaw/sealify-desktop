import { invoke } from '@tauri-apps/api/core';
import type { Glass } from './Preferences.svelte';

export function glassSurface() {
  const root=document.documentElement;
  let frameKey='';
  let revision=0;
  return (glass: Glass, reduced: boolean, report:(error:string)=>void) => {
    const enabled=glass.enabled && !reduced;
    const transparency=enabled ? glass.transparency/100 : 0;
    const blur=transparency>0 ? glass.blur : 0;
    const refreshLens=root.dataset.frost!==(blur ? 'on' : 'off') || root.style.getPropertyValue('--glass-radius')!==`${glass.radius}px`;
    root.dataset.tone=glass.tone;
    root.dataset.glass=enabled ? 'on' : 'off';
    root.dataset.frost=blur ? 'on' : 'off';
    root.toggleAttribute('data-heavy-frost',blur>18);
    root.style.setProperty('--glass-radius',`${glass.radius}px`);
    root.style.setProperty('--glass-shine',String(enabled ? glass.shine/100 : 0));
    root.style.setProperty('--glass-blur',`${blur}px`);
    root.style.setProperty('--glass-clear',String(transparency));
    const key=`${blur}:${glass.radius}`;
    if (key===frameKey) return;
    frameKey=key;
    if (refreshLens) root.dispatchEvent(new Event('glassframe'));
    const version=++revision;
    delete root.dataset.outline;
    void invoke('window_glass',{blur,radius:glass.radius}).then(()=>{
      if (version===revision) {
        root.dataset.outline=key;
        report('');
      }
    }).catch(error=>{
      if (version!==revision) return;
      frameKey='';
      report(String(error));
    });
  };
}

function lensMap(width:number,height:number,radius:number) {
  const canvas=document.createElement('canvas');
  const scale=Math.min(1,480/Math.max(width,height));
  const w=canvas.width=Math.max(1,Math.round(width*scale));
  const h=canvas.height=Math.max(1,Math.round(height*scale));
  const ctx=canvas.getContext('2d');
  if (!ctx) return;
  const pixels=ctx.createImageData(w,h);
  const r=Math.min(radius*scale,w/2,h/2);
  const edge=Math.min(12*scale,w/4,h/4);
  const inset=Math.ceil(Math.max(r,edge));
  const neutral=new Uint32Array(pixels.data.buffer);
  neutral.fill(0xff008080);
  for(let y=0;y<h;y++) {
    for(let x=0;x<w;x++) {
      if (x===inset && w>2*inset && y>=inset && y<h-inset) x=w-inset;
      const dx=x+.5-w/2, dy=y+.5-h/2;
      const qx=Math.abs(dx)-w/2+r, qy=Math.abs(dy)-h/2+r;
      const length=Math.hypot(Math.max(qx,0),Math.max(qy,0));
      const depth=r-length-Math.min(Math.max(qx,qy),0);
      if (depth<0 || depth>=edge) continue;
      const strength=119*(1-depth/edge)**2;
      const nx=length ? Math.max(qx,0)/length : Number(qx>=qy);
      const ny=length ? Math.max(qy,0)/length : Number(qx<qy);
      const offset=(y*w+x)*4;
      pixels.data[offset]=128-Math.sign(dx)*nx*strength;
      pixels.data[offset+1]=128-Math.sign(dy)*ny*strength;
    }
  }
  ctx.putImageData(pixels,0,0);
  return canvas.toDataURL();
}

let sequence=0;
export function glassLens(node:HTMLElement) {
  if (!CSS.supports('backdrop-filter','url("#lens")')) return;
  const ns='http://www.w3.org/2000/svg';
  const svg=document.createElementNS(ns,'svg');
  svg.classList.add('glassFilters');
  svg.setAttribute('aria-hidden','true');
  const filter=document.createElementNS(ns,'filter');
  filter.id=`sealify-lens-${++sequence}`;
  filter.setAttribute('color-interpolation-filters','sRGB');
  filter.setAttribute('x','0');
  filter.setAttribute('y','0');
  filter.setAttribute('width','100%');
  filter.setAttribute('height','100%');
  const map=document.createElementNS(ns,'feImage');
  map.setAttribute('preserveAspectRatio','none');
  map.setAttribute('result','rim');
  const bend=document.createElementNS(ns,'feDisplacementMap');
  bend.setAttribute('in','SourceGraphic');
  bend.setAttribute('in2','rim');
  bend.setAttribute('scale','38');
  bend.setAttribute('xChannelSelector','R');
  bend.setAttribute('yChannelSelector','G');
  filter.append(map,bend);
  svg.append(filter);
  document.body.append(svg);
  const root=document.documentElement;
  let last='';
  let settled:number|undefined;
  function update(){
    if (root.dataset.frost!=='on') return;
    if (root.hasAttribute('data-resizing')) {
      clearTimeout(settled);
      settled=window.setTimeout(update,160);
      return;
    }
    const width=node.offsetWidth,height=node.offsetHeight;
    if (!width || !height) return;
    const radius=parseFloat(getComputedStyle(node).borderTopLeftRadius);
    const size=`${width}:${height}:${radius}`;
    if (size===last) return;
    last=size;
    const image=lensMap(width,height,radius);
    if (image) {
      map.setAttribute('href',image);
      node.style.setProperty('--lens',`url("#${filter.id}")`);
    }
  }
  let pending=0;
  function schedule(){
    if (!pending) pending=requestAnimationFrame(()=>{pending=0;update();});
  }
  const observer=new ResizeObserver(update);
  root.addEventListener('glassframe',schedule);
  observer.observe(node,{box:'border-box'});
  return ()=>{
    observer.disconnect();
    clearTimeout(settled);
    cancelAnimationFrame(pending);
    root.removeEventListener('glassframe',schedule);
    svg.remove();
  };
}
