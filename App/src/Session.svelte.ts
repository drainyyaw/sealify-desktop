import { cancelImport, control, downloadsTitle, importCover, importFavorite, importedTracks, loadAudio, pickTracks, prepareLocal, removeImport, startAudio, warmAudio,
  type Action, type ArchiveCopy, type ImportProgress, type ImportReport, type ImportSource, type LocalTrack, type Playback } from './Player';
import { archiveDownloads, attachTrack, cancelDownload, downloadTrack, profileTracks, removeDownload, resolveTrack, savedTracks, setFavorite, trackUrl, type CloudTrack } from './SoundCloud';
import { DownloadQueue, type SaveJob, type SavePriority } from './DownloadQueue';
import { SvelteMap, SvelteSet } from 'svelte/reactivity';
import { OnlineCache } from './Online.svelte';
import { YandexAccount } from './YandexAccount.svelte';
import { PlaylistStore } from './PlaylistStore.svelte';
import { albumKey, type AlbumRef } from './AlbumRef';
import { albumTracks, type AlbumSelection } from './AlbumPlaylist';
import { playlistName } from './AutoPlaylist';
import { PlaylistTransfer } from './PlaylistTransfer.svelte';
import type { Preferences } from './Preferences.svelte';
import { RecommendationStore } from './RecommendationStore.svelte';
import { uploadCredit } from './UploadCredit';
import { ListeningProgress } from './RecommendationOptions';
import { PlayCounts } from './PlayCounts.svelte';
import { PlayMeter, weightedIndex, type Rotation } from './Rotation';
import { entryId, type AddedPlaylist, type Personal } from './Shelves.svelte';
import { mainArtist, matchRecording, native, normalize, reference, sourceName, sourceOf, yandexTrack, type DefaultSource, type MusicPage } from './Catalog';
import { savedFormat, searchTracks } from './SoundCloud';
import { artistFeed, type Feed } from './Artists';
import { findCopy, findSongUpload, resolveReferences } from './ReleaseSources';
import { PlaybackSources } from './PlaybackSources';
import { loadSources, saveSource, sourceReference } from './AudioSources';
import { soundCloudDetails } from './TrackInfo';
import { queuePlayer, servicePlayer, type ServicePlayer, type SongCredit } from './ServicePlayers';
import type { ServiceSession } from './ServiceTransport';
import { albumCopies, archiveItem, knownCopies, marked } from './Editions';
import { MemoryCache } from './MemoryCache';
import { afterPlay, defaultRecentLimit, listeningState, rememberPlay, updateListening, validRecentLimit } from './Listening';
import { cachedWaveform, forgetWaveform, loadWaveform, streamEnvelope, type WaveSource } from './Waveform';
import { adjacentId, appendFiles, appendRecommendations, createQueue, filterQueue, planAhead, playNext, recommendationOrigin, sameSource,
  flowQueue, playlistSource, searchQueue, selectTrack, setShuffle, spaceArtists, updateFavorite, type Queue, type QueueSource, type Selection } from './IntelligentQueue';
import { linkedOrder } from './FlowOrder';
import { FlowStore } from './FlowStore.svelte';
import { incomingMs, recipeFor, spanMs, type Plan, type Transition } from './Flow';
import type { TrackInfo } from './TrackInfo';
import { FileIndex } from './FileIndex.svelte';
import type { FileInfo } from './FileMetadata';
import type { FileMatch } from './FileMatching';

export type Song = {
  id: string;
  title: string;
  artist: string;
  artwork?: string;
  durationMs?: number;
  album?: string;
  format?: string;
  fileTitle?:string;
  fileInfo?:FileInfo;
  fileMatch?:FileMatch;
  embeddedArtwork?:string;
  originalArtwork?:string;
  cloud?: CloudTrack;
  local?: number;
  addedMs?: number;
  bytes?: number;
};

export type PlaybackList = {source:QueueSource} & ({songs:Song[]} | {tracks:CloudTrack[]});
type QueueStart = {source:QueueSource; ids:string[]; collection?:CloudTrack[]};
type SavePlan={tracks:CloudTrack[];id:string;title:string;item?:string;publication?:MusicPage};
type SaveMode='direct'|'attach'|'copy'|'archive'|'precache';
export type Prediction={track:CloudTrack;copy?:CloudTrack};

function archiveRequest(track:CloudTrack,copy?:CloudTrack):ArchiveCopy|undefined {
  if (copy && marked(copy) && track.durationMs) return {page:copy.url,durationMs:track.durationMs};
}

const images = import.meta.glob('./Assets/*.webp', { eager: true, import: 'default' }) as Record<string, string>;
export const art = (name: string) => images[`./Assets/${name}.webp`];
const formatNames=new Map<string,string>();

class LocalSong implements Song {
  readonly id:string;
  readonly local:number;
  private readonly initialTitle:string;
  private readonly initialArtist?:string;
  private readonly initialAlbum?:string;
  private readonly files:FileIndex;
  readonly fileTitle?:string;
  readonly format:string;
  readonly addedMs:number;
  readonly bytes?:number;
  private cover = $state<string|undefined>();
  private readonly initialDuration?:number;
  private readonly corrections:SvelteMap<number,number|undefined>;

  constructor(id:string,file:LocalTrack,corrections:SvelteMap<number,number|undefined>,files:FileIndex) {
    this.id=id;
    this.local=file.index;
    this.files=files;
    this.fileTitle=file.fileTitle || file.title;
    this.initialTitle=file.title;
    let format=formatNames.get(file.format);
    if (!format) {
      format=file.format.toUpperCase();
      formatNames.set(file.format,format);
    }
    this.format=format;
    this.initialArtist=file.artist?.trim();
    this.initialAlbum=file.album;
    this.initialDuration=file.durationMs;
    this.corrections=corrections;
    this.addedMs=file.added/1000;
    this.bytes=file.bytes;
    if (file.coverExt) void importCover(file.id).then(url=>{ if (url) this.cover=url; }).catch(()=>{});
  }
  get fileInfo(){return this.files.get(this.id);}
  get fileMatch(){return this.files.links.get(this.id);}
  get title(){return this.fileInfo?.title || this.initialTitle;}
  get artist(){
    if(this.fileInfo?.edits)return this.fileInfo.artist || this.format;
    return this.fileMatch?.tracks[0]?.artist || (this.fileInfo?.channelOnly ? `Канал: ${this.fileInfo.channel}` : this.fileInfo?.artist || this.initialArtist || this.format);
  }
  get album(){return this.fileInfo?.edits ? this.fileInfo.album : this.fileMatch?.tracks[0]?.albumTitle || this.fileInfo?.album || this.initialAlbum;}
  get originalArtwork(){return this.files.artwork(this.id) ?? this.cover;}
  get embeddedArtwork(){return (this.fileInfo?.edits?.cover ?? this.originalArtwork) || undefined;}
  get artwork(){return this.fileMatch?.cover || this.embeddedArtwork;}
  get durationMs() {
    return this.corrections.has(this.local) ? this.corrections.get(this.local) : this.initialDuration;
  }
  set durationMs(value:number|undefined) {
    if (value===this.initialDuration) this.corrections.delete(this.local);
    else this.corrections.set(this.local,value);
  }
}

