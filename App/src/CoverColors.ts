import { invoke } from '@tauri-apps/api/core';
import { coverShades, type Shade } from './Accent';
import { MemoryCache } from './MemoryCache';
import { materialTheme } from './MaterialTheme';

const cache=new MemoryCache<Shade[]>(64,30*60_000);
const themes=new WeakMap<Shade[],ReturnType<typeof materialTheme>>();
export type CoverColors={id:string;shades:Shade[]};

export function coverTheme(shades:Shade[]){
  if(!shades.length)return;
  if(!themes.has(shades))themes.set(shades,materialTheme(shades));
  return themes.get(shades);
}

function sample(image:CanvasImageSource){
  const canvas=document.createElement('canvas');
  canvas.width=canvas.height=32;
  const ctx=canvas.getContext('2d',{willReadFrequently:true});
  if(!ctx)return [];
  ctx.imageSmoothingQuality='high';
  ctx.drawImage(image,0,0,32,32);
  return coverShades(ctx.getImageData(0,0,32,32).data);
}

async function remote(src:string,signal:AbortSignal){
  const copy=new Image();
  copy.crossOrigin='anonymous';
  copy.referrerPolicy='no-referrer';
  const cancel=()=>copy.removeAttribute('src');
  signal.addEventListener('abort',cancel,{once:true});
  try {
    copy.src=src;
    await copy.decode();
    signal.throwIfAborted();
    return sample(copy);
  } catch {
    signal.throwIfAborted();
    const bytes=await invoke<ArrayBuffer>('cover_thumbnail',{url:src});
    signal.throwIfAborted();
    if(!(bytes instanceof ArrayBuffer) || !bytes.byteLength)return [];
    const bitmap=await createImageBitmap(new Blob([bytes]),{resizeWidth:32,resizeHeight:32,resizeQuality:'high'});
    try {return sample(bitmap);} finally {bitmap.close();}
  } finally {signal.removeEventListener('abort',cancel);}
}

export async function sampleCover(image:HTMLImageElement,src:string,signal:AbortSignal):Promise<Shade[]>{
  try {
    signal.throwIfAborted();
    if(!src.startsWith('https://') || new URL(src).origin===location.origin)return sample(image);
    const saved=cache.get(src);
    if(saved)return saved;
    const shades=await remote(src,signal);
    if(!signal.aborted)cache.set(src,shades);
    return shades;
  } catch {return [];}
}
