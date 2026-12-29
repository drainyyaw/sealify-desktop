import clickSrc from './Assets/LogoTap/LogoClick.mp3?no-inline';
import first from './Assets/LogoTap/LogoTap-1.mp3';
import second from './Assets/LogoTap/LogoTap-2.mp3';
import third from './Assets/LogoTap/LogoTap-3.mp3';
import fourth from './Assets/LogoTap/LogoTap-4.mp3';
import { widgetVolume } from './Widget';

const clickGain = .25;
const targetLufs = -16.4;
const clips = [
  {src:first, lufs:-12.99},
  {src:second, lufs:-13.21},
  {src:third, lufs:-12.84},
  {src:fourth, lufs:-11.79},
].map(({src,lufs})=>({src,gain:10 ** ((targetLufs-lufs)/20)}));

export function logoTap(volume:()=>number) {
  return (button:HTMLButtonElement) => {
    const taps:number[] = [];
    const level = $derived(widgetVolume(volume()) / widgetVolume(100));
    let remaining = clips.slice();
    let last:typeof clips[number] | undefined;
    let click:HTMLAudioElement | undefined;
    let sound:HTMLAudioElement | undefined;

    function reset() {
      taps.length=0;
      click?.pause();
      sound?.pause();
      sound=undefined;
    }

    $effect(()=>{
      if (!level) return reset();
      if (click) click.volume=level*clickGain;
      if (sound && last) sound.volume=level*last.gain;
    });

    function tap(event:MouseEvent) {
      if (!level || sound || !event.detail) return;
      const now=event.timeStamp;
      while (taps.length && now-taps[0]>2000) taps.shift();
      taps.push(now);
      if (taps.length<10) {
        click ??= new Audio(clickSrc);
        click.volume=level*clickGain;
        click.currentTime=0;
        void click.play().catch(()=>{});
        return;
      }
      click?.pause();
      taps.length=0;
      if (!remaining.length) remaining=clips.slice();
      const choices=remaining.filter(clip=>clip!==last);
      last=choices[Math.floor(Math.random()*choices.length)];
      remaining.splice(remaining.indexOf(last),1);
      const audio=new Audio(last.src);
      sound=audio;
      audio.volume=level*last.gain;
      const finish=()=>{ if (sound===audio) sound=undefined; };
      audio.onended=finish;
      audio.onerror=finish;
      void audio.play().catch(finish);
    }

    button.addEventListener('click',tap);
    return ()=>{
      button.removeEventListener('click',tap);
      reset();
    };
  };
}