export class Session {
  private readonly preferences:Preferences;
  constructor(preferences:Preferences){this.preferences=preferences;}
  get discovery(){return this.preferences.value.discovery ?? 'balanced';}
  readonly discoverySettings=new RecommendationStore();
  readonly counts=new PlayCounts();
  private meter?:PlayMeter;
  private appliedRotation?:Rotation;
  get rotation(){return this.preferences.shuffle.rotation;}
  private weight(){return this.counts.weight(this.rotation);}
  private listening?:{song:Song;epoch:number;progress:ListeningProgress};
  private lastPlayedSelection=-1;
  set discovery(mode:import('./Affinity').Discovery){this.preferences.setDiscovery(mode);}
  readonly flow=new FlowStore();
  overlap=$state.raw<{previous:Song;cue:number;plan:Transition}>();
  nextFlow=$derived.by(()=>{
    const a=this.current,b=this.upcoming[0];
    if (!this.flow.options.enabled || !a || !b || this.repeat || this.widgetId || this.busy || this.preferOther(b) || !this.flowSource(b)) return;
    return this.flow.plan(a,b);
  });
  readonly yandex = new YandexAccount();
  readonly playlists = new PlaylistStore();
  readonly playlistTransfer = new PlaylistTransfer(this);
  savingAlbum=$state('');
  albumSaved=$state.raw<{key:string;title:string;count:number;total:number}>();
  async saveAlbum(item:AlbumRef,selection:AlbumSelection){
    const shelves=this.playlists.shelves,id=albumKey(item.page);
    if(this.savingAlbum||!shelves.ready||shelves.saving||shelves.albums.has(id))return;
    this.savingAlbum=id;this.albumSaved=undefined;
    try{
      const {title:base,tracks,cover,total}=await albumTracks(item,selection);
      if(shelves.saving)throw new Error('Идёт сохранение другого плейлиста. Попробуйте ещё раз.');
      const {title}=playlistName(base,tracks.map(t=>t.url),shelves.data.personal);
      const songs=tracks.map(track=>this.cloudSong(track));
      const list=await shelves.save(title,songs,undefined,[],undefined,{albumPage:item.page,albumCover:cover});
      if(!list)throw new Error(shelves.error||'Не удалось создать плейлист.');
      for(const entry of list.tracks)if('track' in entry)this.restoreStream(entry.track,entry.rss,this.library);
      shelves.scroll=0;
      this.albumSaved={key:list.key,title:list.title,count:list.tracks.length,total};
    }catch(error){this.error=error instanceof Error?error.message:String(error);}
    finally{this.savingAlbum='';}
  }
  personalSongs(list:Personal) {
    return list.tracks.flatMap(entry=>this.songById(entryId(entry))??[]);
  }
  readonly personalTracks=$derived(this.playlists.personal?this.personalSongs(this.playlists.personal):[]);
  private readonly beforeLikes = new Map<string,Song>();
  private readonly library = new SvelteMap<string,Song>();
  readonly files=new FileIndex(id=>this.offline.has(id) ? this.library.get(id) : undefined);
  private readonly localDurations = new SvelteMap<number,number|undefined>();
  private readonly suggestions = new SvelteMap<string,Song>();
  readonly songs = $derived(Array.from(this.library.values()));
  private order = $state.raw(createQueue());
  private collection?: CloudTrack[];
  private changeOrder<T>(edit:(order:Queue)=>T) {
    const order={...this.order};
    const result=edit(order);
    this.order=order;
    return result;
  }
  private spaceShuffle(q:Queue,id?:string) {
    if (!id || !this.preferences.shuffle.separateArtists) return;
    spaceArtists(q,id,key=>{
      const song=this.songById(key);
      if (!song || (song.local!==undefined && /^(wav|mp3|ogg|flac)$/i.test(song.artist))) return;
      return normalize(song.cloud ? uploadCredit(song.cloud)?.lead ?? mainArtist(song.cloud) : song.artist);
    });
  }
  readonly queueSource = $derived(this.order.source);
  readonly searchQueue = $derived(searchQueue(this.queueSource));
  readonly manual = $derived(this.order.manual);
  get shuffle() { return this.order.shuffle; }
  set shuffle(enabled: boolean) {
    this.preferences.setShuffle({enabled});
    this.applyShuffle();
  }
  applyShuffle(force=false) {
    const enabled=this.preferences.shuffle.enabled&&!this.searchQueue;
    const changed=this.appliedRotation!==this.rotation;
    this.appliedRotation=this.rotation;
    if(enabled===this.order.shuffle&&(!enabled||(!changed&&!force)))return;
    this.changeOrder(q=>{
      setShuffle(q,this.current?.id,enabled,Math.random,this.weight());
      this.spaceShuffle(q,this.current?.id);
    });
  }
  recent = $state.raw<string[]>([]);
  readonly recentSongs = $derived(this.recent.flatMap(id=>this.songById(id) ?? []));
  recentLimit = $state(defaultRecentLimit);
  recentReady = $state(false);
  savingRecentLimit = $state(false);
  recentError = $state('');
  private readonly recentStreams = new Map<string,Song>();
  readonly liked = new SvelteSet<string>();
  readonly offline = new SvelteSet<string>();
  readonly favorites = $derived(this.subset(this.liked));
  readonly downloads = $derived(this.subset(this.offline));
  private readonly likedAt = new Map<string,number>();
  private readonly offlineAt = new Map<string,number>();
  addedAt(id:string){
    const saved=this.offline.has(id) && this.offlineAt.get(id);
    const liked=this.liked.has(id) && this.likedAt.get(id);
    const first=Math.min(saved||Infinity,liked||Infinity);
    return Number.isFinite(first) ? first/1000 : undefined;
  }
  readonly favoriteCovers = $derived(this.latestCovers(this.favorites,this.likedAt));
  readonly offlineCovers = $derived(this.latestCovers(this.downloads,this.offlineAt));
  private latestCovers(songs:Song[],dates:Map<string,number>){
    const recent=[...songs].reverse().sort((a,b)=>(dates.get(b.id)??0)-(dates.get(a.id)??0));
    const seen=new Set<string>(),covers:Song[]=[];
    for(const song of recent){
      if(!song.artwork||seen.has(song.artwork))continue;
      seen.add(song.artwork);covers.push(song);
      if(covers.length===3)break;
    }
    return covers.length?covers:recent.slice(0,3);
  }
  readonly lastImport = $derived.by(()=>{
    const ids=new Set(this.importReport?.tracks.map(file=>`local:${file.id}`));
    return ids.size ? this.songs.filter(song=>ids.has(song.id)) : [];
  });
  private subset(ids:SvelteSet<string>) {
    if (!ids.size) return [];
    const selected=new Set(ids);
    return this.songs.filter(song=>selected.has(song.id));
  }
  readonly saving = new SvelteSet<string>();
  private readonly transfers = new DownloadQueue();
  readonly queuedSaves = new SvelteSet<string>();
  readonly autoSaves = new SvelteSet<string>();
  readonly cancellableSaves = new SvelteSet<string>();
  private skipAutoSave?: string;
  readonly progress = new SvelteMap<string, number>();
  readonly copySources = new SvelteMap<string,CloudTrack>();
  readonly preparedCopies = new SvelteMap<string,CloudTrack>();
  confirmation=$state.raw<SavePlan>();
  autoArchive = $state(false);
  updatingArchive = $state(false);
  batch=$state<{id:string;done:number;total:number;cancelled:boolean}>();
  downloadPage=$state.raw<MusicPage>();
  private readonly copyMisses = new MemoryCache<boolean>(100,150_000);
  playingSource = $state.raw<CloudTrack>();
  audioDialog=$state.raw<TrackInfo>();
  private readonly overrides=new SvelteMap<string,CloudTrack>();
  private overrideDuration=$state<number>();
  private deferredSource=false;
  private restoreChoices?:Promise<void>;
  audioOverride(id:string) {return this.overrides.get(id);}
  private pinned(track?:CloudTrack) {return track && !track.fromLikes ? this.audioOverride(track.url) : undefined;}
  get audioId() {
    const current=this.current;
    if(!current) return;
    const pinned=this.pinned(current.cloud);
    if(pinned) return pinned.url;
    return this.playingSource && !marked(this.playingSource) && !this.offline.has(current.id) ? this.playingSource.url : current.id;
  }
  private sources = new PlaybackSources();
  recovering = $state(false);
  autoSwitch = $state(true);
  searchSource:DefaultSource='all';
  playbackSource=$state<DefaultSource>('all');
  service=$state.raw<ServiceSession>();
  private original?:CloudTrack;
  serviceDialog=$state.raw<{initial?:ServicePlayer;track?:SongCredit}>();
  readonly online = new OnlineCache();
  get widgetId() { return this.online.active?.id ?? this.service?.url; }
  private get widget() { return this.online.active?.widget; }
  private widgetTimer?: number;
  private widgetIntro=0;
  private widgetGain=1;
  private widgetPaused = false;
  private resuming = false;
  private favoriteWrites = Promise.resolve();
  private readonly changed = new Set<string>();
  private restoring = true;
  current = $state<Song>();
  private playback = $state<'idle' | 'playing' | 'paused'>('idle');
  get playing() { return this.playback === 'playing'; }
  get paused() { return this.playback === 'paused'; }
  busy = $state(false);
  resolving = $state(false);
  missingLink = $state<CloudTrack>();
  error = $state('');
  failedPage = $state('');
  position = $state(0);
  flowProgress=$derived(this.overlap ? Math.min(1,Math.max(0,(this.position-this.overlap.cue)/spanMs(this.overlap.plan))) : 0);
  outgoingProgress=$derived(this.overlap ? Math.min(1,Math.max(0,(this.position-this.overlap.cue)/this.overlap.plan.durationMs)) : 0);
  private fullWave = $state.raw<Uint8Array>();
  get completeWaveform() { return this.fullWave; }
  private bufferedWave = $state.raw<Uint8Array>();
  waveform = $derived(this.fullWave ?? this.bufferedWave);
  rhythm: Playback['rhythm'];
  volume = $state(10);
  repeat = $state(false);
  frameKey = $state(0);
  selection = $state(0);
  songById(id:string) { return this.library.get(id) ?? this.suggestions.get(id) ?? this.recentStreams.get(id); }
  private playbackOrder=$derived(flowQueue(this.order,this.current?.id,this.flow.pairs));
  readonly queue = $derived(this.playbackOrder.ids);
  ordered = $derived(this.queue.map(id => this.songById(id)!));
  readonly currentIndex = $derived(this.current ? this.queue.indexOf(this.current.id) : -1);
  readonly recommendationKey = $derived(recommendationOrigin(this.order,this.current?.id));
  private plannedIds = $derived(planAhead(this.playbackOrder, this.current?.id, this.currentIndex));
  upcoming = $derived(this.plannedIds.map(id => this.songById(id)!));
  readonly queueCovers=$derived.by(()=>{
    const covers:Song[]=[];
    const seen=new Set<string>();
    function add(song?:Song){
      if(!song||covers.length===3)return;
      const key=song.artwork||song.id;
      if(!seen.has(key)){seen.add(key);covers.push(song);}
    }
    add(this.current);
    for(const song of this.upcoming)add(song);
    for(const id of this.queue){
      if(covers.length===3)break;
      add(this.songById(id));
    }
    return covers;
  });
  private localReady = $state.raw<number[]>([]);
  duration = $derived(this.overrideDuration ?? this.current?.durationMs ?? 0);

  private native = Promise.resolve();
  private flowTicket?:{key:string;ticket?:number};
  private transportRevision=0;
  private request?: AbortController;
  private waveRequest?: AbortController;
  private waveTimer?: number;
  private deferredWave?: WaveSource;
  private volumeFrame?: number;
  seekVersion = $state(0);
  private resumeVolume = this.volume;
  private volumeChanged = false;
  importing = $state<ImportSource>();
  importProgress = $state.raw<ImportProgress>();
  importReport = $state.raw<ImportReport>();
  importAsPlaylists = $state(true);
  importLists = $state.raw<AddedPlaylist[]>([]);
  importListError = $state('');
  arranging = $state(false);
  private shelfRestore?:Promise<void>;
  stoppingImport = $state(false);
  removingLocal = $state('');
  private importVersion = 0;
  private localRestore?: Promise<void>;
  private polling = false;
  private localPlan: string | undefined = '';
  private planVersion = 0;
  private readonly warm = new SvelteMap<string,number>();
  private readonly warming = new Map<string,AbortController>();
  private readonly warmFailures = new Map<string,number>();
  private targets = new Map<string,Prediction>();
  private installed = false;

  isWarm(id: string) { return this.warm.has(id); }
  usesWidget(track: CloudTrack): track is CloudTrack & {widgetId: string} {
    return !this.offline.has(track.url) && !track.catalog && (track.access === 'unavailable' || track.access === 'widget') && !!track.widgetId;
  }
  private archiveBackup(track: CloudTrack) {
    return this.autoArchive && track.catalog?.provider==='apple' && knownCopies(track).some(marked);
  }
  canUseYandex(track: CloudTrack) { return this.yandex.musicAccess && yandexTrack(track); }
  canPlay(track: CloudTrack) { return !!this.pinned(track) || this.offline.has(track.url) || native(track) || this.canUseYandex(track) || this.usesWidget(track) ||
    this.archiveBackup(track) || !!queuePlayer(track); }
  private preferOther(song:Song) {
    const track=song.cloud;
    return track && !track.fromLikes && !this.pinned(track) && !this.offline.has(song.id) && this.playbackSource!=='all' &&
      (this.playbackSource!==sourceOf(track) || this.usesWidget(track)) && !this.collection?.find(t=>t.url===song.id)?.editionFile;
  }
  savedSources() {
    return this.songs.flatMap(({cloud}) => {
      if (!cloud || cloud.fromLikes || !this.offline.has(cloud.url) || reference(cloud)) return [];
      return cloud.catalog ? [cloud] : [{...cloud,access:'rss' as const}];
    });
  }
  isPrepared(song: Song) {
    const pinned=this.pinned(song.cloud);
    if(pinned) return this.isWarm(pinned.url) || this.offline.has(pinned.url);
    return song.local !== undefined ? this.localReady.includes(song.local) : this.isWarm(song.id) || this.preparedCopies.has(song.id);
  }

  prediction(track?:CloudTrack, discover=false):Prediction|undefined {
    if (!track || track.fromLikes || this.offline.has(track.url) || track.url===this.current?.id) return;
    const pinned=this.pinned(track);
    if(pinned) {
      if(this.offline.has(pinned.url) || this.audioId===pinned.url || (!native(pinned) && !this.canUseYandex(pinned))) return;
      return {track:pinned};
    }
    if (track.editionFile && native(track.editionFile)) return {track,copy:track.editionFile};
    if (native(track)) return {track};
    if (this.canUseYandex(track)) return {track};
    if (!track.durationMs || (!this.usesWidget(track) && !this.archiveBackup(track))) return;
    const copy=knownCopies(track).find(c=>native(c) && c.catalog?.downloadable || this.autoArchive && marked(c));
    if (copy) return {track,copy};
    if (discover && track.albumTitle && this.usesWidget(track)) return {track};
  }

