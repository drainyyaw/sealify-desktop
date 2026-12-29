<script lang="ts">
  import PlayCount from './PlayCount.svelte';
  import { onDestroy, tick } from 'svelte';
  import AudioLines from '@lucide/svelte/icons/audio-lines';
  import Play from '@lucide/svelte/icons/play';
  import Pause from '@lucide/svelte/icons/pause';
  import Heart from '@lucide/svelte/icons/heart';
  import Plus from '@lucide/svelte/icons/plus';
  import ListPlus from '@lucide/svelte/icons/list-plus';
  import LoaderCircle from '@lucide/svelte/icons/loader-circle';
  import { Recommendations } from './Recommendations';
  import { discoveryContext, recording } from './DiscoveryContext';
  import { recommendationSource } from './IntelligentQueue';
  import { trackImage } from './Artwork';
  import { formatTime } from './Player';
  import type { Session, Song } from './Session.svelte';
  import type { CloudTrack } from './SoundCloud';
  import type { Match } from './Affinity';
  import DiscoveryMode from './DiscoveryMode.svelte';
  import MatchReason from './MatchReason.svelte';
  import TrackTitle from './TrackTitle.svelte';
  import { trackInfo } from './TrackInfo';
  import { artistLabel } from './UploadCredit';
  import TrackFilters from './TrackFilters.svelte';
  import { emptyFilters,trackView } from './TrackFilters';

  let {player,listKey,title,songs,tracks,tags=[],single=false}:{player:Session;listKey:string;title:string;single?:boolean;
    songs?:Song[];tracks?:CloudTrack[];tags?:string[]}=$props();
  type Pick={song:Song;match:Match};
  let picks=$state.raw<Pick[]>([]);
  let request:AbortController|undefined;
  let results:HTMLElement;
  let engine:Recommendations|undefined;
  let busy=$state(false), failed=$state(false), done=$state(false), started=$state(false);
  const shown=$derived.by(()=>{
    if(!picks.length)return [];
    const ids=new Set(tracks?.map(track=>track.url)??songs?.map(song=>song.id));
    return picks.filter(({song})=>!ids.has(song.id) && !player.discoverySettings.hidden(listKey,song.id) && (song.cloud?player.canPlay(song.cloud):player.offline.has(song.id)));
  });
  const shelves=$derived(player.playlists.shelves);
  let filters=$state(emptyFilters());
  const view=$derived(trackView(shown,filters,player,row=>row.song));
  const visible=$derived(view.items);
  onDestroy(()=>request?.abort());

  function resolve(track:CloudTrack):Song|undefined {
    if(track.url.startsWith('local:'))return player.songById(track.url);
    if(player.canPlay(track))return trackInfo(track);
  }
  function play(song:Song){
    const rows=filters.order ? visible : shown;
    player.playFrom(song.cloud??song,{songs:rows.map(p=>p.song),source:{...recommendationSource(listKey,title,single),sorted:!!filters.order}});
  }
  function action(song:Song,kind:'like'|'next'){
    if(song.cloud)player.remember(song.cloud);
    player[kind](song.id);
  }
  export function loading(){return busy;}
  export async function prepare(){
    if(!shown.length){
      if(done)reset();
      if(!await load(false))return;
    }
    return shown.map(p=>p.song);
  }
  export function cancel(){
    request?.abort();
    request=undefined;
    busy=failed=false;
    if(!picks.length)started=false;
  }
  function reset(){
    cancel();
    filters=emptyFilters();
    engine=undefined;
    started=busy=failed=done=false;
    picks=[];
  }
  async function load(reveal=true){
    if(busy || done)return;
    const task=request=new AbortController();
    started=busy=true;failed=false;
    try {
      await new Promise(resolve=>setTimeout(resolve,0));
      task.signal.throwIfAborted();
      const seeds=tracks??songs?.map(recording)??[];
      const context=discoveryContext(player,seeds,[title,...tags].join(' '),true,listKey);
      const feed=engine??=new Recommendations(seeds);
      const visible=[...seeds,...picks.map(item=>recording(item.song))];
      const rows=await feed.next(visible,task.signal,context);
      if(task.signal.aborted)return;
      const page=rows.flatMap(track=>{
        const song=resolve(track),match=feed.why(track.url);
        return song&&match?[{song,match}]:[];
      });
      const start=picks.length;
      const atEnd=reveal && results.getBoundingClientRect().bottom<=innerHeight;
      picks=[...picks,...page];
      done=!feed.hasMore([...visible,...rows]);
      await tick();
      if(task.signal.aborted)return;
      if(atEnd && page.length)results.querySelectorAll('.pick')[start]?.scrollIntoView({block:'nearest'});
      return true;
    }catch(error){
      if(task.signal.aborted)return;
      failed=true;
      if(!reveal)throw error;
    }
    finally{if(request===task){busy=false;request=undefined;}}
  }
</script>

