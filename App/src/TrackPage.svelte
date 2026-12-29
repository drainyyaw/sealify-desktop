<script module lang="ts">
  import { soundCloudRequest, soundCloudDetails, type TrackInfo, type SoundCloudDetails } from './TrackInfo';

  export class TrackView {
    readonly kind='track';
    readonly item:TrackInfo;
    readonly play?:()=>void;
    readonly request:ReturnType<typeof soundCloudRequest>;
    scroll=0;
    data=$state.raw<SoundCloudDetails|null>();
    failed=$state(false);
    expanded=$state(false);

    constructor(item:TrackInfo,play?:()=>void) {
      this.item=item;
      this.play=play;
      this.request=soundCloudRequest(item);
      void this.load();
    }

    async load() {
      if (!this.request) return;
      this.failed=false;
      try {this.data=await soundCloudDetails(this.request);}
      catch {this.failed=true;}
    }
  }
</script>

<script lang="ts">
  import ArrowLeft from '@lucide/svelte/icons/arrow-left';
  import Play from '@lucide/svelte/icons/play';
  import Pause from '@lucide/svelte/icons/pause';
  import ListPlus from '@lucide/svelte/icons/list-plus';
  import Waves from '@lucide/svelte/icons/waves';
  import { trackImage } from './Artwork';
  import YandexSave from './YandexSave.svelte';
  import FileDetails from './FileDetails.svelte';
  import DiscoveryPanel from './DiscoveryPanel.svelte';
  import FileCatalog from './FileCatalog.svelte';
  import Check from '@lucide/svelte/icons/check';
  import Disc from '@lucide/svelte/icons/disc-3';
  import AudioLines from '@lucide/svelte/icons/audio-lines';
  import ExternalLink from '@lucide/svelte/icons/external-link';
  import Headphones from '@lucide/svelte/icons/headphones';
  import { rotationWeight } from './Rotation';
  import Radio from '@lucide/svelte/icons/radio';
  import Heart from '@lucide/svelte/icons/heart';
  import Messages from '@lucide/svelte/icons/message-circle';
  import Loader from '@lucide/svelte/icons/loader-circle';
  import { formatTime } from './Player';
  import { modification } from './SearchText';
  import { artistLabel, lookupArtist, uploadCredit } from './UploadCredit';
  import { extractDescription } from './DescriptionLyrics';
  import { credit, sourceName, viewPage } from './Catalog';
  import { plural, releaseName } from './Artists';
  import type { Session } from './Session.svelte';
  import type { CloudTrack } from './SoundCloud';

  let {player,view,back,from,showArtist,showLyrics}:{player:Session;view:TrackView;showLyrics:()=>void;
    back:()=>void;from:string;showArtist:(track:CloudTrack)=>void}=$props();
  const {item,play,request,data,failed,expanded}=$derived(view);
  let linkError=$state(false);
  const cloud=$derived(item.cloud);
  const parsed=$derived(cloud && uploadCredit(cloud));
  const effect=$derived(modification(item,cloud));
  const local=$derived(item.local!==undefined);
  const saved=$derived(player.offline.has(item.id) && player.songById(item.id));
  const file=$derived(saved ? saved.fileInfo : undefined);
  const linked=$derived(item.fileMatch?.tracks[0]);
  const current=$derived(player.current?.id===item.id);
  const playing=$derived(current && player.playing);
  const liked=$derived(player.liked.has(item.id));
  const queued=$derived(!player.repeat && player.upcoming[0]?.id===item.id);
  const selected=$derived(cloud && !cloud.fromLikes ? player.audioOverride(item.id) : undefined);
  const duration=$derived((selected && item.durationMs) || (current && player.duration) || item.durationMs || data?.durationMs);
  const source=$derived(local ? 'На компьютере' : item.source || (cloud ? sourceName(cloud) : 'Каталог'));
  const copy=$derived(selected ?? player.copySources.get(item.id) ?? (current ? player.playingSource : undefined) ?? cloud?.editionFile);
  const cover=$derived(request?.kind==='track' && data?.artwork || item.artwork || data?.artwork || (saved && saved.artwork) || undefined);
  const page=$derived(cloud?.url || item.credit?.page);
  const providerPage=$derived(item.credit?.page || page);
  const scPage=$derived(data?.url || (request?.kind==='track' ? request.url : undefined));
  const album=$derived(item.release ? releaseName(item.release) : cloud?.albumTitle || item.album || file?.album);
  const comments=$derived(data?.comments ?? []);
  const hasLyrics=$derived(current && !cloud?.fromLikes && request?.kind==='track' && data?.url===item.id &&
    !!extractDescription(data.description,data.descriptionPreview,data.durationMs));
  const number=new Intl.NumberFormat('ru-RU');
  const dates=new Intl.DateTimeFormat('ru-RU',{day:'numeric',month:'short',year:'numeric'});
  function date(value?:string|number) {
    if (!value) return '';
    const parsed=new Date(value);
    return Number.isFinite(parsed.getTime()) ? dates.format(parsed) : '';
  }

  const facts=$derived.by(()=>{
    const rows:[string,string][]=[];
    function add(key:string,value?:string) { if (value) rows.push([key,value]); }
    const credits=cloud?.credits || item.credit?.artist;
    add('Источник',source);
    const plays=player.counts.get(item.id);
    add('Ваши прослушивания',player.counts.ready?number.format(plays?.count??0):'—');
    if(plays)add('Последнее прослушивание',date(plays.last??plays.recent.at(-1)));
    if(plays&&rotationWeight(plays,player.rotation,player.counts.now)<1)add('Умная ротация','Реже в перемешивании');
    if (duration) add('Длительность',formatTime(duration));
    add('Релиз',album);
    const released=item.release?.date || file?.released;
    add('Дата релиза',released?.length===4?released:date(released));
    if(file){
      if(file.soundtrack!==album)add('Саундтрек',file.soundtrack);
      if(!item.credit?.number && file.number)add('На релизе',`Трек ${file.number}`);
      if(!local && file.title!==item.title)add('В файле',file.title);
      if(!local && file.artist!==item.artist)add('Исполнитель в файле',file.artist);
      add('Музыка',file.composer);add('Слова',file.lyricist);add('Версия',file.version);
      add('Издатель / права',file.label);
      if(file.tags.date!==released)add('Дата в тегах',file.tags.date || undefined);
      if(file.tags.bpm)add('Темп в тегах',`${file.tags.bpm} BPM`);
    }
    if (item.release && item.credit?.number) add('На релизе',`${item.credit.disc>1 ? `Диск ${item.credit.disc} · ` : ''}Трек ${item.credit.number}`);
    if (credits!==item.artist && !(parsed && credits===cloud?.artist)) add('Участники',credits);
    add('Формат',item.format ?? player.songById(item.id)?.format);
    if (local) {
      add('Добавлен',date(item.addedMs));
      if (!file && item.bytes) add('Размер файла',`${number.format(item.bytes)} байт`);
    }
    if (copy && copy.url!==item.id) add('Источник звука',sourceName(copy));
    if (cloud?.access==='rss') add('Публикация','RSS · MP3');
    if (cloud?.officialDownload || (cloud?.widgetId && player.online.downloads.has(cloud.widgetId))) add('Скачивание','Разрешено на SoundCloud');
    if (cloud?.catalog?.license) add('Лицензия',credit(cloud));
    if (copy?.catalog?.license) add('Лицензия копии',credit(copy));
    add('ISRC',cloud?.isrc || item.credit?.isrc || file?.tags.isrc || linked?.isrc);
    add('UPC',cloud?.upc || item.credit?.upc);
    const original=data?.title || (parsed && cloud?.title);
    const publisher=data?.artist || (parsed?.reupload ? cloud?.artist : undefined);
    if (original && original!==item.title) add('На SoundCloud',original);
    if (publisher && publisher!==item.artist) add('Опубликовал',publisher);
    add('Жанр',data?.genre || file?.genre);
    add('Дата публикации',date(data?.published));
    add('Права на SoundCloud',data?.license==='all-rights-reserved' ? 'Все права защищены' : data?.license);
    if (data?.downloads) add('Скачиваний',number.format(data.downloads));
    return rows;
  });

  async function visit(url:string) {
    linkError=false;
    try {await viewPage(url);} catch {linkError=true;}
  }
  function change(action:'like'|'next') {
    if (cloud) player.remember(cloud);
    player[action](item.id);
  }