  private forgetWarm(url:string) {
    clearTimeout(this.warm.get(url));
    this.warm.delete(url);
    this.preparedCopies.delete(url);
  }

  prefetch(targets:Map<string,Prediction>) {
    for (const [url,job] of this.warming) {
      if (!targets.has(url) || targets.get(url)?.copy?.url!==this.targets.get(url)?.copy?.url) {
        job.abort();
        this.warming.delete(url);
      }
    }
    for (const [url,{copy,track}] of targets) {
      const prior=this.preparedCopies.get(url);
      if (copy && prior?.url!==copy.url || !copy && native(track) && prior) this.forgetWarm(url);
    }
    this.targets=targets;
    this.fillCache();
  }

  private fillCache() {
    if (this.busy) return;
    let index=0;
    for (const [url,{track,copy}] of this.targets) {
      const more=index++<2;
      if (this.warming.size >= 2) break;
      const key=copy?.url ?? url;
      if (copy && marked(copy) && !this.autoArchive) continue;
      if ((this.warmFailures.get(key) ?? 0)>Date.now() || (!copy && !native(track) && this.copyMisses.get(url))) continue;
      if (this.warming.has(url) || this.isWarm(url) || this.offline.has(url) || this.current?.id===url) continue;
      const job=new AbortController();
      this.warming.set(url,job);
      const source=this.canUseYandex(track) ? Promise.resolve(undefined) : (copy || native(track)) ? Promise.resolve(copy) : findCopy(track,job.signal);
      void source.then(async file=>{
        if (job.signal.aborted || this.offline.has(url)) return;
        if (!file && !native(track) && !this.canUseYandex(track)) {this.copyMisses.set(url,true);return;}
        const alternate=archiveRequest(track,file);
        if (alternate && !this.autoArchive) return;
        await warmAudio(alternate ? url : file?.url ?? url,more || (!!file && !alternate),alternate);
        if (job.signal.aborted || this.offline.has(url) || this.current?.id===url || alternate && !this.autoArchive) return;
        this.warmFailures.delete(key);
        if (this.warm.size>=8) {
          const oldest=[...this.warm.keys()].find(id=>!this.targets.has(id));
          if (oldest) this.forgetWarm(oldest);
        }
        if (file) this.preparedCopies.set(url,file);
        const expiry=window.setTimeout(()=>{
          if (this.warm.get(url)!==expiry) return;
          this.forgetWarm(url);
          if (this.playing && !this.repeat && this.upcoming.some(song=>song.id===url)) this.fillCache();
        },150_000);
        this.warm.set(url,expiry);
      }).catch(() => {
        if (job.signal.aborted) return;
        if (this.warmFailures.size >= 64) this.warmFailures.delete(this.warmFailures.keys().next().value!);
        this.warmFailures.set(key,Date.now()+60_000);
      })
        .finally(() => {
          if (this.warming.get(url)!==job) return;
          this.warming.delete(url);
          this.fillCache();
        });
    }
  }

  prepare(upcoming: Song[], recent: Song[]) {
    const [first, second] = upcoming;
    const locals: [number | null, number | null] = [first?.local ?? null, second?.local ?? null];
    const replay = recent.flatMap(song => song.local === undefined ? [] : [song.local]).slice(0, 2);
    const key = locals.some(id => id !== null) || replay.length ? `${locals.join(':')}/${replay.join(':')}` : '';
    if (this.localPlan !== key) {
      const version = ++this.planVersion;
      this.localPlan = key;
      this.localReady = [];
      void prepareLocal(locals, replay).then(ready => {
        if (version === this.planVersion) this.localReady = ready;
      }).catch(() => { if (version === this.planVersion) this.localPlan = ''; });
    }
  }

  private send(action: Action | { type: 'start'; ticket: number; paused: boolean; transition?:Transition }) {
    const generation = this.frameKey;
    const seekVersion = this.seekVersion;
    this.native = this.native.then(async () => {
      if (generation !== this.frameKey && action.type !== 'volume') return;
      if (action.type === 'seek' && seekVersion !== this.seekVersion) return;
      const state = action.type === 'start' ? await startAudio(action.ticket, action.paused,action.transition) : await control(action);
      if (generation !== this.frameKey || action.type === 'volume' || action.type === 'stop') return;
      this.sync(state, seekVersion === this.seekVersion);
      if (action.type === 'start' && state.playing && this.current?.cloud) this.autoSave(this.current.cloud, this.playingSource);
      if ((action.type === 'play' || action.type === 'mix' || action.type === 'start') &&
          this.current && !this.fullWave && generation === this.frameKey) {
        const { local } = this.current;
        const saved = this.audioId;
        const source = local ?? (saved && this.offline.has(saved) ? { saved } : undefined);
        if (source !== undefined) this.waveTimer = window.setTimeout(() => this.readWaveform(source), 180);
      }
    }).catch(async error => {
      if (generation !== this.frameKey) return;
      if (this.current?.cloud && (action.type==='start' || action.type==='status')) {
        void this.recover(String(error),this.position,action.type==='start' ? action.paused : this.paused);
        return;
      }
      this.error = String(error);
      if (action.type === 'volume' || action.type === 'stop') return;
      this.overlap=undefined;
      this.busy = this.installed = false;
      this.playback = 'idle';
      await control({ type: 'stop' }).catch(() => {});
    });
    return this.native;
  }

  private sync(state: Playback, updatePosition: boolean) {
    if (!this.current || (this.current.local ?? null) !== state.index) return;
    if (this.overlap) {
      if (!state.overlapMs) this.overlap=undefined;
      else {
        const plan=this.overlap.plan;
        const fallback=plan.preservePitch && state.keylock===false;
        if (fallback || plan.durationMs!==state.overlapMs || state.fadeInMs!==undefined && state.fadeInMs!==plan.fadeInMs) {
          this.overlap={...this.overlap,plan:{...plan,durationMs:state.overlapMs,fadeInMs:state.fadeInMs ?? plan.fadeInMs,
            ...(fallback && {effect:'crossfade' as const,rate:1,preservePitch:false})}};
        }
      }
    }
    const advancing=this.playing&&!this.busy;
    this.busy = false;
    this.installed = true;
    this.playback = state.ended ? 'idle' : state.playing ? 'playing' : 'paused';
    if (state.playing) this.recordPlay(this.current.id,updatePosition?state.positionMs:this.position);
    const duration=state.durationMs ?? this.current.cloud?.durationMs;
    if(this.pinned(this.current.cloud)) this.overrideDuration=state.durationMs ?? this.playingSource?.durationMs;
    else if (duration!==this.current.durationMs) this.current.durationMs=duration;
    if (!this.fullWave && state.levels?.length) {
      this.bufferedWave = streamEnvelope(this.bufferedWave, this.duration, state.levels);
    }
    if (updatePosition) {
      this.rhythm = state.rhythm;
      this.position = state.positionMs;
      if(!advancing)this.meter?.seek(this.position);
      if(state.playing || state.ended || advancing)this.listened(this.position);
      if (state.ended) this.finish();
    }
  }

  private listened(position:number){
    if(this.current&&this.meter?.tick(position,this.duration))this.counts.record(this.current.id);
    const s=this.listening;
    if(!s || s.epoch!==this.discoverySettings.epoch || s.song!==this.current)return;
    const event=s.progress.tick(position,this.duration);
    if(event)this.discoverySettings.react(s.song,'',event);
  }

  private endListening(manual=false){
    this.meter=undefined;
    const s=this.listening;
    this.listening=undefined;
    if(!s || s.epoch!==this.discoverySettings.epoch || s.song!==this.current)return;
    const event=s.progress.end(this.duration,manual);
    if(event)this.discoverySettings.react(s.song,'',event);
  }

  private recordPlay(id: string,position=this.position) {
    if(this.lastPlayedSelection!==this.selection){
      this.lastPlayedSelection=this.selection;
      const track=this.current?.cloud, source=this.queueSource;
      // An edition can omit albumTitle. Only borrow it from an actual album entry, never a manual detour.
      if(track && !track.albumTitle?.trim() && source && (source.kind==='album' ||
        source.kind==='publication' && source.key?.includes('/album/')) && this.collection?.some(row=>row.url===id)){
        track.albumTitle=source.title;
      }
      this.meter=new PlayMeter(position);
      if(this.discoverySettings.learning && this.current && !this.current.cloud?.fromLikes){
        this.listening={song:this.current,epoch:this.discoverySettings.epoch,progress:new ListeningProgress(this.position)};
        if(this.recent.includes(id))this.discoverySettings.react(this.current,'','repeat');
      }
    }
    const next=afterPlay(this.recent,id,this.recentLimit);
    if (next===this.recent) return;
    const oldest=this.recent.at(-1);
    if (oldest && !next.includes(oldest)) this.recentStreams.delete(oldest);
    this.recent=next;
    const song=this.current;
    if (song?.id===id) void rememberPlay(song).catch(()=>{});
  }

  async setRecentLimit(limit:number) {
    if (!this.recentReady || this.savingRecentLimit || !validRecentLimit(limit) || limit===this.recentLimit) return;
    this.savingRecentLimit=true;
    this.recentError='';
    try {
      await updateListening({recentLimit:limit});
      this.recentLimit=limit;
      for (const id of this.recent.slice(limit)) this.recentStreams.delete(id);
      if (this.recent.length>limit) this.recent=this.recent.slice(0,limit);
    } catch (e) { this.recentError=String(e); }
    finally { this.savingRecentLimit=false; }
  }

  async poll() {
    if (!this.current || this.widgetId || this.busy || !this.playing || this.polling) return;
    this.polling = true;
    const key=this.frameKey,seek=this.seekVersion,revision=this.transportRevision;
    await this.send({ type: 'status' });
    this.polling = false;
    if (key!==this.frameKey || seek!==this.seekVersion || revision!==this.transportRevision || !this.playing || this.busy || this.overlap || !this.current) return;
    const next=this.upcoming[0], plan=this.nextFlow;
    if (next && plan) {
      this.flow.prepare(this,this.current,next);
      const source=plan.start-this.position<4500 ? this.flowSource(next) : undefined;
      if (source?.url) {
        const id=JSON.stringify([this.frameKey,next.id,source,plan.cue]);
        if (this.flowTicket?.key!==id) {
          const pending:{key:string;ticket?:number}={key:id};
          this.flowTicket=pending;
          void loadAudio(source.url,plan.cue,source.alternate).then(ticket=>pending.ticket=ticket)
            .catch(()=>{});
        }
        if (this.flowTicket.ticket===undefined) return;
      }
      if (this.position>=plan.start && this.position<plan.start+plan.transition.durationMs) {
        const remaining=plan.start+plan.transition.durationMs-this.position;
        if (remaining>=150) this.play(next,'advance',undefined,{...plan,transition:{...plan.transition,durationMs:remaining}});
      }
    }
  }

