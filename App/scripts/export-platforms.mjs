import { writeFile, mkdir } from 'node:fs/promises';
import { fileURLToPath } from 'node:url';
import assert from 'node:assert/strict';

const folder=new URL('../src/Assets/Platforms/',import.meta.url);
const simple='https://cdn.jsdelivr.net/npm/simple-icons@16.41.0/icons/';
const audius='https://raw.githubusercontent.com/AudiusProject/apps/4181c36e6283ef30d05e677f8b8c03650a068850/';
const icons={apple:'applemusic',archive:'internetarchive',audiomack:'audiomack',deezer:'deezer',discord:'discord',
  genius:'genius',hearthis:'hearthisdotat',openverse:'openverse',soundcloud:'soundcloud',spotify:'spotify',vk:'vk',youtube:'youtube',ytmusic:'youtubemusic'};
async function download(url){
  const res=await fetch(url,{signal:AbortSignal.timeout(20000)});
  if(!res.ok)throw Error(`${url}: ${res.status}`);
  return res.text();
}
function paths(svg){
  return Array.from(svg.matchAll(/<path\b[^>]*?\sd="([^"]+)"/g),match=>match[1].replace(/\s+/g,' ').trim());
}
function mark(viewBox,parts){
  assert.ok(parts.length);
  for(const d of parts)assert.match(d,/^[Mm][MmLlHhVvCcSsQqTtAaZz0-9Ee., +\-]+$/);
  return {viewBox,d:parts.join(' ')};
}
const [entries,yandex,glyph,jamendo,license]=await Promise.all([
  Promise.all(Object.entries(icons).map(async([key,slug])=>{
    const svg=await download(simple+slug+'.svg');
    assert.ok(svg.includes('viewBox="0 0 24 24"'));
    const parts=paths(svg);
    assert.equal(parts.length,1);
    return [key,mark(key==='soundcloud'?'0 5 24 14':'0 0 24 24',parts)];
  })),
  download('https://music.yandex.ru/favicon.svg'),
  download(audius+'packages/harmony/src/assets/icons/AudiusLogo.svg'),
  download('https://www.jamendo.com/'),download(audius+'LICENSE'),
]);
const marks=Object.fromEntries(entries);
assert.ok(yandex.includes('viewBox="0 0 144 144"') && paths(yandex).length===1);
marks.yandex=mark('11 11 122 122',paths(yandex));
assert.ok(glyph.includes('viewBox="0 0 48 48"') && paths(glyph).length===1);
marks.audius=mark('0 0 48 48',paths(glyph));
const symbol=paths(jamendo.match(/<symbol id="svg-symbol-logo">[\s\S]*?<\/symbol>/)?.[0]??'');
assert.ok(symbol.length===17 && symbol[4].startsWith('M232.') && symbol.at(-1).startsWith('M171.8,'));
marks.jamendo=mark('-12 0 200 200',[...symbol.slice(0,4),symbol.at(-1)]);
marks.ccmixter=mark('0 0 32 32',['M16 0a16 16 0 1 1 0 32 16 16 0 1 1 0-32ZM16 5a11 11 0 1 0 0 22 11 11 0 1 0 0-22Z',
  'M22.3 9.6a9 9 0 1 0 0 12.8l-2-2a6.2 6.2 0 1 1 0-8.8Z M13.1 18.8a4.1 4.1 0 1 0 0-5.6l1.8 1.8a1.6 1.6 0 1 1 0 2Z']);
assert.match(license,/Apache License/);
await writeFile(new URL('Audius-LICENSE.txt',folder),license);
await writeFile(new URL('marks.json',folder),JSON.stringify(marks,null,2)+'\n');
const preview=new URL('../../target/platforms/',import.meta.url);
await mkdir(preview,{recursive:true});
for(const [id,{viewBox,d}] of Object.entries(marks)){
  await writeFile(new URL(id+'.svg',preview),`<svg xmlns="http://www.w3.org/2000/svg" viewBox="${viewBox}" fill="currentColor"><path d="${d}"/></svg>\n`);
}
console.log(`Exported ${Object.keys(marks).length} vector marks to ${fileURLToPath(folder)} and ${fileURLToPath(preview)}`);