</script>

{#snippet sleeve()}
  <Disc />
  {#key cover}<img alt="" referrerpolicy="no-referrer" {...trackImage(item.id,cover,'large',item.embeddedArtwork,item.artwork,data?.artwork)} />{/key}
{/snippet}

<section class="trackPage" aria-label="Страница трека">
  <button class="minor goBack" onclick={back} aria-label="Назад" title="Назад · Esc"><ArrowLeft /><span>{from}</span></button>
  <div class={['recording',{video:local && !item.fileMatch?.cover && !file?.edits?.cover && (file?.origin?.provider==='youtube' || file?.origin?.provider==='ytmusic') && file.hasCover}]}>
      {#if current}
        <button class="cover" title="Показать текст песни · Ctrl+L" aria-label="Показать текст песни" onclick={showLyrics}>{@render sleeve()}</button>
      {:else}
        <div class="cover">{@render sleeve()}</div>
      {/if}
      <div class="intro">
        <div class="eyebrow"><AudioLines />{effect ? `Изменённая версия · ${effect}` : 'Трек'} · {source}{#if duration} · {formatTime(duration)}{/if}{#if player.offline.has(item.id)} · Офлайн{/if}</div>
        <h1 dir="auto" class={{long:item.title.length>27}}>{item.title}</h1>
        {#if local}
          {#if item.fileMatch?.profile}
            <button class="artistName" dir="auto" title="Профиль: {item.artist}" onclick={()=>item.fileMatch?.profile && showArtist(item.fileMatch.profile)}>{artistLabel(item.artist)}</button>
          {:else}<span class="artistName" dir="auto">{item.artist===item.format?'Локальный файл':artistLabel(item.artist)}</span>{/if}
          {#if album}<div class="albumName" dir="auto">{album}{#if file?.number} · № {file.number}{/if}</div>{/if}
        {:else if cloud?.artist}
          <button class="artistName" title={parsed?.reupload?'Исполнитель из названия трека':'Профиль исполнителя'} onclick={()=>cloud && showArtist(cloud)}>{artistLabel(item.artist,cloud)}</button>
        {:else}<span class="artistName">{artistLabel(item.artist)}</span>{/if}
        <div class="heroButtons">
          {#if play || selected}
            <button class="solid listen" onclick={play ?? (()=>cloud && player.playFrom(cloud))}>
              {#if current && player.busy}<Loader class="spin" />Отменить
              {:else if playing}<Pause />Пауза
              {:else}<Play />{current && player.paused ? 'Продолжить' : 'Слушать'}{/if}
            </button>
            <button class={['icon',{liked}]} title={liked ? 'Убрать из любимых' : 'В любимые'} aria-label="Любимые в Sealify" aria-pressed={liked} onclick={()=>change('like')}><Heart /></button>
            {#if cloud && player.canUseYandex(cloud)}<YandexSave {player} track={cloud} compact />{/if}
            <button class="icon" title="Создать переход" aria-label="Создать переход" onclick={()=>player.flow.open(player,item)}><Waves /></button>
            {#if !current && (!cloud || player.canPlay(cloud))}
              <button class="icon" aria-label="Слушать следующим" title={queued ? 'Следующий в очереди' : 'Слушать следующим'} onclick={()=>change('next')}>
                {#if queued}<Check />{:else}<ListPlus />{/if}
              </button>
            {/if}
          {:else}<span>Полная запись пока недоступна</span>{/if}
        </div>
      </div>
    </div>
  <div class={['columns',{single:!saved && (!request || data===null),withFile:!!saved}]}>
    <div class="information">
      <h2>О треке</h2>
      {#if cloud && !cloud.fromLikes}
        <button class="minor link audioSourceLink" onclick={()=>player.audioDialog=item}><AudioLines />Источник звука</button>
      {/if}
      {#if !local && !cloud?.fromLikes && duration}
        <button class="minor link" onclick={()=>player.showPlayers(providerPage,{artist:lookupArtist(item),
          title:item.title,durationMs:duration,albumTitle:album,isrc:cloud?.isrc || item.credit?.isrc,upc:cloud?.upc || item.credit?.upc})}>
          <Radio />Другие площадки
        </button>
      {/if}
      <dl>{#each facts as [key,value]}<div><dt>{key}</dt><dd dir="auto">{value}</dd></div>{/each}</dl>
      {#if page && page!==scPage}
        <button class="minor link" onclick={()=>page && visit(page)}>Открыть в {source}<ExternalLink /></button>
      {/if}
    {#if data?.description}
      <div class="description">
        <div class="sectionTitle">
          <h3>Описание</h3>
          {#if hasLyrics}<button class="minor link" onclick={showLyrics}>К тексту песни</button>{/if}
        </div>
        <p dir="auto">{!expanded && data.description.length>280 ? data.description.slice(0,280)+'…' : data.description}</p>
        {#if data.description.length>280}
          <button class="minor link" aria-expanded={expanded} onclick={()=>view.expanded=!expanded}>{expanded ? 'Свернуть' : 'Читать полностью'}</button>
        {/if}
      </div>
    {/if}
    </div>
    {#if saved}
      {#key item.id}<FileDetails {player} {file} song={saved} {visit} />{/key}
    {/if}
    {#if request && data!==null}
      <section aria-label="Комментарии SoundCloud">
        <div class="sectionTitle">
          <h2><Messages />Комментарии{#if data}<span class="count">{number.format(data.commentCount ?? comments.length)}</span>{/if}</h2>
          {#if scPage}<button class="minor link" onclick={()=>scPage && visit(scPage)}>Открыть в SoundCloud <ExternalLink /></button>{/if}
        </div>
        {#if failed}
          <div class="notice" role="status">Не удалось загрузить данные SoundCloud. <button class="minor link" onclick={()=>view.load()}>Повторить</button></div>
        {:else if !data}
          <div class="notice" role="status"><Loader class="spin" />{request.kind==='search' ? 'Ищем эту запись на SoundCloud…' : 'Загружаем комментарии…'}</div>
        {:else}
          <div class="stats">
            {#if data.plays!=null}<span><Headphones />{plural(data.plays,'прослушивание','прослушивания','прослушиваний').replace(/^\d+/,number.format(data.plays))}</span>{/if}
            {#if data.likes!=null}<span><Heart />{plural(data.likes,'лайк','лайка','лайков').replace(/^\d+/,number.format(data.likes))}</span>{/if}
            {#if comments.length && data.commentCount && data.commentCount>comments.length}
              <span>Показано {comments.length} из {number.format(data.commentCount)}</span>
            {/if}
          </div>
          {#each comments as comment}
            <article>
              <div class="initial" aria-hidden="true">{Array.from(comment.author)[0]?.toUpperCase()}</div>
              <div><div class="author"><bdi>{comment.author}</bdi><time>{date(comment.date)}</time></div>
                <p dir="auto">{comment.body}</p></div>
            </article>
          {:else}
            <div class="notice">{data.commentCount===0 ? 'Комментариев пока нет.' : 'SoundCloud не показал тексты комментариев.'}</div>
          {/each}
        {/if}
      </section>
    {/if}
  </div>
  {#if linkError}<p role="status">Не удалось открыть страницу в браузере.</p>{/if}
  {#if saved && player.discoverySettings.enabled}
    {#key item.id}
      <DiscoveryPanel {player} listKey={`track:${item.id}`} title={item.title} songs={[saved]} single />
      <FileCatalog {player} songs={[saved]} />
    {/key}
  {/if}
</section>

<style>
  .trackPage{overflow-wrap:anywhere}
  .goBack{max-width:95%;height:2.65rem;padding-bottom:.6rem;gap:.65rem}
  .goBack span{overflow:hidden;text-overflow:ellipsis}
  .goBack:hover :global(svg){transform:translateX(-3px)}
  .recording,.sectionTitle,h2,.stats,.stats span,.notice,.author{display:flex;align-items:center;gap:.62rem}
  .sectionTitle,.author{justify-content:space-between}
  h2 :global(svg),.link{color:var(--accent-ink)}
  .recording{isolation:isolate;position:relative;overflow:hidden;gap:clamp(24px,3vw,52px);padding:clamp(22px,3.8vh,46px);border-radius:calc(var(--round) + 6px);color:#30241f;
    background:linear-gradient(112deg,#f6e5d6,#ffe3cc 57%,#f9ae86);box-shadow:inset 0 1px #fffa,0 1px #38221417}
  .recording::before{content:'';position:absolute;inset:0;z-index:-1;background:repeating-radial-gradient(circle at 96% 45%,#fff7 0 1px,transparent 1.5px 14px);mask-image:linear-gradient(90deg,transparent 52%,black)}
  .cover{position:relative;flex:none;width:clamp(156px,min(20vw,25vh),290px);aspect-ratio:1;display:grid;place-items:center;border-radius:var(--round);background:var(--accent-soft);color:var(--accent-ink);box-shadow:0 9px 21px #58322136,0 1px 2px #47312926}
  .cover :global(svg){width:40%;height:40%;stroke-width:1.2}
  button.cover:hover{transform:translateY(-3px)}
  .cover img{position:absolute;inset:0;width:100%;height:100%;border-radius:inherit}
  .video .cover{width:min(36%,360px);aspect-ratio:16/9;background:#211c1a;overflow:hidden}
  .video .cover img{object-fit:contain}.albumName{font-weight:570;font-size:.95rem;margin-top:.3rem;opacity:.86}
  .cover :global(img[hidden]),.stats:empty{display:none}
  .intro,article>div{min-width:0}
  .stats,.notice,.sectionTitle{flex-wrap:wrap}
  .eyebrow{color:#794327;line-height:1.55}
  h1{margin:.45rem 0;font-size:clamp(2.3rem,min(4.5vw,6.8vh),5rem);letter-spacing:-.06em;line-height:1.1;font-weight:800;user-select:text}
  h1.long{font-size:clamp(1.65rem,min(3.15vw,4.9vh),3.4rem);letter-spacing:-.04em}
  .artistName{color:#634334;font-size:1.12rem;font-weight:670;white-space:normal;text-align:left;max-width:100%;display:block}
  button.artistName:hover,.link:hover{color:var(--accent-ink);text-decoration:underline}
  .heroButtons{margin-top:1.3rem}
  .listen :global(svg:not(.spin)){fill:currentColor;stroke-width:1}
  .columns{display:grid;grid-template-columns:minmax(0,1fr) minmax(0,1.55fr);gap:clamp(28px,5vw,100px);margin-top:clamp(22px,3.8vh,44px);user-select:text}
  .columns.single{grid-template-columns:1fr}
  .columns.withFile{grid-template-columns:minmax(0,1.25fr) minmax(0,1fr);gap:1.65rem}
  .withFile section[aria-label="Комментарии SoundCloud"]{grid-column:1/-1}
  .columns>*{min-width:0}
  dl{display:grid;grid-template-columns:repeat(2,minmax(0,1fr));gap:1.15rem;margin:1.15rem 0 0;padding:1.28rem;border-radius:var(--round);background:var(--tint)}
  .single dl{grid-template-columns:repeat(auto-fit,minmax(130px,1fr))}
  dt,time,.stats{color:var(--muted);font-size:.85rem}
  dd{margin:.2rem 0 0;font-weight:660;line-height:1.4}
  .description,.information>.link{margin-top:1.3rem}
  .information>.audioSourceLink{margin-right:1.1rem}
  h3{font-size:1.15rem;letter-spacing:-.026em;margin:0}
  h2 :global(svg){width:1.4rem}
  .description p{margin:.4rem 0}
  p{font-size:.96rem;line-height:1.55;white-space:pre-wrap}
  .stats{margin:.76rem 0;gap:.55rem 1.1rem}
  .stats span{gap:.4rem}
  .stats :global(svg),.notice :global(svg){width:1.1em;height:1.1em}
  .notice{font-size:.93rem;color:var(--muted);margin-top:.9rem}
  article{display:grid;grid-template-columns:2.45rem minmax(0,1fr);gap:.85rem;padding:.9rem 0}
  article+article{border-top:1px solid var(--rule)}
  article:last-child{padding-bottom:0}
  .initial{display:grid;place-items:center;border-radius:50%;height:2.45rem;background:#f9ddcc;color:#843a21;font-weight:780;overflow:hidden}
  article:nth-of-type(3n+2) .initial{background:#dfece5;color:#286053}
  article:nth-of-type(3n+3) .initial{background:#e9e3f3;color:#644588}
  .author{font-size:.95rem;margin:.1rem 0 .28rem;font-weight:740;align-items:baseline}
  time{font-weight:540;flex:none}
  @media(max-width:900px){.columns{gap:1.6rem;grid-template-columns:minmax(0,1fr) minmax(0,1.4fr)}.sectionTitle{gap:.4rem}.link{font-size:.86rem}dl{padding:1rem;grid-template-columns:1fr}.count{margin-left:0}}
  @media(max-height:650px){.goBack{height:2.1rem}.cover{width:132px}.recording{padding:1.25rem;gap:1.5rem}.heroButtons{margin-top:.9rem}}
  @media(max-width:780px){.columns.withFile{grid-template-columns:1fr}.video .cover{width:30%}.heroButtons{flex-wrap:wrap}}
</style>