  private registerLocal(files:LocalTrack[]) {
    const additions:string[]=[];
    for (const file of files) {
      const id=`local:${file.id}`;
      if (this.library.has(id)) continue;
      this.library.set(id,new LocalSong(id,file,this.localDurations,this.files));
      additions.push(id);
      this.offlineAt.set(id,file.added);
      this.offline.add(id);
      if (file.liked) {this.likedAt.set(id,file.likedAt??file.added);this.liked.add(id);}
    }
    this.files.scan(additions);
    return additions;
  }

  async saveImportLists(){
    const groups=this.importReport?.groups;
    if(this.arranging || !groups?.length || this.removingLocal)return;
    this.arranging=true;this.importListError='';
    try {
      await Promise.all([this.shelfRestore,this.files.ready()]);
      if(this.stoppingImport)return;
      const resolved=groups.map(group=>({...group,songs:group.ids.map(id=>{
        const song=this.library.get('local:'+id);
        if(!song || song.local===undefined)throw new Error('Часть треков недоступна. Выберите файлы ещё раз.');
        return song;
      })}));
      this.importLists=await this.playlists.shelves.importGroups(resolved,()=>this.stoppingImport);
    } catch(e){this.importListError=e instanceof Error?e.message:String(e);}
    finally {this.arranging=false;}
  }

  async addFiles(source:ImportSource='files', autoPlay=true,ticket?:string) {
    if (this.importing || this.arranging || this.removingLocal) return;
    const automatic=this.importAsPlaylists;
    this.importing=source;
    this.error='';
    const version=++this.importVersion;
    const frame=this.frameKey;
    try {
      await this.localRestore;
      const report=await pickTracks(source,state=>{
        if (this.importVersion===version && this.importing) this.importProgress=state;
      },ticket);
      if (!report) return;
      const makeLists=automatic && (!autoPlay || report.groups?.some(group=>group.ids.length>1));
      this.importLists=[];this.importListError='';
      this.importReport=report;
      const ids=this.registerLocal(report.tracks);
      const origin=this.queueSource?.kind;
      if (ids.length && (!origin || ['import','library','downloads','link','search'].includes(origin))) {
        this.changeOrder(q=>appendFiles(q,ids,this.weight()));
      }
      if (autoPlay && ids.length && !report.cancelled && !this.current && !this.resolving && this.frameKey===frame) {
        this.playFrom(this.library.get(ids[0])!,{songs:this.lastImport,source:{kind:'import',title:'Импорт'}});
      }
      if (report.error) this.error=report.error;
      else if(makeLists && !report.cancelled && !report.limited && !this.stoppingImport){
        await this.saveImportLists();
        if(autoPlay && this.importListError)this.error=this.importListError;
      }
      else if (autoPlay && !ids.length && !report.cancelled) this.error=report.duplicates ? `Эти треки уже в «${downloadsTitle}».` : 'Не найдено поддерживаемых аудиофайлов.';
    } catch (error) { this.error = String(error); }
    finally { this.importing=undefined; this.importProgress=undefined; this.stoppingImport=false; }
  }

  async stopImport() {
    if (!this.importProgress || this.stoppingImport) return;
    this.stoppingImport=true;
    try {await cancelImport();}
    catch (error) {this.stoppingImport=false;this.error=String(error);}
  }

  async forgetLocal(song:Song) {
    if (song.local===undefined || this.importing || this.arranging || this.removingLocal) return;
    const {id}=song;
    this.removingLocal=id;
    try {
      await this.favoriteWrites;
      await removeImport(id.slice(6));
      if (this.current?.id===id) {
        this.frameKey++;
        this.resetWaveform();
        this.playback='idle';
        this.busy=this.installed=false;
        this.listening=undefined;
        this.meter=undefined;
        this.current=undefined;
        this.overlap=undefined;
        this.position=0;
        void this.send({type:'stop'});
      }
      this.changeOrder(q=>filterQueue(q,other=>other!==id));
      this.recent=this.recent.filter(other=>other!==id);
      void updateListening({forget:id.slice(6)}).catch(()=>{});
      this.liked.delete(id);
      this.offline.delete(id);
      this.likedAt.delete(id);
      this.offlineAt.delete(id);
      this.localDurations.delete(song.local);
      this.files.forget(id);
      this.library.delete(id);
    } catch (error) {this.error=String(error);}
    finally {this.removingLocal='';}
  }

  cancelResolve() {
    this.request?.abort();
    this.request = undefined;
    this.resolving = false;
  }

  private restoreStream(track:CloudTrack,rss:boolean,target:Map<string,Song>) {
    const access=track.catalog ? undefined : rss ? 'rss' : track.widgetId ? 'widget' : undefined;
    const known=this.library.get(track.url);
    if (!known) target.set(track.url,this.cloudSong({...track,access}));
    else if (known.cloud) {
      if(!known.cloud.albumTitle && track.albumTitle)known.cloud.albumTitle=track.albumTitle;
      if(!known.cloud.upc && track.upc)known.cloud.upc=track.upc;
      if (!known.cloud.access && access) {
        known.cloud.access=access;
        known.cloud.widgetId=track.widgetId;
      }
    }
  }

  async restore() {
    this.restoreChoices=loadSources().then(rows=>{
      for(const [id,row] of rows) this.overrides.set(id,row);
    }).catch(e=>{this.error=String(e);});
    const discovery=this.discoverySettings.load();
    const counts=this.counts.load();
    const listening=listeningState().then(saved=>{
      if (!Array.isArray(saved?.recent)) return;
      if (validRecentLimit(saved.recentLimit)) this.recentLimit=saved.recentLimit;
      if (!this.volumeChanged) {
        this.volume=saved.volume;
        this.resumeVolume=saved.resumeVolume;
      }
      return saved.recent;
    }).catch(e=>{this.recentError=String(e);});
    const archive=this.setArchiveDownloads();
    const shelves=this.shelfRestore=this.playlists.shelves.load(this.playlists.restore());
    this.localRestore=importedTracks().then(files=>{this.registerLocal(files);}).catch(error=>{this.error=String(error);});
    try {
      const rows = await savedTracks();
      const offlineIds:string[]=[];
      for (const { track, liked, offline, likedAt, offlineAt, copySource, format } of rows) {
        if (!track.catalog && track.widgetId) track.access='widget';
        if (!this.library.has(track.url)) this.library.set(track.url,this.cloudSong(track));
        if (offline) {
          this.library.get(track.url)!.format=format;
          this.offlineAt.set(track.url,offlineAt??0);
          this.offline.add(track.url);
          offlineIds.push(track.url);
        }
        if (offline && copySource?.catalog) this.copySources.set(track.url,copySource);
        if (liked && !this.changed.has(track.url)) {
          this.likedAt.set(track.url,likedAt??0);this.liked.add(track.url);
        }
      }
      this.files.scan(offlineIds);
    } catch (error) { this.error = String(error); }
    finally { this.restoring = false; this.changed.clear(); }
    const [history]=await Promise.all([listening,this.localRestore,archive,shelves,discovery,counts,this.restoreChoices]);
    for(const list of this.playlists.shelves.data.personal)for(const entry of list.tracks){
      if('track' in entry)this.restoreStream(entry.track,entry.rss,this.library);
    }
    this.recentReady=true;
    if (this.recent.length>this.recentLimit) this.recent=this.recent.slice(0,this.recentLimit);
    if (!history?.length) return;
    const recent=new Set(this.recent);
    for (const entry of history) {
      if (recent.size>=this.recentLimit) break;
      if ('local' in entry) {
        const id=`local:${entry.local}`;
        if (this.library.has(id)) recent.add(id);
        continue;
      }
      const {track,rss}=entry;
      if (recent.has(track.url)) continue;
      this.restoreStream(track,rss,this.recentStreams);
      recent.add(track.url);
    }
    this.recent=[...recent];
  }

  private unavailable() {
    this.cancelResolve();
    this.error = 'Нет гостевого потока. Подключите SoundCloud в разделе «Настройки → Аккаунты» и повторите запуск.';
  }

  private async playBookmark(track: CloudTrack, list?:PlaybackList) {
    this.cancelResolve();
    const request = this.request = new AbortController();
    this.resolving = true;
    this.error = this.failedPage = '';
    try {
      let found = matchRecording(track, this.savedSources());
      if (!found) {
        const hits = await searchTracks(mainArtist(track),request.signal).catch(()=>[]);
        if (request.signal.aborted) return;
        const handles = [...new Set(hits.map(hit=>hit.handle))].slice(0,4);
        const feeds=await Promise.all(handles.map(handle=>artistFeed({name:handle,handle}).catch(()=>undefined)));
        [found]=await resolveReferences([track],[],feeds.filter((feed):feed is Feed=>!!feed),request.signal,true);
        found ??= await findSongUpload(track,track.albumTitle ?? '',request.signal);
      }
      if (request.signal.aborted) return;
      if (found) this.playResolved(this.remember(found),list,track.url);
      else this.error = 'Полная версия не найдена. К закладке можно добавить свой файл.';
    } catch (error) {
      if (!request.signal.aborted) this.error = String(error);
    } finally { if (request === this.request) this.cancelResolve(); }
  }

  async setArchiveDownloads(enabled?: boolean) {
    if (this.updatingArchive) return;
    this.updatingArchive = true;
    try {
      this.autoArchive = await archiveDownloads(enabled) === true;
      if (!this.autoArchive) {
        for (const [url,copy] of this.preparedCopies) if (marked(copy)) this.forgetWarm(url);
        for (const [url,{copy}] of this.targets) if (copy && marked(copy)) this.warming.get(url)?.abort();
      }
    }
    catch (error) { this.error = String(error); }
    finally { this.updatingArchive = false; }
  }

  private autoSave(track: CloudTrack, source?: CloudTrack) {
    if (this.skipAutoSave===track.url || track.fromLikes || this.pinned(track) || this.offline.has(track.url) || this.saving.has(track.url)) return;
    if (source && this.sources.tried.has(source.url)) return;
    if (track.catalog) {
      if (this.archiveBackup(track)) void this.save(track,'archive');
      else if (this.autoArchive && track.catalog.provider==='archive' && track.catalog.downloadable) void this.save(track);
    } else if (source || this.usesWidget(track)) {
      if (!source && this.usesWidget(track)) void this.save(track,'precache',undefined,true,this.current?.id===track.url ? 'playing' : 'next');
      else if (this.autoArchive && (!source || source.catalog?.provider==='archive')) {
        void this.save(source ? {...track,editionFile:source} : track,'archive');
      }
    } else void this.save(track,'direct',undefined,false,this.current?.id===track.url ? 'playing' : 'next');
  }

  hasDownload(track:CloudTrack) {
    if (track.catalog?.provider==='yandex') return this.canUseYandex(track);
    if (track.catalog?.provider==='youtube' || track.catalog?.provider==='ytmusic') return true;
    return track.access==='rss' || track.catalog?.downloadable || this.preparedCopies.has(track.url) ||
      ((!track.catalog || track.catalog.provider==='apple') && knownCopies(track).some(copy=>copy.catalog?.downloadable || marked(copy)));
  }

