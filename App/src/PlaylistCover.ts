import type { Song } from './Session.svelte';

export async function playlistCover(file:File,budget=256*1024):Promise<string> {
  if(!['image/jpeg','image/png','image/webp'].includes(file.type))throw new Error('Выберите изображение JPG, PNG или WebP.');
  if(file.size>12*1024*1024)throw new Error('Размер файла не должен превышать 12 МБ.');
  const image=await createImageBitmap(file).catch(()=>{throw new Error('Не удалось открыть изображение. Выберите другой файл.');});
  try {
    const side=Math.min(image.width,image.height);
    const canvas=document.createElement('canvas');
    const context=canvas.getContext('2d');
    if(context){
      for(const size of [512,384,256]){
        canvas.width=canvas.height=Math.min(size,side);
        context.imageSmoothingQuality='high';
        context.drawImage(image,(image.width-side)/2,(image.height-side)/2,side,side,0,0,canvas.width,canvas.height);
        const data=canvas.toDataURL('image/webp',.85);
        if(data.startsWith('data:image/webp;base64,')&&data.length<=budget)return data;
      }
    }
    throw new Error('Не удалось подготовить обложку. Попробуйте другой файл.');
  } finally {image.close();}
}

async function localImage(url:string){
  if(!/^data:image\/(png|jpeg|webp|gif);base64,/i.test(url))return;
  const image=new Image();
  image.src=url;
  try{await image.decode();}catch{return;}
  if(image.naturalWidth && image.naturalHeight)return image;
}

function tile(ctx:CanvasRenderingContext2D,image:HTMLImageElement,x:number,y:number,w:number,h:number){
  const iw=image.naturalWidth,ih=image.naturalHeight;
  const scale=Math.max(w/iw,h/ih);
  ctx.drawImage(image,(iw-w/scale)/2,(ih-h/scale)/2,w/scale,h/scale,x,y,w,h);
}

function initials(ctx:CanvasRenderingContext2D,title:string,size:number){
  let hue=0;
  for(const ch of title)hue=(hue*31+ch.charCodeAt(0))%360;
  const color=ctx.createLinearGradient(0,0,size,size);
  color.addColorStop(0,`hsl(${hue} 50% 46%)`);color.addColorStop(1,`hsl(${hue+42} 50% 24%)`);
  ctx.fillStyle=color;ctx.fillRect(0,0,size,size);
  ctx.strokeStyle='#ffffff26';ctx.lineWidth=size/180;
  for(let n=1;n<=12;n++){
    ctx.beginPath();ctx.arc(size*.9,size*.12,size*n/13,0,2*Math.PI);ctx.stroke();
  }
  const words=title.match(/[\p{L}\p{N}]+/gu)??[];
  ctx.fillStyle='#fff';ctx.font=`800 ${size*.39}px Manrope, sans-serif`;ctx.textBaseline='middle';ctx.textAlign='center';
  ctx.fillText(words.slice(0,2).map(w=>Array.from(w)[0]).join('').toUpperCase() || '♫',size/2,size*.54,size*.82);
}

export async function automaticCover(title:string,songs:Song[],folder?:string,budget=96*1024){
  const canvas=document.createElement('canvas');
  const ctx=canvas.getContext('2d');
  if(!ctx)return;
  const images:HTMLImageElement[]=[];
  const front=folder && await localImage(folder);
  if(front)images.push(front);
  else {
    const seen=new Set<string>();
    for(const song of songs){
      const url=song.embeddedArtwork || song.artwork;
      if(!url || seen.has(url))continue;
      seen.add(url);
      const image=await localImage(url);
      if(image)images.push(image);
      if(images.length===4 || seen.size>=12)break;
    }
  }
  for(const size of [512,384,256,160,96]){
    canvas.width=canvas.height=size;
    ctx.imageSmoothingQuality='high';
    const half=size/2;
    if(!images.length)initials(ctx,title,size);
    else if(images.length===1)tile(ctx,images[0],0,0,size,size);
    else if(images.length===2)images.forEach((img,i)=>tile(ctx,img,0,i*half,size,half));
    else if(images.length===3){
      tile(ctx,images[0],0,0,size,half);
      tile(ctx,images[1],0,half,half,half);tile(ctx,images[2],half,half,half,half);
    }else images.forEach((img,i)=>tile(ctx,img,i%2*half,Math.floor(i/2)*half,half,half));
    const data=canvas.toDataURL('image/webp',size>=384?.84:.72);
    if(data.startsWith('data:image/webp;base64,') && data.length<=budget)return data;
  }
}
