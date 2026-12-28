<script lang="ts">
  import { onDestroy } from 'svelte';
  import ExternalLink from '@lucide/svelte/icons/external-link';
  import Globe from '@lucide/svelte/icons/globe';
  import Plus from '@lucide/svelte/icons/list-plus';
  import Loader from '@lucide/svelte/icons/loader-circle';
  import PlatformLogo from './PlatformLogo.svelte';
  import { catalogSeed, searchCatalog, type Suggestion } from './FileCatalog';
  import { sourceName, sourceOf, viewPage } from './Catalog';
  import { recording } from './DiscoveryContext';
  import { allowed } from './Affinity';
  import { trackImage } from './Artwork';
  import type { Song, Session } from './Session.svelte';
  import type { CloudTrack } from './SoundCloud';

  let {player,songs,collection=false}:{player:Session;songs:Song[];collection?:boolean}=$props();
  const options=$derived.by(()=>{
    const result=[];
    const seen=new Set<string>();
    for(const song of songs){
      const seed=catalogSeed(song);
      if(!seed || seen.has(seed.query))continue;
      seen.add(seed.query);result.push({seed,id:song.id});
      if(result.length===100)break;
    }
    return result;
  });
  let selected=$state('');
  const choice=$derived(options.find(v=>v.id===selected)??options[0]);
  let results=$state.raw<Suggestion[]>([]);
  let request:AbortController|undefined;
  let status=$state<'idle'|'busy'|'done'|'error'>('idle');
  const scope=$derived(collection?'system:tracks':`track:${choice?.id}`);
  const profile=$derived(player.discoverySettings.profile(scope));
  const recent=$derived(new Set(player.recent));
  const visible=$derived(results.filter(({track,exact})=>exact || allowed(track,{mode:player.discovery,profile,scope,
    liked:player.liked,saved:player.offline,recent,memory:player.discoverySettings.memory})));
  function reset(){request?.abort();request=undefined;results=[];status='idle';}
  onDestroy(reset);
  const source=$derived(choice && JSON.stringify([choice.id,choice.seed.query,choice.seed.artist,choice.seed.file.title]));
  $effect(()=>{const current=source;return ()=>{if(current)reset();};});
  async function load(){
    reset();
    if(!choice)return;
    const task=request=new AbortController();
    status='busy';
    try{
      const rows=await searchCatalog(choice.seed,task.signal,songs.map(recording));
      if(request===task){results=rows;status='done';}
    }catch{if(!task.signal.aborted)status='error';}
  }
  function listen(track:CloudTrack,exact:boolean){
    player.playFrom(track,{tracks:visible.filter(row=>row.exact===exact).map(row=>row.track),
      source:{kind:'recommendations',key:scope,title:`В каталогах · ${choice.seed.query}`}});
  }
</script>

{#if choice}
  <section class="fileCatalog" aria-label="Похожие треки в каталогах">
    <div class="catalogHead">
      <h3><Globe />В каталогах</h3>
      {#if collection}<select aria-label="По каким тегам искать" value={choice.id} onchange={e=>{reset();selected=e.currentTarget.value;}}>
        {#each options as {seed,id}}<option value={id}>{seed.query}</option>{/each}
      </select>{/if}
      {#if status==='busy'}<button class="minor" onclick={reset}><Loader class="spin" />Отменить</button>
      {:else}<button class="minor findSimilar" onclick={load}>Найти похожие онлайн</button>{/if}
    </div>
    <p>Apple Music и Deezer · {choice.seed.query}{#if choice.seed.artist && choice.seed.query!==choice.seed.artist} · {choice.seed.artist}{/if}</p>
    {#if status==='error'}<p role="status">Каталоги не ответили. Повтори поиск позже.</p>
    {:else if status==='done' && !visible.length}<p role="status">Подходящих записей не найдено.</p>{/if}
    {#each [true,false] as exact}
      {const rows=$derived(visible.filter(row=>row.exact===exact))}
      {#if rows.length}<h4>{exact?'Совпадения в каталогах':'Похожие записи'}</h4>{/if}
      {#each rows as {track,reason} (track.url)}
        <div class={['catalogRow',{exact}]}>
          <button class="listen" title="Слушать: {track.title}" onclick={()=>listen(track,exact)}>
            <img alt="" loading="lazy" referrerpolicy="no-referrer" {...trackImage(track.url,track.artwork,'thumb')} />
            <span class="text"><strong>{track.title}</strong><small>{track.artist} · {reason}</small></span>
          </button>
          <button class="minor" title="Открыть в {sourceName(track)}" onclick={()=>void viewPage(track.url).catch(e=>player.error=String(e))}>
            <PlatformLogo source={sourceOf(track)} />{sourceName(track)}<ExternalLink />
          </button>
          <button class="icon" aria-label="Слушать следующим" title="Слушать следующим" disabled={player.current?.id===track.url} onclick={()=>{player.remember(track);player.next(track.url);}}><Plus /></button>
        </div>
      {/each}
    {/each}
  </section>
{/if}

<style>
  .fileCatalog{margin:1.5rem 0;border-top:1px solid var(--rule);padding-top:1.3rem}
  .catalogHead,.catalogRow,.listen,h3{display:flex;gap:.7rem;align-items:center;min-width:0}.catalogHead{flex-wrap:wrap}
  h3{margin:0 auto 0 0;font-size:1.3rem;letter-spacing:-.035em}h3 :global(svg){color:var(--accent-ink)}
  .findSimilar,select{border-radius:2rem;padding:.68rem 1rem;color:var(--accent-ink);background:var(--accent-soft)}
  select{max-width:min(100%,24rem);background:var(--card);border:1px solid var(--rule);font:inherit;font-size:.9rem}
  p{color:var(--muted);font-size:.9rem;overflow-wrap:anywhere}h4{margin:1.25rem 0 .6rem}
  .catalogRow{border-top:1px solid var(--rule);padding:.65rem .2rem}.listen{flex:1;text-align:left;justify-content:start}
  .listen:hover strong{color:var(--accent-ink)}img{width:var(--thumb-size);aspect-ratio:1;border-radius:10px}.text{min-width:0}
</style>
