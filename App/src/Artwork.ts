type CoverSize = 'thumb' | 'player' | 'card' | 'large';

const sealUrl=(name:string)=>new URL(`./Assets/Seals/${name}.webp`,import.meta.url).href;
const seals=['02','03','07','08','12','17','18','20'].map(id=>({
  small:sealUrl(`Seal${id}-small`), large:sealUrl(`Seal${id}`),
}));

export function sealCover(id:string, size:CoverSize) {
  let hash=2166136261;
  for(let i=0;i<id.length;i++) hash=Math.imul(hash^id.charCodeAt(i),16777619);
  const pair=seals[((hash^(hash>>>16))>>>0)%seals.length];
  return size==='thumb' || size==='player' ? pair.small : pair.large;
}

export function trackImage(id:string, src:string|undefined, size:CoverSize, ...fallbacks:(string|undefined)[]) {
  return coverImage(src?.trim() || '',size,...fallbacks,sealCover(id,size));
}

export function coverSources(src:string, size:CoverSize) {
  if (size==='thumb' || !src.startsWith('https://') || /[?#\s]/.test(src)) return [src];
  const soundcloud=src.match(/^https:\/\/i1\.sndcdn\.com\/[\w-]+-(large|badge|small|t(\d+)x\2)\.(?:jpe?g|png|webp)$/i);
  const apple=src.match(/^https:\/\/is[1-5]-ssl\.mzstatic\.com\/[^?#]+\/(\d+)x\1bb\.(?:jpe?g|png|webp)$/i);
  const yandex=src.match(/^https:\/\/avatars\.yandex\.net\/get-music-content\/[^?#]+\/(\d+)x\1$/);
  const deezer=src.match(/^https:\/\/cdn-images\.dzcdn\.net\/images\/cover\/[\w-]+\/(\d+)x\1-[\w-]+\.jpg$/);
  const square=apple || yandex || deezer;
  if (!soundcloud && !square) return [src];
  const width=Number(soundcloud?.[2] ?? square?.[1] ?? 100);
  const sizes=size==='large' ? [soundcloud ? 1080 : 1000,500] : [size==='player' ? 200 : 500];
  const larger=sizes.filter(px=>px>width).map(px=>soundcloud
    ? src.replace(`-${soundcloud[1]}.`,`-t${px}x${px}.`)
    : src.replace(`/${width}x${width}`,`/${px}x${px}`));
  return [...larger,src];
}

export function coverImage(src:string, size:CoverSize, ...fallbacks:(string|undefined)[]) {
  const sources=[...new Set([...coverSources(src,size),...fallbacks].filter(Boolean))];
  return {
    src:sources[0],
    onerror(event:Event) {
      const image=event.currentTarget as HTMLImageElement;
      const index=sources.indexOf(image.getAttribute('src') ?? '');
      const next=sources[index+1];
      if (index>=0 && next) image.src=next;
      else image.hidden=true;
    },
  };
}
