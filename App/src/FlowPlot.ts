import { incomingMs, spanMs, type Analysis, type Plan, type Stem, type Transition } from './Flow.ts';

type Viewport={from:number;span:number};
export function layout(left:Analysis, right:Analysis, plan?:Plan, focus=false, fixed?:Viewport) {
  const aLength=left.levels.length*10, bLength=right.levels.length*10;
  const out=plan?.transition.durationMs ?? 0;
  const intro=plan ? incomingMs(plan.transition) : 0;
  const duration=plan ? spanMs(plan.transition) : 0;
  const start=plan ? plan.start-left.offsetMs : aLength;
  const cue=plan ? plan.cue-right.offsetMs : 0;
  const margin=focus && duration ? Math.max(700,Math.min(4000,duration*.7)) : Infinity;
  const from=fixed?.from ?? Math.max(-margin,Math.min(-start,-cue,0));
  const to=fixed ? from+fixed.span : Math.min(duration+margin,Math.max(aLength-start,bLength-cue,duration));
  const span=Math.max(10,to-from);
  const percent=(t:number)=>(t-from)/span*100;
  const step=[100,200,250,500,1000,2000,3000,5000].find(ms=>span<=ms*14) ?? 5000;
  const ticks=[];
  for(let t=Math.ceil(from/step)*step;t<to;t+=step) ticks.push({position:percent(t),seconds:t/1000});
  return {from,span,start,cue,ticks,duration,out,intro,begin:percent(0),end:percent(duration),outEnd:percent(out),inEnd:percent(intro),
    a:{offset:percent(-start),width:aLength/span*100},b:{offset:percent(-cue),width:bLength/span*100}};
}

function gain(x:number,curve:Transition['curve'],trim:number) {
  const base=curve==='power' ? Math.sin(x*Math.PI/2) : curve==='smooth' ? x*x*(3-2*x) : x;
  return base*(1-Math.max(0,trim)*4*x*(1-x));
}

export function gains(t:number,transition:Transition) {
  const {durationMs,curve,balance}=transition;
  const progress=(length:number)=>Math.max(0,Math.min(1,t/length));
  return {a:gain(1-progress(durationMs),curve,-balance),b:gain(progress(incomingMs(transition)),curve,balance)};
}

function peakBetween(clip:Analysis,from:number,to:number,mode?:Stem) {
  const samples=mode && mode!=='full' && clip.split ? clip.split[mode] : clip.levels;
  const end=Math.min(samples.length,Math.ceil(to/10));
  let peak=0;
  for(let i=Math.max(0,Math.floor(from/10));i<end;i++)peak=Math.max(peak,samples[i]);
  return peak;
}

function stemLevel(dry:number,selected:number,distance:number,duration:number) {
  const t=Math.max(0,Math.min(1,distance/Math.max(1,Math.min(450,duration*.2))));
  return dry+(selected-dry)*t*t*(3-2*t);
}

const round=(x:number)=>Math.round(x*10)/10;
export function plot(left:Analysis,right:Analysis,plan?:Plan,focus=false,fixed?:Viewport) {
  const axis=layout(left,right,plan,focus,fixed);
  const {from,span,start,cue,out}=axis;
  const peak=Math.max(.001,...left.levels,...right.levels,...left.split?.vocals??[],...left.split?.instrumental??[],...right.split?.vocals??[],...right.split?.instrumental??[]);
  const tr=plan?.transition;
  const sourceA=(t:number)=>{
    if(!tr || t<=0)return start+t;
    if(tr.effect==='vinyl')return start+t*(1-tr.intensity/300*Math.min(1,t/out)**2);
    return start+t*tr.rate;
  };
  const bar=(x:number,y:number,h:number)=>h<.25 ? '' : `M${x} ${round(y-h)}v${round(h*2)}`;
  let a='',b='',audibleA='',audibleB='',mix='',curveA='',curveB='';
  for(let x=1;x<1000;x+=3) {
    const t=from+span*x/1000,half=span*.0015;
    const first=peakBetween(left,start+t-half,start+t+half)/peak;
    const second=peakBetween(right,cue+t-half,cue+t+half)/peak;
    const levels=tr ? gains(t,tr) : {a:Number(t<0),b:Number(t>=0)};
    const exiting=t>0 && levels.a ? peakBetween(left,sourceA(t-half),sourceA(t+half))/peak : first;
    const trackA=tr?.stemOut && left.split ? stemLevel(exiting,peakBetween(left,sourceA(t-half),sourceA(t+half),tr.stemOut)/peak,t,out) : exiting;
    const trackB=tr?.stemIn && right.split ? stemLevel(second,peakBetween(right,cue+t-half,cue+t+half,tr.stemIn)/peak,axis.duration-t,axis.duration) : second;
    const volumeA=trackA*levels.a,volumeB=trackB*levels.b;
    a+=bar(x,34,29*Math.sqrt(first));
    b+=bar(x,166,29*Math.sqrt(second));
    audibleA+=bar(x,34,29*Math.sqrt(volumeA));
    audibleB+=bar(x,166,29*Math.sqrt(volumeB));
    mix+=bar(x,100,12*Math.hypot(volumeA,volumeB));
  }
  if(tr){
    const curve=(side:'a'|'b',length:number,end:number)=>{
      let d=`M0 ${side==='a'?77:123}`;
      for(let i=0;i<=80;i++){
        const x=axis.begin+(end-axis.begin)*i/80;
        d+=`L${round(10*x)} ${round(123-46*gains(length*i/80,tr)[side])}`;
      }
      return d+`H1000`;
    };
    curveA=curve('a',out,axis.outEnd);
    curveB=curve('b',axis.intro,axis.inEnd);
  }
  return {axis,a,b,audibleA,audibleB,mix,curveA,curveB};
}
