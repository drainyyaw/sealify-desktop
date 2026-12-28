import { chromium } from 'playwright-core';
import { mkdir, readFile, writeFile } from 'node:fs/promises';
import { fileURLToPath } from 'node:url';
import { logoArt, logoKeys } from '../src/LogoArt.ts';

const windows=new URL('../src-tauri/icons/variants/',import.meta.url);
const discord=new URL('../../target/release/Discord-Icons/',import.meta.url);
const selected=process.argv.slice(2);
if (selected.some(key=>!logoKeys.includes(key))) throw Error('Unknown logo');
await Promise.all([windows,discord].map(dir=>mkdir(dir,{recursive:true})));

function ico(images) {
  const header=Buffer.alloc(6+images.length*16);
  header.writeUInt16LE(1,2);
  header.writeUInt16LE(images.length,4);
  let offset=header.length;
  images.forEach(({size,png},i)=>{
    const at=6+i*16;
    header[at]=header[at+1]=size===256 ? 0 : size;
    header.writeUInt16LE(1,at+4);
    header.writeUInt16LE(32,at+6);
    header.writeUInt32LE(png.length,at+8);
    header.writeUInt32LE(offset,at+12);
    offset+=png.length;
  });
  return Buffer.concat([header,...images.map(image=>image.png)]);
}

const browser=await chromium.launch({channel:'msedge',headless:true});
try {
  const page=await browser.newPage();
  const original=await readFile(new URL('../src/Seal.svg',import.meta.url),'utf8');
  for (const key of logoKeys) {
    const svg=logoArt(original,key);
    const sizes=await page.evaluate(async svg=>{
      const image=new Image();
      image.src='data:image/svg+xml,'+encodeURIComponent(svg);
      await image.decode();
      const source=document.createElement('canvas');
      source.width=source.height=1024;
      source.getContext('2d').drawImage(image,0,0,1024,1024);
      return [16,20,24,32,40,48,64,96,128,256,1024].map(size=>{
        const canvas=document.createElement('canvas');
        canvas.width=canvas.height=size;
        const ctx=canvas.getContext('2d');
        ctx.imageSmoothingQuality='high';
        ctx.drawImage(source,0,0,size,size);
        return {size,data:canvas.toDataURL('image/png').split(',')[1]};
      });
    },svg);
    const images=sizes.map(({size,data})=>({size,png:Buffer.from(data,'base64')}));
    const full=images.pop();
    if (!selected.length || selected.includes(key)) {
      await writeFile(new URL(`${key}.ico`,windows),ico(images));
      await writeFile(new URL(`sealify_${key}.png`,discord),full.png);
    }
    await page.evaluate(({key,images})=>{
      const card=document.createElement('div');
      card.style.cssText='display:flex;align-items:center;gap:12px;justify-content:space-around;padding:10px;background:#282734;border-radius:16px';
      card.title=key;
      for(const {size,data} of images.filter(el=>[128,32,20].includes(el.size)).reverse()){
        const img=document.createElement('img');
        img.src=`data:image/png;base64,${data}`;
        img.width=size;
        card.append(img);
      }
      document.body.append(card);
    },{key,images:sizes});
  }
  await page.addStyleTag({content:'body{margin:12px;background:#15151e;display:grid;grid-auto-flow:column;grid-auto-columns:235px;gap:12px}'});
  await page.setViewportSize({width:12+247*logoKeys.length,height:172});
  await page.evaluate(()=>Promise.all([...document.images].map(i=>i.decode())));
  await page.screenshot({path:fileURLToPath(new URL('../../target/release/Sealify-Icons.png',import.meta.url)),fullPage:true});
} finally {await browser.close();}