  requestDownload(tracks:CloudTrack[],id='',title=tracks[0]?.title ?? '',publication?:MusicPage) {
    if (!tracks.length || this.confirmation || (id && this.batch)) return;
    const snapshot=tracks.map(track=>({...track,copies:yandexTrack(track) ? [] : knownCopies(track)}));
    const item=snapshot.flatMap(t=>t.copies).map(archiveItem).find(Boolean);
    if (item && !this.autoArchive) this.confirmation={tracks:snapshot,id,title,item,publication};
    else void this.downloadPlan({tracks:snapshot,id,title,publication});
  }

  cancelBatch(){
    if(!this.batch)return;
    this.batch.cancelled=true;
    if(this.current && this.transfers.get(this.current.id)?.priority==='batch') this.skipAutoSave=this.current.id;
    this.transfers.cancelBatch();
  }

  cancelSave(id:string){
    if(this.current?.id===id)this.skipAutoSave=id;
    this.transfers.cancel(id);
  }

  async downloadPlan(plan:SavePlan) {
    this.confirmation=undefined;
    this.error='';
    const {id,item}=plan;
    const tracks=Array.from(new Map(plan.tracks.map(track=>[track.url,track])).values());
    const mode=(track:CloudTrack)=>!yandexTrack(track) && (track.editionFile || this.usesWidget(track) || reference(track)) ? 'copy' : 'direct';
    if (!id) return this.save(tracks[0],mode(tracks[0]),item);
    if (this.batch) return;
    this.downloadPage=plan.publication;
    this.batch={id,done:0,total:tracks.length,cancelled:false};
    const job=this.batch;
    const rows=tracks.values();
    let failed=0;
    const worker=async()=>{
      for (const t of rows) {
        if (job.cancelled) return;
        if (!this.offline.has(t.url)) await this.save(t,mode(t),item,true);
        if (this.offline.has(t.url)) job.done++;
        else if (!job.cancelled) failed++;
      }
    };
    try {await Promise.all([worker(),worker()]);}
    finally {
      if (failed) this.error=`${plan.title}: сохранено ${job.done} из ${job.total}. Не удалось загрузить: ${failed}.`;
      this.batch=undefined;
      this.downloadPage=undefined;
    }
  }

  save(track: CloudTrack, mode:SaveMode = 'direct', confirmedItem?:string, batch=false, priority:SavePriority=batch ? 'batch' : 'manual') {
    const id=track.url;
    if(this.offline.has(id)) return Promise.resolve();
    if(mode==='attach') return this.transfer(track,mode,confirmedItem,batch);
    if(!this.transfers.get(id)) {this.queuedSaves.add(id);this.cancellableSaves.add(id);}
    if(priority==='manual') this.autoSaves.delete(id);
    else if(!this.transfers.get(id) && !track.catalog) this.autoSaves.add(id);
    const done=this.transfers.enqueue(id,priority,job=>{
      this.queuedSaves.delete(id);
      return this.transfer(track,mode,confirmedItem,batch,job);
    },()=>this.offline.has(id));
    return done.finally(()=>{
      if(!this.transfers.get(id)) {this.queuedSaves.delete(id);this.autoSaves.delete(id);this.cancellableSaves.delete(id);}
    });
  }

  private async transfer(track: CloudTrack, mode:SaveMode, confirmedItem?:string, batch=false,job?:SaveJob) {
    const id = track.url;
    const attach=mode==='attach';
    const precache=mode==='precache';
    const automatic=mode==='archive' || precache;
    const searchCopy=mode==='copy' || mode==='archive';
    if (this.offline.has(id) || this.saving.has(id)) return;
    if (mode==='direct' && !this.canUseYandex(track) && (track.access === 'unavailable' || track.access === 'widget' || (track.catalog && !track.catalog.downloadable))) return;
    if (searchCopy && !this.usesWidget(track) && !(track.access==='rss' && track.editionFile) && !(track.catalog?.provider==='apple' && (confirmedItem || this.autoArchive))) return;
    this.saving.add(id);
    const signal=job?.controller.signal ?? new AbortController().signal;
    const cancel=()=>{if(job) void cancelDownload(job.requestId).catch(()=>{});};
    signal.addEventListener('abort',cancel,{once:true});
    try {
      if (attach) {
        if (!await attachTrack(track)) return;
      } else {
        if (!track.access && !track.catalog) {
          const entries = await profileTracks(new URL(id).pathname.split('/')[1]);
          signal.throwIfAborted();
          const entry = entries.find(row => row.url === id);
          if (!entry) {
            track.access = 'unavailable';
            if (!track.widgetId) {
              const info = await resolveTrack(id, signal).catch(() => undefined);
              if (info) Object.assign(track, info);
            }
            return;
          }
          Object.assign(track, entry, {access: 'rss'});
        }
        const update=(percent:number)=>{
          if (!signal.aborted && this.transfers.get(id)===job && percent>(this.progress.get(id) ?? -1)) this.progress.set(id,percent);
        };
        const download=(copy?:CloudTrack,item?:string,background=false)=>{
          signal.throwIfAborted();
          return downloadTrack(track,update,copy,item,background,job?.requestId);
        };
        const copies=knownCopies(track);
        const prepared=track.editionFile ?? this.preparedCopies.get(id);
        const candidates=new Map((prepared?[prepared,...copies]:copies)
          .filter(copy=>!automatic || copy.catalog?.provider==='archive').map(copy=>[copy.url,copy]));
        if (searchCopy && !candidates.size) {
          const match=await findCopy(track,signal,!automatic,automatic);
          signal.throwIfAborted();
          if (match) candidates.set(match.url,match);
          else if (!batch && (!automatic || this.autoArchive)) {
            const album=await albumCopies(track,signal,automatic).catch(()=>[]);
            for(const copy of album) if (!automatic || copy.catalog?.provider==='archive') candidates.set(copy.url,copy);
          }
          if (automatic && !candidates.size) return;
        }
        let failure:unknown;
        let done=false;
        if (!searchCopy) {
          try {await download(undefined,undefined,precache);done=true;}
          catch (e) {
            signal.throwIfAborted();
            if (track.catalog || /диск|права на запись|место/i.test(String(e))) throw e;
            failure=e;
            if (!precache && !candidates.size && track.durationMs) {
              const fallback=await findCopy(track,signal,!batch);
              if (fallback) candidates.set(fallback.url,fallback);
            }
          }
        }
        for (const copy of candidates.values()) {
          if (done) break;
          signal.throwIfAborted();
          if (automatic && !this.autoArchive) return;
          const item=archiveItem(copy);
          if (item && item!==confirmedItem && !this.autoArchive) {
            if (searchCopy && !batch && !this.confirmation) {
              this.requestDownload([{...track,copies:[copy]}]);
              return;
            }
            continue;
          }
          if (!item && !copy.catalog?.downloadable) continue;
          try {
            const source=await download(copy,item);
            if (source?.catalog) this.copySources.set(id,source);
            done=true;
          } catch (e) {
            if (/диск|место/i.test(String(e))) throw e;
            failure=e;
          }
        }
        if (!done && searchCopy && !automatic && !track.catalog && id.startsWith('https://soundcloud.com/')) {
          try {
            await download();
            done=true;
          } catch (e) {
            if (/диск|место/i.test(String(e))) throw e;
            failure ??= `Копию с разрешением на скачивание не нашли. ${String(e)}`;
          }
        }
        if (!done && !automatic && (track.catalog?.provider==='youtube' || track.catalog?.provider==='ytmusic')) {
          try {
            this.progress.delete(id);
            await download();
            done=true;
          } catch (e) {
            if (/диск|место/i.test(String(e))) throw e;
          }
        }
        if (!done) throw failure ?? 'Копию с разрешением на скачивание не нашли. Трек можно слушать через SoundCloud или добавить свой файл.';
      }
      const saved=this.remember(track);
      saved.format=await savedFormat(id).catch(()=>null) ?? undefined;
      this.offlineAt.set(id,Date.now()*1000);
      this.offline.add(id);
      this.files.scan([id]);
      this.forgetWarm(id);
      if ((this.playingSource?.url ?? this.current?.id) === id && !this.widgetId && this.installed) void this.readWaveform({ saved:id });
    } catch (error) { if(!batch && !signal.aborted)this.error = `${track.title}: ${String(error)}`; }
    finally { signal.removeEventListener('abort',cancel); this.progress.delete(id); this.saving.delete(id); }
  }

  async removeCopy(track: CloudTrack) {
    if (this.saving.has(track.url)) return;
    this.saving.add(track.url);
    try {
      await removeDownload(track.url);
      if (this.current?.id===track.url) this.skipAutoSave=track.url;
      forgetWaveform(track.url);
      this.offline.delete(track.url);
      this.files.forget(track.url);
      const song=this.library.get(track.url);
      if(song) song.format=undefined;
      this.offlineAt.delete(track.url);
      this.copySources.delete(track.url);
      if (this.queueSource?.kind==='downloads' && track.url!==this.current?.id && !this.manual.includes(track.url)) {
        this.changeOrder(q=>filterQueue(q,id=>id!==track.url));
      }
    } catch (error) { this.error = String(error); }
    finally { this.saving.delete(track.url); }
  }

  private cloudSong(track: CloudTrack): Song {
    const files=this.files;
    if (track.editionFile) track={...track,editionFile:undefined};
    const song=$state<Song>({
      id: track.url, cloud: track, durationMs: track.durationMs,
      get title() { return uploadCredit(this.cloud!)?.title ?? this.cloud!.title; },
      get artist() { return uploadCredit(this.cloud!)?.artist ?? this.cloud!.artist; },
      get fileInfo() {return files.get(this.id);},
      get artwork() { return this.cloud!.artwork || files.artwork(this.id); },
    });
    return song;
  }

  remember(track: CloudTrack) {
    if (track.editionFile) track={...track,editionFile:undefined};
    const known = this.library.get(track.url);
    if (known) {
      if (track.fromLikes && !known.cloud?.fromLikes) {
        this.beforeLikes.set(track.url,known);
        const replacement=this.cloudSong({...track});
        this.library.set(track.url,replacement);
        return replacement;
      }
      if (known.cloud && known.cloud !== track && (track.access || track.catalog)) Object.assign(known.cloud, track);
      return known;
    }
    const suggestion = track.fromLikes ? undefined : this.suggestions.get(track.url);
    if (suggestion?.cloud && suggestion.cloud !== track && (track.access || track.catalog)) Object.assign(suggestion.cloud, track);
    const song=suggestion ?? this.cloudSong(track);
    this.library.set(track.url,song);
    return song;
  }

  private firstTrack<T extends Song|CloudTrack>(items:T[],source:QueueSource) {
    const id=(item:T)=>'id' in item?item.id:item.url;
    const order=linkedOrder(items,id,playlistSource(source)?this.flow.pairs:[]);
    const {enabled,randomStart}=this.preferences.shuffle;
    if(source.sorted||!enabled||!randomStart||searchQueue(source))return order.items[0];
    const heads=order.previous ? items.filter(t=>!order.previous!.has(id(t))) : items;
    const weight=this.weight();
    return heads[weight?weightedIndex(heads,id,weight):Math.floor(Math.random()*heads.length)];
  }

