import { widgetVolume } from './Widget.ts';
import type { ServicePlayer } from './ServicePlayers';

type Command = 'play'|'pause'|'volume'|'seek'|'stop';
type Event = 'play'|'pause'|'position'|'duration'|'finish'|'error'|'preview';
export type ServiceSession={
  player:ServicePlayer; url:string; key:number; duration:number;
  receive:(kind:Event,ms:number)=>void;
  command?:(kind:Command,value?:number)=>void;
};

export function serviceFrame(frame:HTMLIFrameElement,session:ServiceSession,volume:()=>number) {
  const url=new URL(session.player.src);
  const youtube=url.origin==='https://www.youtube.com';
  let ready=false,closed=false,started=false,played=false;
  let handshake:number|undefined;
  let timeout=window.setTimeout(()=>report('error'),15_000);
  function watchClock() {
    clearTimeout(timeout);
    timeout=window.setTimeout(()=>report('error'),20_000);
  }
  function report(kind:Event,ms=0) {
    if (closed || !Number.isFinite(ms) || ms<0 || ms>86_400_000) return;
    if (kind==='play') {
      if (started) return;
      started=played=true;
      watchClock();
    }
    if (kind==='position' && started) watchClock();
    if (kind==='pause') {
      if (!started) return;
      started=false;
      clearTimeout(timeout);
    }
    if (kind==='finish' || kind==='error' || kind==='preview') {
      if (kind==='finish' && !played) return;
      close();
    }
    session.receive(kind,Math.round(ms));
  }
  function send(data:object) {
    frame.contentWindow?.postMessage(youtube ? JSON.stringify(data) : data,url.origin);
  }
  function video(func:string,...args:(number|string)[]) {
    send({event:'command',id:session.key,func,args});
  }
  function command(kind:Command,value=0) {
    if (closed) return;
    if (kind==='play') watchClock();
    const gain=widgetVolume(value)/50;
    if (!youtube) send({channel:'sealify-control',kind,value:kind==='volume' ? gain : value});
    else if (kind==='volume') {
      video('setVolume',value>0 ? Math.max(1,Math.round(gain*100)) : 0);
      video(value>0 ? 'unMute' : 'mute');
    } else if (kind==='seek') video('seekTo',value/1000,1);
    else video(kind==='play' ? 'playVideo' : kind==='pause' ? 'pauseVideo' : 'stopVideo');
  }
  function listen(event:MessageEvent) {
    if (closed || event.source!==frame.contentWindow || event.origin!==url.origin) return;
    if (!youtube) {
      const data=event.data;
      if (data?.channel!=='sealify-media' || !['play','pause','position','duration','finish','error','preview'].includes(data.kind)) return;
      if (data.kind==='duration') {
        if (!Number.isFinite(data.ms) || Math.abs(data.ms-session.duration)>2000) return report('preview');
        ready=true;
      }
      if (ready || data.kind==='error' || data.kind==='preview') report(data.kind,data.ms);
      return;
    }
    if (typeof event.data!=='string' || event.data.length>512_000) return;
    let msg;
    try {msg=JSON.parse(event.data);} catch {return;}
    if (msg?.event==='onReady' && !ready) {
      ready=true;
      clearInterval(handshake);
      for (const name of ['onStateChange','onError','onAutoplayBlocked']) video('addEventListener',name);
      command('volume',volume());
      command('play');
    } else if (msg?.event==='onError' || msg?.event==='onAutoplayBlocked') report('error');
    else if (ready) {
      const info=msg?.event==='infoDelivery' ? msg.info : undefined;
      const state=msg?.event==='onStateChange' ? msg.info : info?.playerState;
      if (info?.videoData?.video_id && info.videoData.video_id!==url.pathname.split('/').at(-1)) return report('error');
      if (info?.duration>0 && Number.isFinite(info.duration)) {
        if (state===1 && Math.abs(info.duration*1000-session.duration)>2000) return report('error');
        report('duration',info.duration*1000);
      }
      if (state===1) report('play');
      if (state===2) report('pause');
      if (state===0) report('finish');
      if (Number.isFinite(info?.currentTime)) report('position',info.currentTime*1000);
    }
  }
  function load() {
    if (closed) return;
    if (youtube) {
      const sayHello=()=>send({event:'listening',id:session.key});
      clearInterval(handshake);
      handshake=window.setInterval(sayHello,300);
      sayHello();
    } else {
      send({channel:'sealify-control',kind:'init',duration:session.duration,id:session.url.split('/audio')[1]});
      command('volume',volume());
    }
  }
  function close() {
    if (closed) return;
    command('stop');
    closed=true;
    clearTimeout(timeout);
    clearInterval(handshake);
    frame.removeEventListener('load',load);
    window.removeEventListener('message',listen);
    session.command=undefined;
  }
  if (youtube) {
    url.searchParams.set('enablejsapi','1');
    url.searchParams.set('origin',location.origin);
    url.searchParams.set('playsinline','1');
  }
  session.command=command;
  window.addEventListener('message',listen);
  frame.addEventListener('load',load);
  frame.src=url.href;
  return close;
}
