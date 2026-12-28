(() => {
  if (window === top || parent !== top || !/^sealify-stream-\d+$/.test(window.name)) return;
  const {origin, pathname} = location;
  const vk = origin === 'https://vk.ru' && pathname === '/widget_playlist.php';
  const button = vk ? 'button._audio_row__play_btn' :
    origin === 'https://music.yandex.ru' && /^\/iframe\/(?:album\/\d+\/)?track\/\d+(?:\/\d+)?$/.test(pathname) ? 'button[class*="_iframe-play_"]' :
    origin === 'https://widget.deezer.com' && /^\/widget\/dark\/track\/\d+$/.test(pathname) ? 'button[class*="CentralButton"]' :
    origin === 'https://embed.music.apple.com' && /^\/[a-z]{2}\/(album|song)\//.test(pathname) ? 'button.play-initial' : null;
  if (!button) return;

  let host, expected, row, media, gain=0, approved=false, closed=false, started=false;
  function notify(kind,ms) {
    if (host && !closed) parent.postMessage({channel:'sealify-media',kind,ms},host);
  }
  function close(kind) {
    if (closed) return;
    notify(kind);
    closed=true;
    if (media) media.pause();
  }
  function level() {
    if (media) media.volume=approved ? gain : 0;
  }
  function check() {
    if (closed || !media || !Number.isFinite(media.duration) || media.duration<1) return;
    const ms=Math.round(media.duration*1000);
    if (Math.abs(ms-expected)>2000) {
      close(ms<expected ? 'preview' : 'error');
      return;
    }
    if (vk && !row?.classList.contains('audio_row__current')) {
      if (approved) close('error');
      return;
    }
    if (!approved) {
      approved=true;
      level();
      notify('duration',ms);
    }
    if (!media.paused && media.readyState>=2) {
      if (!started) notify('play');
      started=true;
      notify('position',Math.round(media.currentTime*1000));
    }
  }
  function attach(el) {
    if (closed || media===el || (el.duration>0 && el.duration<1)) return;
    if (approved && media && !media.ended) {el.volume=0;close('error');return;}
    media=el;
    approved=started=false;
    level();
    for (const type of ['loadedmetadata','durationchange','playing','timeupdate','seeked']) {
      el.addEventListener(type,()=>{ if (el===media) check(); });
    }
    el.addEventListener('volumechange',()=>{
      if (el===media && el.volume!==(approved ? gain : 0)) level();
    });
    el.addEventListener('pause',()=>{
      if (el===media && approved && !el.ended) {started=false;notify('pause');}
    });
    el.addEventListener('ended',()=>{if (el===media && approved) close('finish');});
    el.addEventListener('error',()=>{if (el===media && approved) close('error');});
    check();
  }
  const play=HTMLMediaElement.prototype.play;
  HTMLMediaElement.prototype.play=function() {
    if (host && this instanceof HTMLAudioElement) {
      if (closed) this.volume=0;
      else attach(this);
    }
    return play.call(this);
  };
  function start() {
    if (closed) return;
    const target=(row || document).querySelector(button);
    if (target && !target.disabled) target.click();
    else setTimeout(start,150);
  }
  window.addEventListener('message',event=>{
    if (event.source!==parent || !['http://tauri.localhost','https://tauri.localhost'].includes(event.origin) || closed) return;
    const msg=event.data;
    if (!msg || msg.channel!=='sealify-control') return;
    if (msg.kind==='init' && !host) {
      if (!Number.isSafeInteger(msg.duration) || msg.duration<=0 || msg.duration>86400000) return;
      host=event.origin;
      expected=msg.duration;
      if (vk) {
        if (!/^-?\d{1,20}_\d{1,20}$/.test(msg.id)) return close('error');
        row=document.querySelector(`.audio_row[data-full-id="${msg.id}"]`);
        if (!row) return close('error');
      }
      start();
      return;
    }
    if (!host || host!==event.origin) return;
    if (msg.kind==='volume' && Number.isFinite(msg.value)) {
      gain=Math.min(1,Math.max(0,msg.value));
      level();
    }
    if (msg.kind==='stop') close('stop');
    if (!approved || !media) return;
    if (msg.kind==='pause') media.pause();
    if (msg.kind==='play') media.play().catch(()=>close('error'));
    if (msg.kind==='seek' && Number.isFinite(msg.value)) {
      const seconds=msg.value/1000;
      for (let i=0;i<media.seekable.length;i++) {
        if (seconds>=media.seekable.start(i) && seconds<=media.seekable.end(i)) {
          media.currentTime=seconds;
          break;
        }
      }
      notify('position',Math.round(media.currentTime*1000));
    }
  });
})();