  startCollection(tracks: CloudTrack[], source:QueueSource, shuffle = false) {
    const playable=tracks.filter(track=>this.canPlay(track));
    if (!playable.length) return;
    if(shuffle&&!this.preferences.shuffle.enabled)this.preferences.setShuffle({enabled:true});
    this.repeat = false;
    const first=this.firstTrack(playable,source);
    this.playResolved(this.remember(first),{tracks,source},first.url,true);
  }

  startSongs(songs:Song[],source:QueueSource,shuffle=false) {
    const playable=songs.filter(t=>!t.cloud||this.canPlay(t.cloud));
    if(shuffle&&playable.length&&!this.preferences.shuffle.enabled)this.preferences.setShuffle({enabled:true});
    const first=this.firstTrack(playable,source);
    if(!first){this.error='В этом списке нет доступных для воспроизведения треков.';return;}
    this.repeat=false;
    this.playResolved(first.cloud ? this.remember(first.cloud) : first,{songs,source},first.id,true);
  }

  private suggest(track:CloudTrack) {
    if (this.library.has(track.url)) this.remember(track);
    else if (!this.suggestions.has(track.url)) this.suggestions.set(track.url,this.cloudSong(track));
  }

  extendCollection(tracks: CloudTrack[], additions: CloudTrack[]) {
    if (this.collection !== tracks) return;
    const ids=additions.filter(t=>this.canPlay(t)).map(t=>t.url);
    const fresh=new Set(this.changeOrder(q=>appendRecommendations(q,ids,this.weight())));
    for (const track of additions) if (fresh.has(track.url)) this.suggest(track);
  }

  playFrom(selected:Song|CloudTrack, list?:PlaybackList) {
    const cloud='url' in selected ? selected : selected.cloud;
    const id='url' in selected ? selected.url : selected.id;
    if (id===this.current?.id && (this.busy || this.playing || !list || sameSource(this.queueSource,list.source))) {
      this.toggle();return;
    }
    if (cloud && !this.canPlay(cloud)) {
      if (reference(cloud)) void this.playBookmark(cloud,list);
      else void this.addCloud(id,cloud,list);
      return;
    }
    this.playResolved('url' in selected ? this.remember(selected) : selected,list,id);
  }

  private playResolved(song:Song,list:PlaybackList|undefined,requested:string,restart=false) {
    if (!list) {this.play(song);return;}
    const {source}=list;
    const kind=source.kind==='search' || source.kind==='link' ? 'choose' : 'collection';
    const ids:string[]=[];
    this.suggestions.clear();
    if ('songs' in list) {
      for (const item of list.songs) {
        if (item.id===requested) ids.push(song.id);
        else if ((source.kind==='recent' || source.kind==='recommendations') && item.cloud && !this.library.has(item.id) && this.canPlay(item.cloud)) {
          this.suggest(item.cloud);
          ids.push(item.id);
        }
        else if (this.library.has(item.id) && (!item.cloud || this.canPlay(item.cloud))) ids.push(item.id);
      }
    } else {
      for (const track of list.tracks) {
        if (track.url===requested) ids.push(song.id);
        else if (this.canPlay(track)) {this.suggest(track);ids.push(track.url);}
      }
    }
    if (!ids.includes(song.id)) ids.unshift(song.id);
    const collection=kind==='collection' && 'tracks' in list ? list.tracks : undefined;
    if (!restart && song.id===this.current?.id) {
      this.collection=collection;
      this.changeOrder(q=>{
        q.shuffle=!source.sorted&&this.preferences.shuffle.enabled&&!searchQueue(source);
        if(!q.shuffle)q.bag=[];
        selectTrack(q,song.id,song.id,kind,ids,source,this.weight());
        this.spaceShuffle(q,song.id);
      });
      this.toggle();
    } else this.play(song,kind,{source,ids,collection});
  }

  async addCloud(input: string, row?:CloudTrack, list?:PlaybackList): Promise<boolean> {
    this.cancelResolve();
    const request = this.request = new AbortController();
    this.resolving = true;
    this.error = '';
    try {
      const url = trackUrl(input);
      const saved = this.library.get(url);
      const start=(song:Song)=>this.playResolved(song,list ?? (row ? undefined : {source:{kind:'link',title:'По ссылке'},songs:[song]}),url);
      if (saved && (this.offline.has(url) || this.pinned(saved.cloud))) {
        start(saved);
        return true;
      }
      const [, handle, slug] = new URL(url).pathname.split('/');
      const candidate=row ?? saved?.cloud;
      const entries = candidate?.access === 'unavailable' ? [] : await profileTracks(handle).catch(() => undefined);
      if (request.signal.aborted) return false;
      const entry = entries?.find(item => item.url === url);
      const selected: CloudTrack = candidate ?? entry ?? { url, title:slug, artist:`@${handle}` };
      if (entry) {
        Object.assign(selected, entry, { access: 'rss' });
      } else {
        const info = candidate?.widgetId ? candidate : await resolveTrack(url, request.signal).catch(() => undefined);
        if (request.signal.aborted) return false;
        if (!info && !selected.fromLikes && !selected.durationMs) {
          const details=await soundCloudDetails({kind:'track',url,id:selected.widgetId}).catch(()=>null);
          if (request.signal.aborted) return false;
          if (details?.url===url && details.durationMs) {
            Object.assign(selected,{title:details.title,artist:details.artist,durationMs:details.durationMs,artwork:details.artwork});
          }
        }
        if (!entries && !info && !selected.durationMs) throw new Error('Нет ответа от SoundCloud. Повторите попытку.');
        if (selected.access !== 'rss') Object.assign(selected, info, { access:'unavailable' });
        if (!this.canPlay(selected)) {
          if (this.autoSwitch && !selected.fromLikes && selected.durationMs && !selected.artist.startsWith('@')) {
            const sources=new PlaybackSources();
            request.signal.addEventListener('abort',()=>sources.cancel(),{once:true});
            const alternative=await sources.next(selected,this.savedSources());
            sources.cancel();
            if (request.signal.aborted) return false;
            if (alternative) {start(this.remember(alternative));return true;}
          }
          if (!row) this.missingLink = selected;
          else this.unavailable();
          return false;
        }
      }
      start(this.remember(selected));
      return true;
    } catch (error) {
      if (!request.signal.aborted) this.error = error instanceof Error ? error.message : String(error);
      return false;
    } finally {
      if (request === this.request) this.cancelResolve();
    }
  }

  private cancelWaveform() {
    clearTimeout(this.waveTimer);
    this.deferredWave = undefined;
    this.waveRequest?.abort();
    this.waveRequest = undefined;
  }

  private resetWaveform(id?: string) {
    this.cancelWaveform();
    this.rhythm=undefined;
    this.fullWave = id ? cachedWaveform(id) : undefined;
    this.bufferedWave = undefined;
  }

  resumeWaveform() {
    const source = this.deferredWave;
    this.deferredWave = undefined;
    if (source !== undefined) void this.readWaveform(source);
  }

  private async readWaveform(source: WaveSource) {
    if (!this.current || this.fullWave || this.waveRequest) return;
    if (document.hidden) {
      this.deferredWave = source;
      return;
    }
    const request = this.waveRequest = new AbortController();
    const key = typeof source === 'string' ? source : typeof source === 'number' ? this.current.id : source.saved;
    try {
      const samples = await loadWaveform(key, source, request.signal);
      if (!request.signal.aborted && samples) {
        this.fullWave = samples;
        this.bufferedWave = undefined;
      }
    } catch {}
    finally { if (this.waveRequest === request) this.waveRequest = undefined; }
  }

  flowSource(item:TrackInfo) {
    if (item.local!==undefined) return {index:item.local};
    const track=item.cloud;
    if (!track || !this.canPlay(track)) return;
    const pinned=this.pinned(track);
    if(pinned) return native(pinned) || this.canUseYandex(pinned) || this.offline.has(pinned.url) ? {url:pinned.url} : undefined;
    if (this.offline.has(item.id)) return {url:item.id};
    const source=item.id===this.current?.id ? this.playingSource :
      this.collection?.find(t=>t.url===item.id)?.editionFile ?? this.preparedCopies.get(item.id);
    if (source && this.canUseYandex(source)) return {url:source.url};
    if (source && (this.usesWidget(source) || queuePlayer(source))) return;
    if (source && native(source)) return {url:source.url};
    if (native(track) || this.canUseYandex(track)) return {url:item.id};
    const alternate=archiveRequest(track,source ?? (this.archiveBackup(track) ? knownCopies(track).find(marked) : undefined));
    if (alternate && this.autoArchive) return {url:item.id,alternate};
  }

  flowSong(item:TrackInfo) {
    return item.cloud ? this.remember(item.cloud) : this.songById(item.id);
  }

  mixNow(item:TrackInfo) {
    const song=this.flowSong(item);
    if (!this.current || !song || this.current.id===song.id || !this.playing || this.widgetId || !this.flowSource(song)) return;
    const plan=this.flow.plan(this.current,song,true,this.flow.find(this.current.id,song.id) ?? this.flow.options);
    if (!plan) return;
    this.next(song.id);
    this.play(song,'advance',undefined,plan);
  }

  async pauseForPreview() {
    this.transportRevision++;
    const key=this.frameKey;
    if (!this.playing || this.busy) return;
    if (this.widget || this.service) this.toggle();
    else await this.send({type:'toggle'});
    if (key===this.frameKey && this.paused) return key;
  }

  showPlayers(page?:string,track?:SongCredit) {
    const initial=servicePlayer(page);
    if (track?.fromLikes || (!initial && !track?.durationMs)) return;
    this.serviceDialog={initial,track};
  }

  async chooseAudio(item:TrackInfo,row?:CloudTrack) {
    if(!sourceReference(item)) throw Error('Источник можно изменить только у публичного трека.');
    await this.restoreChoices;
    const selected=await saveSource(item.id,row);
    if(selected) this.overrides.set(item.id,selected);
    else this.overrides.delete(item.id);
    this.forgetWarm(item.id);
    this.flowTicket=undefined;
    const song=this.current;
    if(song?.id!==item.id || !song.cloud || song.cloud.fromLikes) return;
    const paused=this.paused;
    const active=this.playing || paused || this.busy;
    this.sources.cancel();
    this.sources=new PlaybackSources();
    this.original=undefined;
    this.recovering=false;
    this.frameKey++;
    this.overlap=undefined;
    this.releaseWidget();
    this.playingSource=selected ?? (this.offline.has(item.id) ? this.copySources.get(item.id) : undefined);
    this.overrideDuration=selected?.durationMs;
    this.resetWaveform(selected?.url ?? item.id);
    if(this.duration) this.position=Math.min(this.position,this.duration-1);
    this.meter?.seek(this.position);
    this.listening?.progress.seek(this.position);
    this.seekVersion++;
    this.installed=false;
    this.error=this.failedPage='';
    this.deferredSource=paused;
    this.busy=active && !paused;
    this.playback=paused ? 'paused' : 'idle';
    if(!active || paused) {void this.send({type:'stop'});return;}
    this.openRecording(song,this.position);
  }

