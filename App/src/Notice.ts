import type { Hit } from './Player';
import type { CoverAccent, MaterialPalette, MaterialSettings } from './Accent';
import { sleevePose, waveHits } from './Sleeve';

export const designs={vinyl:'Винил',poster:'Постер'};
export const noticeSize=[286,58] as const;
export const noticeScales=[100,125,150,175,200] as const;
export const defaultNoticeScale=125;
export const modes={always:'Всегда',desktop:'При смене трека',off:'Выкл.'};
export const positions={
  topLeft:'Сверху слева',top:'Сверху по центру',topRight:'Сверху справа',
  left:'Слева по центру',center:'По центру',right:'Справа по центру',
  bottomLeft:'Снизу слева',bottom:'Снизу по центру',bottomRight:'Снизу справа',
};
export const wavePositions={inline:'В одном ряду',controls:'У кнопок',top:'Вверху',bottom:'Внизу',cover:'На обложке'};
export const buttonPositions={right:'После текста',middle:'Перед текстом',under:'Под текстом'};
export const pieceLabels={art:'Обложка',text:'Текст',keys:'Кнопки',wave:'Волна'};
export type Piece=keyof typeof pieceLabels;
export type NoticeLayout={wave:keyof typeof wavePositions;buttons:keyof typeof buttonPositions;order?:Piece[]};
export const transitions={mist:'Дымка',cascade:'Каскад',sleeve:'Конверт',top:'Сверху',side:'Сбоку',off:'Без эффекта'};
export const waves={bars:'Штрихи',thread:'Нить',dots:'Точки',spectrum:'Спектр',ribbon:'Лента',pulse:'Импульс'};
export const shakes={soft:'Мягкая',jump:'Подскок',swing:'Качание',bass:'Бас',tremor:'Дрожь',off:'Выкл.'};
export type NoticeOptions=Record<keyof typeof designs,NoticeLayout> & {
  mode:keyof typeof modes; position:keyof typeof positions; showWave:boolean; scale:typeof noticeScales[number];
  coverAccent?:CoverAccent; hideArtist?:boolean; hideTime?:boolean; staticTitle?:boolean; largeKeys?:boolean;
  look:keyof typeof designs; enter:keyof typeof transitions; exit:keyof typeof transitions;
  wave:keyof typeof waves; shake:keyof typeof shakes; height:number; strength:number;
};
export const defaultNotice:NoticeOptions={mode:'desktop',position:'topRight',showWave:true,scale:defaultNoticeScale,look:'vinyl',enter:'mist',exit:'mist',wave:'bars',shake:'soft',height:85,strength:75,
  coverAccent:undefined,hideArtist:false,hideTime:false,staticTitle:false,largeKeys:false,
  vinyl:{wave:'controls',buttons:'right'},poster:{wave:'bottom',buttons:'under'}};
export type NoticeAction='prev'|'toggle'|'next'|'closed';
export type NoticeData={
  serial:number; title:string; artist:string; id:string; artwork?:string; duration:number; manual?:string;
  fallbackArtwork?:string; material?:MaterialSettings; palette?:MaterialPalette;
  options:NoticeOptions; speed:number; tone:'dark'|'milk'; preview:boolean; demo:boolean; color:string;
};
export type NoticeClock={position:number; playing:boolean; waveform?:Uint8Array; rhythm?:Hit[]};
export type NoticeMessage={serial:number;clock:NoticeClock;card?:NoticeData} | {hide:true} | {dismiss:number};

export function choreography(face:HTMLElement,effect:NoticeOptions['enter'],speed:number,closing:boolean,swap:boolean) {
  const motions:Animation[]=[];
  if (!speed || effect==='off') return motions;
  const length=(swap ? 240 : {mist:380,cascade:450,sleeve:450,top:330,side:335}[effect])*100/speed*(closing ? .74 : 1);
  const art=face.querySelector<HTMLElement>('.jacket')!;
  const text=face.querySelector<HTMLElement>('.info')!;
  const keys=face.querySelector<HTMLElement>('.keys')!;
  const wave=face.querySelector('canvas');
  function part(el:HTMLElement,frames:PropertyIndexedKeyframes,start=0,end=1) {
    motions.push(el.animate(frames,{duration:length*(end-start),delay:length*(closing ? 1-end : start),
      fill:'both',direction:closing?'reverse':'normal',easing:'cubic-bezier(.22,.74,.31,1)'}));
  }
  const fade={opacity:[0,1]};
  const slide=(from:string)=>({...fade,translate:[from,'0 0']});
  if (swap) {
    part(art,slide('0 -16px'));part(text,slide('0 8px'),.12);
  } else if (effect==='sleeve') {
    const tile=face.offsetWidth-face.offsetHeight;
    const shift=face.offsetWidth-(face.offsetHeight+art.offsetWidth)/2-art.offsetLeft;
    part(face,slide('0 -98px'),0,.48);
    part(face,{clipPath:[`inset(0 0 0 ${tile}px round 14px)`,'inset(0 0 0 0 round 14px)']},.19,.9);
    part(art,{translate:[`${shift}px 0`,'0 0']},.19,.9);
    const disc=face.querySelector<HTMLElement>('.grooves');
    if (disc) part(disc,{translate:['0 0',getComputedStyle(disc).translate]},.44);
    part(text,slide('0 6px'),.59);if (wave) part(wave,fade,.6);part(keys,fade,.65);
  } else if (effect==='cascade') {
    part(face,fade,0,.4);part(art,slide('0 -55px'),0,.62);
    part(text,slide('0 -55px'),.17,.82);if (wave) part(wave,slide('0 -55px'),.26,.9);part(keys,slide('0 -55px'),.36);
  } else if (effect==='mist') {
    part(face,{...fade,filter:['blur(15px)','blur(0px)'],scale:['.95','1']});
  } else part(face,slide(effect==='top' ? '0 -110px' : 'calc(100% + 38px) 0'));
  return motions;
}