<section class="discovery" bind:this={results} aria-label={single?'Рекомендации для трека':'Рекомендации для плейлиста'}>
  <div class="discoveryHead">
    <h3><AudioLines /> Похожие треки</h3>
    <DiscoveryMode {player} change={()=>{const reload=started;reset();if(reload)void load();}} />
  </div>
  <p class="explain">{#if player.discovery==='sound'}Больше веса ритму, динамике и частотному балансу.
    {:else if player.discovery==='explore'}Больше новых артистов, меньше знакомых и недавних треков.
    {:else}Сравним звучание, стили и участников записей.{/if}
    {#if single && songs?.[0]?.local!==undefined}Поиск по скачанным трекам{#if listKey==='system:tracks'} для «{title}»{/if}.
    {:else}Плейлист останется без изменений.{/if}</p>
  {#if shown.length}
    <TrackFilters bind:filters label="Поиск среди похожих треков" total={shown.length} found={visible.length} ready={player.counts.ready} popularity={view.popularity} />
  {/if}
  {#each visible as {song,match} (song.id)}
    {const playing=$derived(song.id===player.current?.id && player.playing)}
    {const liked=$derived(player.liked.has(song.id))}
    <div class="pick" role="group" aria-label="Рекомендация: {song.title}">
      <button class="listen" aria-label="{playing?'Пауза':'Слушать'}: {song.title}" onclick={()=>play(song)}>
        <span class="picture"><img alt="" loading="lazy" referrerpolicy="no-referrer" {...trackImage(song.id,song.artwork,'thumb')} />
          <span>{#if playing}<Pause fill="currentColor" />{:else}<Play fill="currentColor" />{/if}</span>
        </span>
        <span class="text"><TrackTitle item={song} /><small>{artistLabel(song.artist,song.cloud)} · {match.reasons[0]}</small></span>
      </button>
      <PlayCount {player} id={song.id} popularity={view.popularity} />
      {#if song.durationMs}<time>{formatTime(song.durationMs)}</time>{/if}
      <MatchReason {match} title={song.title} reject={player.discoverySettings.learning ? ()=>player.discoverySettings.react(song,listKey,'reject') : undefined}/>
      <button class={['icon',{liked}]} aria-label="Любимые в Sealify" title="Любимые в Sealify" aria-pressed={liked} onclick={()=>action(song,'like')}><Heart /></button>
      <button class="icon" title="Слушать следующим" aria-label="Слушать следующим" disabled={song.id===player.current?.id} onclick={()=>action(song,'next')}><ListPlus /></button>
      <button class="icon" title="Добавить в плейлист" aria-label="Добавить в плейлист: {song.title}" disabled={!shelves.ready||shelves.saving}
        onclick={()=>shelves.editor={title:'',songs:[song],pick:true}}><Plus /></button>
    </div>
  {/each}
  <div class="more" aria-live="polite">
    {#if busy}<LoaderCircle class="spin" /> Подбираем треки… <button class="minor" onclick={cancel}>Отменить</button>
    {:else if failed}Не удалось загрузить рекомендации. <button class="minor" onclick={()=>load()}>Повторить</button>
    {:else if done}{shown.length?'Больше совпадений пока нет.':single?'В медиатеке пока нет похожих записей.':'Пока не нашли совпадений. Попробуй добавить песни или метки.'}
    {:else}{#if started&&!shown.length}В этой группе совпадений нет.{/if}<button class="minor" onclick={()=>load()}>{started?'Искать ещё':'Подобрать треки'}</button>{/if}
  </div>
</section>

<style>
  .discovery{margin:2.2rem 0 1rem;min-width:0}
  .discoveryHead,h3,.pick,.more{display:flex;align-items:center;gap:.65rem}
  h3{font-size:1.36rem;margin:0;letter-spacing:-.035em}
  .discoveryHead{justify-content:space-between;flex-wrap:wrap}h3 :global(svg){color:var(--accent-ink)}
  .explain,.more,time{font-size:.88rem;color:var(--muted)}.explain{margin:.55rem 0 1rem;line-height:1.5}
  .pick,.more{border-top:1px solid var(--rule);padding:.65rem .35rem}.more{min-height:4.2rem;justify-content:center}
  .more button{padding:.65rem 1.1rem;border-radius:2rem;color:var(--accent-ink);background:var(--accent-soft)}
  .listen{flex:1;justify-content:flex-start;text-align:left;gap:1rem}.text{min-width:0}.listen:hover :global(strong){color:var(--accent-ink)}
  .picture{position:relative;flex:none;width:var(--thumb-size);aspect-ratio:1;overflow:hidden;border-radius:10px}
  .picture img,.picture span{width:100%;height:100%}.picture span{position:absolute;inset:0;background:#0005;color:white;display:grid;place-items:center}
  .picture :global(svg){width:1.1rem}.pick button.liked{color:var(--accent-ink)}.liked :global(svg){fill:currentColor}
  @media(max-width:850px){.pick{gap:.25rem}.listen{gap:.6rem}.pick :global(.icon){width:2.25rem;height:2.25rem}}
</style>
