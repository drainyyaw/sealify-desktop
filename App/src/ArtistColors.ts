export function initialColors(key:string) {
  let hue=0;
  for (const char of key) hue=(31*hue+char.codePointAt(0)!)%360;
  return {hue, saturation:1, dark:false};
}

export function paintPortrait(canvas:HTMLCanvasElement, image:HTMLImageElement) {
  const ctx=canvas.getContext('2d');
  if (!ctx) return;
  const size=canvas.width;
  const side=Math.min(image.naturalWidth,image.naturalHeight);
  ctx.fillStyle='#eeeae4';
  ctx.fillRect(0,0,size,size);
  ctx.drawImage(image,(image.naturalWidth-side)/2,(image.naturalHeight-side)/2,side,side,0,0,size,size);
  if (!image.crossOrigin) return {hue:0,saturation:0,dark:false};
  const pixels=ctx.getImageData(0,0,size,size).data;
  let red=0,green=0,blue=0,weight=0,light=0;
  for (let i=0;i<pixels.length;i+=4) {
    const r=pixels[i],g=pixels[i+1],b=pixels[i+2];
    const w=1+(Math.max(r,g,b)-Math.min(r,g,b))**2;
    red+=r*w;green+=g*w;blue+=b*w;weight+=w;
    light+=.213*r+.715*g+.072*b;
  }
  const hue=Math.atan2(Math.sqrt(3)*(green-blue),2*red-green-blue)*180/Math.PI;
  const saturation=Math.min(1,(Math.max(red,green,blue)-Math.min(red,green,blue))/weight/55);
  return {hue,saturation,dark:light/(size*size)<129};
}
