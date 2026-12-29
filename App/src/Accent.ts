export const defaultAccent='#dd603d';
export const accents=[
  ['Апельсин',defaultAccent],['Роза','#e64e82'],['Сирень','#975ef3'],
  ['Небо','#3986ed'],['Мята','#16ac88'],
] as const;
export function validAccent(value:unknown):value is string{
  return typeof value==='string' && /^#[a-f\d]{6}$/i.test(value);
}

function luminance(rgb:number[]){
  const [r,g,b]=rgb.map(n=>n<=10?n/3294.6:((n/255+.055)/1.055)**2.4);
  return .2126*r+.7152*g+.0722*b;
}
function hex(rgb:number[]){
  return '#'+rgb.map(n=>n.toString(16).padStart(2,'0')).join('');
}
const channels=(color:string)=>[1,3,5].map(i=>parseInt(color.slice(i,i+2),16));
export const rgbParts=(color:string)=>channels(color).join(' ');

export function accentHSV(color:string,previousHue=0){
  const [r,g,b]=channels(color);
  const high=Math.max(r,g,b),delta=high-Math.min(r,g,b);
  const sector=high===r?g-b:high===g?b-r:r-g;
  const offset=high===r?0:high===g?2:4;
  const hue=delta?((sector/delta+offset+6)%6)*60:previousHue;
  return {hue,saturation:high?delta/high:0,brightness:high/255};
}

export function accentHex(hue:number,saturation:number,brightness:number){
  return hex([5,3,1].map(n=>{
    const k=(n+hue/60)%6;
    return Math.round(255*brightness*(1-saturation*Math.max(0,Math.min(k,4-k,1))));
  }));
}

export function interpolateAccent(from:string,to:string){
  const a=channels(from),b=channels(to);
  return (t:number)=>hex(a.map((v,i)=>Math.round(v+(b[i]-v)*t)));
}

export type CoverAccent='palette'|'artwork';
export type ThemeMode=CoverAccent|'material';
export const coverAccentModes:[ThemeMode|undefined,string][]=[
  [undefined,'Выкл.'],['palette','Из палитры'],['artwork','С обложки'],
  // ['material','Material'], // мб чот потому сделаю
];
export type MaterialSettings={
  saturation:number; backgroundStrength:number; transitionMs:number;
  tintGlass:boolean; tintNotifications:boolean; tintWaveform:boolean;
};
export const defaultMaterial:MaterialSettings={
  saturation:100,backgroundStrength:60,transitionMs:600,
  tintGlass:true,tintNotifications:true,tintWaveform:true,
};
export type MaterialPalette={
  base:string; ink:string; on:string; secondary:string; rest:string;
  window:string; card:string; glass:string; text:string; muted:string; poster:string; posterInk:string;
};

export function interpolatePalette(from:MaterialPalette,to:MaterialPalette){
  const keys=Object.keys(to) as (keyof MaterialPalette)[];
  const steps=keys.map(key=>interpolateAccent(from[key],to[key]));
  return (t:number)=>{
    const colors={} as MaterialPalette;
    keys.forEach((key,i)=>colors[key]=steps[i](t));
    return colors;
  };
}

export function themeDuration(settings:MaterialSettings,speed:number){
  return speed>0 ? settings.transitionMs*100/speed : 0;
}

export function plainPalette(manual:string,dark:boolean):MaterialPalette{
  const accent=accentPalette(manual,dark);
  return {
    ...accent,secondary:accent.base,rest:dark?'#686868':'#bfb3aa',
    window:dark?'#121212':'#fff6eb',card:dark?'#202020':'#fffbf6',glass:dark?'#59575e':'#fffcf8',
    text:dark?'#f4f3f1':'#302923',muted:dark?'#b6b5b3':'#645a53',poster:'#100f17',posterInk:'#ffffff',
  };
}

export type Shade={color:string;angle:number;light:number;weight:number;count:number};

function measure(r:number,g:number,b:number) {
  const angle=Math.atan2(Math.sqrt(3)*(g-b),2*r-g-b);
  const light=(.213*r+.715*g+.072*b)/255;
  const chroma=(Math.max(r,g,b)-Math.min(r,g,b))/255;
  return {angle,light,weight:chroma*(1-Math.abs(light-.5))};
}
function fromHex(color:string){
  const [r,g,b]=channels(color);
  return {color,...measure(r,g,b),count:1};
}
const swatches=accents.map(([,color])=>fromHex(color));
function nearest(target:Shade,choices:Shade[]){
  const distance=(s:Shade)=>1-Math.cos(target.angle-s.angle)+.4*(target.light-s.light)**2;
  return choices.reduce((best,s)=>distance(s)<distance(best)?s:best);
}

export function coverShades(pixels:Uint8ClampedArray):Shade[]{
  const bins=new Map<number,{r:number;g:number;b:number;count:number;weight:number}>();
  for(let i=0;i+3<pixels.length;i+=4){
    const r=pixels[i],g=pixels[i+1],b=pixels[i+2];
    if(pixels[i+3]<160 || Math.max(r,g,b)-Math.min(r,g,b)<25)continue;
    const {angle,weight}=measure(r,g,b);
    const index=(Math.round(angle*12/Math.PI)+24)%24;
    const bin=bins.get(index)??{r:0,g:0,b:0,count:0,weight:0};
    bin.r+=r*weight;bin.g+=g*weight;bin.b+=b*weight;bin.weight+=weight;bin.count++;
    bins.set(index,bin);
  }
  const shades:Shade[]=[];
  for(const {r,g,b,count,weight} of bins.values()){
    if(count<pixels.length/4*.01)continue;
    const color=hex([r,g,b].map(v=>Math.round(v/weight)));
    shades.push({...fromHex(color),weight,count});
  }
  shades.sort((a,b)=>b.weight-a.weight);
  return shades.filter(s=>s.weight>=shades[0].weight*.08);
}

export function coverAccent(shades:Shade[],mode:CoverAccent,manual:string){
  if(!shades.length)return;
  const primary=shades[0];
  if(mode==='palette')return nearest(primary,swatches).color;
  const target=fromHex(manual);
  return target.weight<.05 ? primary.color : nearest(target,shades).color;
}

export function accentPalette(input:string,dark:boolean){
  const color=validAccent(input)?input.toLowerCase():defaultAccent;
  if(color===defaultAccent)return {base:color,ink:dark?'#f58c6c':'#a44327',on:'#ffffff'};
  const rgb=channels(color);
  function shade(min:number,max:number){
    const light=luminance(rgb);
    if(light>=min && light<=max)return rgb;
    const end=light<min?255:0;
    for(let i=1;i<=100;i++){
      const mixed=rgb.map(c=>Math.round(c+(end-c)*i/100));
      const l=luminance(mixed);
      if(l>=min && l<=max)return mixed;
    }
    return rgb;
  }
  const base=dark?shade(.17,1):shade(0,.34);
  return {base:hex(base),ink:hex(dark?shade(.43,1):shade(0,.115)),on:luminance(base)>.18?'#101010':'#ffffff'};
}