function waveDrawing(ctx:CanvasRenderingContext2D,data:NoticeData,clock:NoticeClock,ms:number) {
  const wave=clock.waveform;
  const {width:w,height:h}=ctx.canvas;
  ctx.clearRect(0,0,w,h);
  ctx.fillStyle=ctx.strokeStyle=getComputedStyle(ctx.canvas).color;
  ctx.lineCap=ctx.lineJoin='round';
  const kind=data.options.wave, gain=(h/2-4)*data.options.height/100;
  const samples=wave?.length ?? 0;
  const duration=data.demo?4800:data.duration;
  const cursor=duration ? ms*samples/duration : 0;
  const span=Math.min(samples-1,Math.max(22,1550*samples/(duration || 1)));
  const left=Math.min(samples-span-1,cursor-span*.25);
  function level(x:number) {
    if (!wave || !samples) {
      let peak=0;
      const t=ms-775+1100*x;
      for (const [time,low,high] of clock.rhythm ?? []) {
        const distance=Math.abs(time-t);
        if (distance<110) peak=Math.max(peak,Math.max(low,high)/255*(1-distance/110));
      }
      return peak;
    }
    const at=left+span*x, i=Math.floor(at), a=wave[i] ?? 0;
    return (a+((wave[i+1] ?? a)-a)*(at-i))/255;
  }
  const bars=kind==='bars' || kind==='spectrum';
  const count=kind==='spectrum'?Math.round(w/12):bars?Math.round(w/8):kind==='dots'?Math.round(w/9.6):100;
  ctx.lineWidth=kind==='spectrum'?7:bars?5:4;
  for (const direction of kind==='ribbon' ? [1,-1] : [1]) {
    ctx.beginPath();
    ctx.globalAlpha=direction===1 ? 1 : .55;
    for(let i=0;i<count;i++) {
      const x=i/(count-1), px=4+x*(w-8), value=level(x);
      if (bars) {
        const size=gain*Math.pow(value,.74), center=kind==='bars' ? h/2 : h-4-size;
        ctx.moveTo(px,center-size);ctx.lineTo(px,center+size);
      } else {
        const signal=kind==='pulse' ? 4*(value-level(Math.max(0,x-.04))) :
          2.1*value*Math.sin(x*(kind==='ribbon'?10:16)+ms*.0045)*Math.sin(Math.PI*x);
        const y=h/2+direction*gain*Math.tanh(signal);
        if (kind==='dots') {ctx.moveTo(px+3.4,y);ctx.arc(px,y,3.4,0,Math.PI*2);}
        else ctx.lineTo(px,y);
      }
    }
    if(kind==='dots') ctx.fill();else ctx.stroke();
  }
  ctx.globalAlpha=1;
}

export function visualize(canvas:HTMLCanvasElement|undefined,sleeve:HTMLElement,data:NoticeData,clock:NoticeClock,sample=false) {
  const ctx=canvas?.getContext('2d');
  const {speed,options}=data;
  const moving=!!speed && !sample && clock.playing;
  const hits=moving && options.strength && options.shake!=='off' ? clock.rhythm ?? waveHits(clock.waveform,data.demo?4800:data.duration) : [];
  const start=performance.now();
  let frame=0;
  function draw(now:number) {
    const elapsed=moving ? now-start : 0;
    const ms=data.demo ? (clock.position+elapsed)%4800 : clock.position+Math.min(600,elapsed);
    if(ctx) waveDrawing(ctx,data,clock,ms);
    if (hits.length) {
      const {zoom,lift,lean}=sleevePose(hits,ms,speed);
      const gain=options.strength/100;
      const kick=zoom*gain, tilt=lean*gain;
      switch(options.shake) {
        case 'soft': sleeve.style.transform=`translate(${tilt}px,${-lift*gain}px) rotate(${tilt*3}deg) scale(${1+kick*.07})`;break;
        case 'jump': sleeve.style.transform=`translateY(${-4*lift*gain}px) scaleY(${1+kick*.05})`;break;
        case 'swing': sleeve.style.transform=`rotate(${tilt*11}deg)`;break;
        case 'bass': sleeve.style.transform=`scale(${1+kick*.155})`;break;
        case 'tremor': sleeve.style.transform=`translate(${Math.sin(ms*.15)*3*kick}px,${Math.cos(ms*.1)*1.8*kick}px) rotate(${tilt*4}deg)`;break;
      }
    }
    if(moving && (ctx || hits.length) && (data.demo || elapsed<600)) frame=requestAnimationFrame(draw);
  }
  draw(start);
  return ()=>{cancelAnimationFrame(frame);sleeve.style.transform='';};
}