  async pauseForService() {
    this.cancelResolve();
    await this.native;
    if (!this.serviceDialog) return;
    if (this.busy) this.toggle();
    else if (this.widget && (!this.paused || this.resuming)) {
      this.widgetPaused=true;
      this.resuming=false;
      this.widget.volume(0);
      this.widget.pause();
      this.playback='paused';
    } else await this.pauseForPreview();
    await this.native;
  }

  play(song: Song, kind: Selection = 'choose', start?: QueueStart, planned?:Plan) {
    if (song.cloud && reference(song.cloud) && !this.canPlay(song.cloud)) return;
    if (song.cloud && !this.canPlay(song.cloud)) {
      void this.addCloud(song.id, song.cloud);
      return;
    }
    this.cancelResolve();
    this.serviceDialog=undefined;
    this.sources.cancel();
    this.sources=new PlaybackSources();
    this.original=undefined;
    this.recovering=false;
    if (start || (kind==='choose' && !this.queue.includes(song.id))) this.collection=start?.collection;
    const previous=this.current;
    const audio=this.pinned(song.cloud) ?? song.cloud;
    const widgetRecipe=previous && kind!=='repeat' && (this.playing || kind==='advance') && audio && this.usesWidget(audio)
      ? recipeFor(this.flow.state,previous,song,this.playing) : undefined;
    const prefer=!planned && this.preferOther(song);
    const plan=!prefer && (planned || this.flow.options.enabled) && previous && this.playing && !this.widgetId && !this.overlap && kind!=='repeat' && this.flowSource(song)
      ? planned ?? this.flow.plan(previous,song,true) : undefined;
    this.overlap=plan && previous ? {previous,cue:plan.cue,plan:plan.transition} : undefined;
    const cue=plan?.cue ?? 0;
    const ticket=planned && this.flowTicket?.key===JSON.stringify([this.frameKey,song.id,this.flowSource(song),cue]) ? this.flowTicket.ticket : undefined;
    this.flowTicket=undefined;
    this.releaseWidget(this.current?.id !== song.id && (this.playing || this.paused));
    this.widgetIntro=widgetRecipe ? Math.min(3000,incomingMs(widgetRecipe)/2) : 0;
    this.resetWaveform(song.id);
    if (song.cloud && !this.library.has(song.id)) song = this.remember(song.cloud);
    this.changeOrder(q=>{
      if(start){
        q.shuffle=!start.source.sorted&&this.preferences.shuffle.enabled&&!searchQueue(start.source);
        if(!q.shuffle)q.bag=[];
      }
      selectTrack(q,previous?.id,song.id,kind,start?.ids,start?.source,this.weight());
      if (kind!=='repeat') this.spaceShuffle(q,song.id);
    });
    this.endListening();
    this.overrideDuration=undefined;
    this.deferredSource=false;
    this.selection++;
    this.skipAutoSave=undefined;
    this.frameKey++;
    this.current = song;
    this.playingSource = this.offline.has(song.id) ? this.copySources.get(song.id) : undefined;
    this.position = 0;
    this.busy = true;
    this.installed = false;
    this.playback = 'idle';
    this.error = '';
    this.failedPage = '';
    this.openRecording(song,cue,!!prefer,plan,ticket);
  }

  private openRecording(song:Song,cue:number,prefer=!!this.preferOther(song),plan?:Plan,ticket?:number) {
    const prepared=this.preparedCopies.get(song.id);
    this.forgetWarm(song.id);
    const pinned=this.pinned(song.cloud);
    if(pinned) {
      this.forgetWarm(pinned.url);
      this.overrideDuration=pinned.durationMs;
      this.playingSource=pinned;
      this.resetWaveform(pinned.url);
      if(native(pinned) || this.offline.has(pinned.url) || this.canUseYandex(pinned)) {
        void this.stream(pinned.url,cue,false,undefined,plan?.transition,ticket);
      } else {
        const key=this.frameKey;
        void this.send({type:'stop'}).then(()=>{
          if(key===this.frameKey) this.startSource(pinned,cue,false);
        });
      }
      return;
    }
    if (song.cloud && prefer && !this.archiveBackup(song.cloud)) {
      void this.startPreferred(song.cloud,this.playbackSource,cue);
      return;
    }
    if (song.cloud && this.archiveBackup(song.cloud) && !this.offline.has(song.id)) {
      this.playingSource=knownCopies(song.cloud).find(marked);
      void this.stream(song.id,cue,false,undefined,plan?.transition,ticket);
      return;
    }
    const file=this.collection?.find(track=>track.url===song.id)?.editionFile;
    if (song.cloud && file && native(file) && !this.offline.has(song.id)) {
      this.playingSource=file;
      void this.stream(file.url,cue,false,this.usesWidget(song.cloud) ? song.cloud.widgetId : undefined,plan?.transition,ticket);
      return;
    }
    if (song.local !== undefined) {
      this.planVersion++;
      this.localPlan = undefined;
      this.localReady = this.localReady.filter(index => index !== song.local);
      void this.send(plan ? {type:'mix',value:{index:song.local,cue_ms:cue,plan:plan.transition}} : {type:'play',value:song.local});
    } else if (song.cloud && this.usesWidget(song.cloud)) {
      const copy=prepared && !song.cloud.fromLikes && (!marked(prepared) || this.autoArchive) ? prepared : undefined;
      if (copy) {
        this.playingSource=copy;
        void this.stream(marked(copy) ? song.id : copy.url,cue,false,song.cloud.widgetId,plan?.transition,ticket);
        return;
      }
      const key = this.frameKey;
      const id = song.cloud.widgetId;
      void this.send({ type: 'stop' }).then(() => {
        if (key === this.frameKey) this.startWidget(id,false,cue);
      });
    } else if (song.cloud && !this.canUseYandex(song.cloud) && queuePlayer(song.cloud) && !this.offline.has(song.id)) {
      void this.startPreferred(song.cloud,'all',cue);
    } else void this.stream(song.id, cue, false,undefined,plan?.transition,ticket);
  }

  private async startPreferred(track:CloudTrack,preference:DefaultSource,offset=0) {
    const key=this.frameKey;
    await this.send({type:'stop'});
    if (key!==this.frameKey) return;
    const file=track.durationMs && !track.fromLikes ? matchRecording({...track,artist:track.credits || track.artist},this.savedSources()) : undefined;
    const chosen=file ?? (preference!=='all' && sourceOf(track)!==preference ?
      await this.sources.prefer(track,preference,knownCopies(track)) : undefined);
    if (key!==this.frameKey) return;
    if (chosen) {
      this.sources.tried.add(chosen.url);
      this.original=track;
    }
    this.startSource(chosen ?? track,offset,false);
  }

  private startSource(track:CloudTrack,offset:number,paused:boolean) {
    this.playingSource=track.url===this.current?.id ? undefined : track;
    this.resetWaveform(track.url);
    if (this.usesWidget(track)) return this.startWidget(track.widgetId,false,offset,paused);
    if (native(track) || this.offline.has(track.url) || this.canUseYandex(track)) {void this.stream(track.url,offset,paused);return;}
    const player=queuePlayer(track);
    if (!player || !track.durationMs) {void this.recover('Нет доступного плеера.',offset,paused);return;}
    const key=this.frameKey;
    let first=true;
    this.service={player,url:track.url,key,duration:track.durationMs,receive:(kind,ms)=>{
      if (key!==this.frameKey || this.service?.key!==key || !this.current) return;
      switch (kind) {
        case 'duration':
          if(ms>0 && this.pinned(this.current.cloud)) this.overrideDuration=ms;
          else if(ms>0) this.current.durationMs=ms;
          break;
        case 'position': if (this.installed && !this.paused) {this.position=ms;this.listened(ms);}break;
        case 'play':
          this.busy=false;
          this.installed=true;
          if(!this.playing)this.meter?.seek(this.position);
          this.playback='playing';
          this.recordPlay(this.current.id,offset);
          if (first && offset) this.service.command?.('seek',offset);
          if (first && paused) this.toggle();
          first=false;
          break;
        case 'pause': this.playback='paused';break;
        case 'finish': this.service=undefined;this.finish();break;
        case 'preview': case 'error':
          void this.recover(kind==='preview' ? 'Доступен только фрагмент.' : 'Площадка не смогла включить запись.',this.position,this.paused || (first && paused));
          break;
      }
    }};
  }

  stopService() {
    if (!this.service) return;
    this.sources.cancel();
    this.closeWidget();
    this.playingSource=undefined;
    this.original=undefined;
  }

  private releaseWidget(keep = false) {
    this.service?.command?.('stop');
    this.service=undefined;
    clearTimeout(this.widgetTimer);
    this.widgetIntro=0;
    this.widgetGain=1;
    this.widgetPaused=this.resuming=false;
    this.online.release(keep && !!this.current?.cloud && this.usesWidget(this.current.cloud));
  }

  private closeWidget() {
    if (!this.widgetId) return;
    this.frameKey++;
    this.releaseWidget();
    this.busy = this.installed = false;
    this.playback = 'idle';
    this.position = 0;
  }

  private widgetLevel(force=false) {
    if (!this.widget || this.widgetPaused) return;
    const next=this.upcoming[0];
    const r=this.current && !this.repeat && next ? recipeFor(this.flow.state,this.current,next) : undefined;
    const out=r && this.duration ? Math.min(3000,r.durationMs/2,this.duration/3) : 0;
    const intro=this.flow.options.enabled ? this.widgetIntro : 0;
    const level=Math.min(1,intro ? this.position/intro : 1,out ? (this.duration-this.position)/out : 1);
    const gain=Math.max(.08,Math.sin(Math.max(0,level)*Math.PI/2));
    if (force || gain!==this.widgetGain) this.widget.volume(this.volume,gain);
    this.widgetGain=gain;
  }

