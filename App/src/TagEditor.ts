import type { FileInfo, TagEdits } from './FileMetadata';

function number(value:string|undefined,max:number,min=1){
  const n=Number(value);
  return Number.isInteger(n) && n>=min && n<=max ? n : null;
}

export function tagDraft(file:FileInfo):TagEdits {
  if(file.edits)return {...file.edits};
  const {tags}=file;
  const line=(s?:string|null)=>s?.replace(/[\r\n]+/g,' ').trim() || '';
  return {title:line(file.title),artist:line(file.artist ?? tags.artist),album:line(file.album),
    albumArtist:line(tags.albumArtist),genre:line(tags.genre),composer:line(file.composer),comment:tags.comment || '',
    year:number(tags.date?.match(/^\d{4}/)?.[0],9999,1000),track:number(file.number,65535),
    bpm:number(tags.bpm?.trim(),999),cover:null};
}

export function cleanTags(draft:TagEdits):TagEdits {
  const {title,artist,album,albumArtist,composer,genre,comment,year,track,bpm,cover}=draft;
  if(!title.trim())throw new Error('Укажите название трека.');
  if(year!=null && number(String(year),9999,1000)===null)throw new Error('Укажите год от 1000 до 9999.');
  if(track!=null && number(String(track),65535)===null)throw new Error('Номер трека — целое число от 1 до 65535.');
  if(bpm!=null && number(String(bpm),999)===null)throw new Error('BPM — целое число от 1 до 999.');
  return {title:title.trim(),artist:artist.trim(),album:album.trim(),albumArtist:albumArtist.trim(),
    genre:genre.trim(),composer:composer.trim(),comment:comment.trim(),year:year??null,track:track??null,bpm:bpm??null,cover};
}

export async function tagCover(file:File){
  if(!['image/jpeg','image/png','image/webp'].includes(file.type))throw new Error('Выберите изображение JPG, PNG или WebP.');
  if(file.size>12*1024*1024)throw new Error('Размер изображения не должен превышать 12 МБ.');
  const image=await createImageBitmap(file).catch(()=>{throw new Error('Не удалось открыть изображение.');});
  try{
    const canvas=document.createElement('canvas');
    const ctx=canvas.getContext('2d');
    if(ctx){
      for(const side of [1024,768,512,384]){
        const scale=Math.min(1,side/Math.max(image.width,image.height));
        canvas.width=Math.max(1,Math.round(image.width*scale));
        canvas.height=Math.max(1,Math.round(image.height*scale));
        ctx.fillStyle='#fff';ctx.fillRect(0,0,canvas.width,canvas.height);
        ctx.imageSmoothingQuality='high';ctx.drawImage(image,0,0,canvas.width,canvas.height);
        const url=canvas.toDataURL('image/jpeg',.9);
        if(url.startsWith('data:image/jpeg;base64,') && url.length<=512*1024)return url;
      }
    }
    throw new Error('Не удалось подготовить обложку. Выберите другой файл.');
  }finally{image.close();}
}
