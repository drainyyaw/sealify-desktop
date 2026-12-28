import { invoke } from '@tauri-apps/api/core';

export function wallpaper(node:HTMLElement){
  const width=512,height=288;
  const canvases=[...node.querySelectorAll('canvas')];
  const contexts=canvases.map(canvas=>{
    canvas.width=width;canvas.height=height;
    return canvas.getContext('2d',{alpha:false});
  });
  let visible=false,disposed=false,pending=false;
  let timer:number|undefined;
  const active=()=>!disposed && visible && !document.hidden && !document.querySelector('#glass-preview:popover-open');
  async function draw(){
    if(pending||!active())return;
    pending=true;
    let live=false;
    try{
      const bytes=await invoke<ArrayBuffer>('wallpaper_preview');
      if(!active()||!(bytes instanceof ArrayBuffer)||bytes.byteLength!==1+width*height*4)return;
      live=new Uint8Array(bytes)[0]===1;
      const frame=new ImageData(new Uint8ClampedArray(bytes,1),width,height);
      for(const context of contexts)context?.putImageData(frame,0,0);
      node.dataset.wallpaper=live?'engine':'windows';
    }catch{}
    finally{
      pending=false;
      if(active())timer=window.setTimeout(draw,live?1500:15000);
    }
  }
  function refresh(){
    clearTimeout(timer);
    if(active())void draw();
  }
  const observer=new IntersectionObserver(([entry])=>{visible=entry.isIntersecting;refresh();});
  observer.observe(node);
  document.addEventListener('visibilitychange',refresh);
  const preview=document.getElementById('glass-preview');
  preview?.addEventListener('toggle',refresh);
  return ()=>{
    disposed=true;
    clearTimeout(timer);
    observer.disconnect();
    document.removeEventListener('visibilitychange',refresh);
    preview?.removeEventListener('toggle',refresh);
  };
}
