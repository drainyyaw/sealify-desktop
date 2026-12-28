import type { Hit } from './Player';
import type { Session } from './Session.svelte';

export function waveHits(wave:Uint8Array|undefined,duration:number):Hit[] {
  if (!wave?.length || !duration) return [];
  const step=duration/wave.length;
  const hits:Hit[]=[];
  let floor=wave[0], direction=1;
  for (let i=1;i<wave.length;i++) {
    const level=wave[i];
    const rise=level-wave[i-1];
    const contrast=level-floor;
    floor+=(level-floor)*Math.min(.6,step/450);
    if (rise<3 || contrast<3 || level<8) continue;
    const attack=rise+.45*contrast;
    const strength=Math.round(255*Math.sqrt(attack/(attack+32+floor*.24)));
    const time=i*step;
    const last=hits.at(-1);
    if (last && time-last[0]<95) {
      last[1]=Math.max(last[1],strength);
    } else {
      direction=-direction;
      hits.push([time,strength,0,direction]);
    }
  }
  return hits;
}

function pulse(age:number,peak:number,end:number) {
  if (age<0 || age>=end) return 0;
  return age<peak ? 1-(1-age/peak)**3 : ((end-age)/(end-peak))**3;
}

function limit(value:number) {
  return Math.abs(value)<.001 ? 0 : Math.max(-1,Math.min(1,value));
}

export function sleevePose(hits:Hit[],time:number,speed:number) {
  let zoom=0,lift=0,lean=0;
  let lo=0,hi=hits.length;
  while (lo<hi) {
    const mid=(lo+hi)>>>1;
    if (hits[mid][0]<time-900) lo=mid+1;
    else hi=mid;
  }
  for (let i=lo;i<hits.length;i++) {
    const [ms,low,high,direction]=hits[i];
    if (ms>time) break;
    const age=time-ms;
    const next=hits[i+1];
    const gap=next ? Math.max(1,next[0]-ms) : Infinity;
    const weight=next ? Math.min(1,(next[1]+.4*next[2])/Math.max(low,high,1)) : 0;
    const rate=Math.max(.5,speed/100,Math.min(3.5,310*weight/gap));
    const t=Math.min(age,24)+Math.max(0,age-24)*rate;
    const kick=low/255*pulse(t,24,350);
    const snap=high/255*pulse(t,15,185);
    const recoil=(low/255+.45*high/255)*pulse(t-70,64,320);
    zoom+=kick+.36*snap-.14*recoil;
    lift+=kick+.24*snap-.39*recoil;
    lean+=direction*(.58*kick+snap-.54*recoil);
  }
  return {zoom:limit(zoom),lift:limit(lift),lean:limit(lean)};
}

type Clock=Pick<Session,'position'|'duration'|'waveform'|'widgetId'|'rhythm'>;

export function sleeveMotion(sleeve:HTMLElement,player:Clock,speed:number,intensity:number) {
  let position=-1,anchor=0,previous=-1;
  let waveform:Uint8Array|undefined, duration=0;
  let fallback:Hit[]=[];
  function draw(now:number) {
    if (position!==player.position) {
      if (player.position<position-100) previous=-1;
      position=player.position;
      anchor=now;
    }
    let hits=player.rhythm;
    if (!hits) {
      if (waveform!==player.waveform || duration!==player.duration) {
        waveform=player.waveform;
        duration=player.duration;
        fallback=waveHits(waveform,duration);
      }
      hits=fallback;
    }
    const elapsed=now-anchor;
    const lead=player.widgetId ? 270 : 75;
    const time=Math.max(previous,position+Math.min(lead,elapsed));
    previous=time;
    const gain=intensity/100*Math.max(0,1-Math.max(0,elapsed-lead)/150);
    const {zoom,lift,lean}=sleevePose(hits,time,speed);
    if (gain && (zoom || lift || lean)) {
      sleeve.style.transform=`translate3d(${lean*gain*2.4}%,${-lift*gain*3.5}%,0) rotate(${lean*gain*3.1}deg) scale(${1+zoom*gain*.092})`;
    } else if (sleeve.style.transform) sleeve.style.removeProperty('transform');
    frame=requestAnimationFrame(draw);
  }
  let frame=requestAnimationFrame(draw);
  return ()=>{
    cancelAnimationFrame(frame);
    sleeve.style.removeProperty('transform');
  };
}
