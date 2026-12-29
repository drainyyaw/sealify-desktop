import { argbFromHex, Hct, hexFromArgb, Score, TonalPalette } from '@material/material-color-utilities';
import type { MaterialPalette, Shade } from './Accent';

export function materialTheme(shades:Shade[]){
  const population=new Map(shades.map(({color,count})=>[argbFromHex(color),count]));
  const [seed]=Score.score(population,{desired:1,fallbackColorARGB:0});
  if(!seed)return;
  const source=Hct.fromInt(seed);
  let previous:MaterialPalette|undefined;
  let lastKey='';
  return (dark:boolean,saturation:number,strength:number):MaterialPalette=>{
    const key=`${dark}:${saturation}:${strength}`;
    if(previous && key===lastKey)return previous;
    const chroma=Math.min(64,Math.max(36,source.chroma))*saturation/100;
    const primary=TonalPalette.fromHueAndChroma(source.hue,chroma);
    const secondary=TonalPalette.fromHueAndChroma((source.hue+35)%360,chroma*.68);
    const neutral=TonalPalette.fromHueAndChroma(source.hue,chroma*.22);
    const background=TonalPalette.fromHueAndChroma(source.hue,chroma*.36*strength/100);
    const role=(palette:TonalPalette,light:number,night:number)=>hexFromArgb(palette.tone(dark?night:light));
    previous={
      base:role(primary,37,80),ink:role(primary,25,88),on:role(primary,100,16),
      secondary:role(secondary,34,77),rest:role(secondary,54,55),
      window:role(background,98-strength*.06,6+strength*.06),card:role(neutral,97,17),
      glass:role(primary,89,34),text:role(neutral,12,96),muted:role(neutral,29,81),
      poster:hexFromArgb(neutral.tone(10)),posterInk:hexFromArgb(primary.tone(88)),
    };
    lastKey=key;
    return previous;
  };
}