  private startWidget(id: string, retried=false, offset=0, paused=false,accountError?:string) {
    const key = this.frameKey;
    let waitingForClock=offset===0;
    let started=false;
    const fail = (message:string) => {
      if (key !== this.frameKey) return;
      void this.recover(!started && accountError ? accountError : message,this.position || offset,this.paused || paused && !started);
    };
    this.widgetTimer = window.setTimeout(()=>fail('SoundCloud не ответил вовремя. Нажмите Play, чтобы повторить.'), 18000);
    this.online.open(id, (event, widget) => {
      if (key !== this.frameKey || !this.current) return;
      switch (event.kind) {
        case 'ready':
          clearTimeout(this.widgetTimer);
          this.installed = true;
          if (offset) widget.seek(offset);
          if (paused) {
            this.widgetPaused=true;
            this.playback='paused';
            this.busy=false;
            widget.volume(0);
            widget.pause();
            break;
          }
          this.widgetLevel(true);
          widget.play();
          this.widgetTimer = window.setTimeout(() => {
            if (key === this.frameKey && this.widget === widget) this.busy = false;
          }, 4500);
          break;
        case 'getDuration':
          if (!event.ms) break;
          const expected=this.playingSource?.durationMs ?? this.current.cloud?.durationMs;
          if (expected && event.ms+1500<expected && event.ms<=60000) {
            fail('SoundCloud предоставил только фрагмент.');break;
          }
          if(this.pinned(this.current.cloud)) {this.overrideDuration=event.ms;break;}
          this.current.durationMs = event.ms;
          if (this.current.cloud && !this.current.cloud.durationMs) this.current.cloud.durationMs=event.ms;
          break;
        case 'getCurrentSound':
          if (this.current.cloud && event.id===id) {
            if (event.waveform) void this.readWaveform(event.waveform);
            if (!this.playingSource) {
              if (event.credits) this.current.cloud.credits=event.credits;
              if (event.albumTitle) this.current.cloud.albumTitle=event.albumTitle;
            }
          }
          break;
        case 'play':
          if (this.widgetPaused) {widget.volume(0);widget.pause();break;}
          this.resuming=false;
          clearTimeout(this.widgetTimer);
          this.busy = false;
          if(!this.playing)this.meter?.seek(this.position);
          this.playback = 'playing';
          this.recordPlay(this.current.id,offset);
          if (!started && this.current.cloud && !this.playingSource) this.autoSave(this.current.cloud);
          started=true;
          if (waitingForClock && this.position===0) {
            this.widgetTimer=window.setTimeout(()=>{
              if (key===this.frameKey && waitingForClock && this.playing && this.position===0 && this.widget===widget) widget.position();
            },7500);
          }
          break;
        case 'getPosition':
          if (!waitingForClock || !this.playing || this.widgetPaused || this.position>0) break;
          waitingForClock=false;
          if (event.ms>0) {this.position=event.ms;this.listened(event.ms);break;}
          if (retried) {fail('SoundCloud не начал воспроизведение. Нажмите Play, чтобы повторить.');break;}
          this.closeWidget();
          this.busy=true;
          this.startWidget(id,true,0,false,accountError);
          break;
        case 'pause':
          if (this.resuming) break;
          waitingForClock=false;
          clearTimeout(this.widgetTimer);
          this.busy = false;
          if (this.playing) this.playback = 'paused';
          break;
        case 'playProgress':
          if (this.widgetPaused) break;
          if (waitingForClock && event.ms>0) {
            waitingForClock=false;
            if (this.playing) clearTimeout(this.widgetTimer);
          }
          this.position=event.ms;
          if(this.playing)this.listened(event.ms);
          this.widgetLevel();
          break;
        case 'seek':
          if (this.widgetPaused) break;
          if (Math.abs(event.ms - this.position) > 1000) this.seekVersion++;
          this.position = event.ms;
          this.listening?.progress.seek(event.ms);
          this.meter?.seek(event.ms);
          this.widgetLevel();
          break;
        case 'error': fail('SoundCloud не смог включить трек. Повторите попытку или выберите свой файл.'); break;
        case 'finish':
          if (this.widgetPaused) break;
          this.busy = false;
          this.releaseWidget(true);
          this.finish();
          break;
      }
    });
  }

  private async recover(message:string,offset:number,paused:boolean) {
    const song=this.current;
    if (!song?.cloud) return;
    const track=song.cloud, sources=this.sources;
    const failed=this.playingSource ?? track;
    sources.tried.add(failed.url);
    const key=++this.frameKey;
    this.releaseWidget();
    this.resetWaveform();
    this.overlap=this.flowTicket=undefined;
    this.playback='idle';
    this.installed=false;
    this.busy=this.recovering=true;
    this.position=offset;
    this.meter?.seek(offset);
    const stop=this.send({type:'stop'});
    const original=this.original;
    this.original=undefined;
    const pinned=this.pinned(track);
    const next=pinned || !this.autoSwitch || track.fromLikes || this.offline.has(song.id) ? undefined :
      original ?? await sources.next({...track,durationMs:track.durationMs || song.durationMs},[...this.savedSources(),...knownCopies(track)]).catch(()=>undefined);
    await stop;
    if (key!==this.frameKey) return;
    this.recovering=false;
    this.playingSource=pinned;
    if (!next || !this.autoSwitch) {
      sources.cancel();
      this.busy=false;
      this.failedPage=pinned?.url ?? track.url;
      this.error=pinned ? `${sourceName(pinned)}: ${message} Смените источник звука в меню трека.` :
        message.startsWith(sourceName(failed)) ? message : `${sourceName(failed)}: ${message}`;
      return;
    }
    this.error=this.failedPage='';
    this.startSource(next,offset,paused);
  }

  private async stream(url: string, offset: number, paused: boolean, fallbackId?:string,transition?:Transition,prepared?:number) {
    const key = this.frameKey;
    if (!transition) await this.send({ type: 'stop' });
    else await this.native;
    if (key !== this.frameKey) return;
    try {
      const alternate=this.current?.cloud && !this.offline.has(this.current.id) ? archiveRequest(this.current.cloud,this.playingSource) : undefined;
      const ticket = prepared ?? await loadAudio(url, offset,alternate).catch(error=>{
        if (!transition || !offset || key!==this.frameKey) throw error;
        if (this.overlap) this.overlap={...this.overlap,cue:0};
        return loadAudio(url,0,alternate);
      });
      if (key === this.frameKey) await this.send({ type: 'start', ticket, paused,transition });
    } catch (error) {
      if (key !== this.frameKey) return;
      if (transition) {
        this.overlap=undefined;
        await this.send({type:'stop'});
        if (key!==this.frameKey) return;
      }
      if (fallbackId && this.current) {
        this.sources.tried.add(url);
        this.preparedCopies.delete(this.current.id);
        this.copyMisses.set(this.current.id,true);
        this.playingSource=undefined;
        this.startWidget(fallbackId,false,offset,paused);
        return;
      }
      void this.recover(String(error),offset,paused);
    }
  }

  toggle() {
    this.transportRevision++;
    this.cancelResolve();
    if (!this.current) {
      if (this.queue.length) this.play(this.songById(this.queue[0])!);
      return;
    }
    if (this.busy) {
      this.sources.cancel();
      this.recovering=false;
      this.playingSource=undefined;
      this.frameKey++;
      this.overlap=undefined;
      this.releaseWidget();
      this.resetWaveform();
      this.busy = this.installed = false;
      this.playback = 'idle';
      this.position = 0;
      void this.send({ type: 'stop' });
    } else if(this.deferredSource && this.current.cloud) {
      this.deferredSource=false;
      this.busy=true;
      this.playback='idle';
      this.openRecording(this.current,this.position);
    } else if (!this.installed) this.play(this.current, 'repeat');
    else if (this.service) {
      this.service.command?.(this.playing ? 'pause' : 'play');
      if (this.playing) this.playback='paused';
    } else if (this.widget) {
      if (this.playing || this.resuming) {
        this.widgetPaused=true;
        this.resuming=false;
        this.playback='paused';
        this.widget.volume(0);
        this.widget.pause();
      } else {
        this.widgetPaused=false;
        this.resuming=true;
        this.widgetLevel(true);
        this.widget.play();
      }
    } else void this.send({ type: 'toggle' });
  }

  private finish() {
    this.endListening();
    this.sources.cancel();
    this.installed = false;
    this.playback = 'idle';
    this.position = 0;
    if (this.repeat && this.current) this.play(this.current, 'repeat');
    else if (this.upcoming.length) this.skip(1);
  }

  skipTarget(direction: -1 | 1): Song | undefined {
    const length = this.queue.length;
    if (!length) return;
    const previous = this.order.past.at(-1);
    const song = direction<0 ? (previous ? this.songById(previous) : undefined) : this.upcoming[0];
    if (song) return song;
    const id=adjacentId(this.playbackOrder,this.currentIndex,direction);
    return id ? this.songById(id) : undefined;
  }

  skip(direction: -1 | 1) {
    const song=this.skipTarget(direction);
    if(song && direction===1 && song.id!==this.current?.id && this.playing && !this.busy)this.endListening(true);
    if (song) this.play(song,direction<0 ? 'back' : 'advance');
  }

  seek(value: number) {
    if (!this.duration || this.busy || (!this.installed && !this.deferredSource) || !Number.isFinite(value)) return;
    this.rhythm=undefined;
    this.flowTicket=undefined;
    this.overlap=undefined;
    this.seekVersion++;
    this.position = Math.min(this.duration, Math.max(0, Math.round(value)));
    this.listening?.progress.seek(this.position);
    this.meter?.seek(this.position);
    if(this.deferredSource) return;
    if (this.service) this.service.command?.('seek',this.position);
    else if (this.widget) {
      this.widget.seek(this.position);
      this.widgetLevel();
    }
    else if (this.current?.cloud) {
      const paused = this.paused;
      this.cancelWaveform();
      this.frameKey++;
      this.busy = true;
      this.installed = false;
      if (!paused) this.playback = 'idle';
      const url=this.audioId ?? this.current.id;
      void this.stream(url, this.position, paused);
    } else void this.send({ type: 'seek', value: this.position });
  }

  setVolume(amount: number) {
    if (!Number.isFinite(amount)) return;
    const value=Math.min(100, Math.max(0, Math.round(amount)));
    if (value===this.volume) return;
    this.volumeChanged=true;
    this.volume=value;
    if (this.volume > 0) this.resumeVolume = this.volume;
    void updateListening({volume:value}).catch(()=>{});
    if (this.volumeFrame !== undefined) return;
    this.volumeFrame = requestAnimationFrame(() => {
      this.volumeFrame = undefined;
      this.service?.command?.('volume',this.volume);
      this.widgetLevel(true);
      void this.send({ type: 'volume', value: this.volume });
    });
  }

  mute() { this.setVolume(this.volume ? 0 : this.resumeVolume); }

  like(id: string) {
    if (id===this.removingLocal) return;
    const song = this.songById(id);
    const liked = !this.liked.has(id);
    const previous=this.likedAt.get(id);
    if (liked) {this.likedAt.set(id,Date.now()*1000);this.liked.add(id);}
    else {this.likedAt.delete(id);this.liked.delete(id);}
    const track = song?.cloud;
    if (track) this.remember(track);
    else if (song?.local===undefined) return;
    if (this.restoring) this.changed.add(id);
    const learn=this.discoverySettings.learning, epoch=this.discoverySettings.epoch;
    this.favoriteWrites = this.favoriteWrites.then(async()=>{
      if (track) await setFavorite(track,liked);
      else await importFavorite(id.slice(6),liked);
      if(song && learn && epoch===this.discoverySettings.epoch)this.discoverySettings.react(song,'',liked?'like':'unlike');
      if (this.queueSource?.kind==='favorites' && this.liked.has(id)===liked && (!liked || !track || this.canPlay(track))) {
        this.changeOrder(q=>updateFavorite(q,this.current?.id,id,liked,this.weight()));
      }
    }).catch(error => {
      if (this.liked.has(id)===liked) {
        if (liked) {this.likedAt.delete(id);this.liked.delete(id);}
        else {this.likedAt.set(id,previous??0);this.liked.add(id);}
      }
      this.error = String(error);
    });
    if (liked && track) this.autoSave(track, this.current?.id===id ? this.playingSource : undefined);
  }
  next(id: string) {
    if (id === this.current?.id) return;
    const song = this.songById(id);
    if (!song || (song.cloud && !this.canPlay(song.cloud))) return;
    if (song.cloud) this.remember(song.cloud);
    this.repeat = false;
    this.changeOrder(q=>playNext(q,this.current?.id,id));
  }
}
