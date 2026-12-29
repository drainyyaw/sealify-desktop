import { invoke } from '@tauri-apps/api/core';
import { artistDiscography, artistFeed, artistKey, findArtists, recordings, releaseName, releaseType, sameArtist,
  type Artist, type Credit, type Feed, type Listing, type Recordings, type Release } from './Artists';
import { native, normalize, playableSource, services, uniqueTracks, type Service } from './Catalog';
import { queuePlayer } from './ServicePlayers';
import { MemoryCache } from './MemoryCache';
import type { CloudTrack } from './SoundCloud';
import { artistSounds } from './ArtistSounds';
import { soundCloudReleases, soundCloudRows, type SoundCloudAlbum } from './SoundCloudAlbums';
import { soundCloudSet, type SetIndex } from './SoundCloudSet';
import { emptyFilters } from './TrackFilters';
import { chartSources,type Charts,type ChartSource,type TopTrack } from './Popularity';
import { findAlternatives, findSongUpload, releaseMatch } from './ReleaseSources';
import { addCopy, checkedArchive, editionRows, loadEdition, marked, type AlbumTab, type Copies, type Edition, type Source, type TabInfo } from './Editions';
import { albumCredits, appendAlbums, cardRelease, deezerDiscography, mergeReleases, openAlbum, yandexDiscography, type AlbumCard, type ArtistAlbums, type ArtistChoice, type DiscSource } from './AlbumSearch';
import { artistCandidates, loadOtherSongs, matchArtist, otherArtistTracks, type Candidates, type Directory, type Sample } from './ArtistMatch';

type Tab = 'Обзор' | 'Треки' | 'Альбомы и EP' | 'Синглы' | 'Участие';
const details = new MemoryCache<Credit[]>(200, 600_000);
const topCache=new MemoryCache<TopTrack[]>(72,300_000);
const pendingTop=new Map<string,Promise<TopTrack[]>>();

function artistTop(source:ChartSource,id:string){
  const key=`${source}:${id}`;
  const cached=topCache.get(key);
  if(cached)return Promise.resolve(cached);
  const pending=pendingTop.get(key);
  if(pending)return pending;
  const query=source==='soundcloud' ? invoke<TopTrack[]>('soundcloud_top',{handle:id}) : invoke<TopTrack[]>('artist_top',{source,id});
  const request=query.then(rows=>{
    if(!Array.isArray(rows))throw new Error('Нет данных');
    topCache.set(key,rows);
    return rows;
  }).finally(()=>pendingTop.delete(key));
  pendingTop.set(key,request);
  return request;
}

export class ArtistProfile {
  readonly artist: Artist;
  private readonly seed: CloudTrack[];
  private readonly localCredits:Sample[];
  private readonly offline:ReadonlySet<string>;
  private readonly autoArchive:()=>boolean;
  private readonly preferred:()=>Service;
  name = $state('');
  genre = $state('');
  avatar = $state('');
  tab = $state<Tab>('Обзор');
  trackFilters=$state(emptyFilters());
  albumFilters=$state(emptyFilters());
  get filter(){return this.trackFilters.query;}
  set filter(value:string){this.trackFilters.query=value;}
  get onlyPlayable(){return this.trackFilters.availability==='playable';}
  set onlyPlayable(value:boolean){this.trackFilters.availability=value?'playable':'';}
  albumId = $state('');
  albumQuery = $state('');
  albumScroll = 0;
  loadingDisc = $state(false);
  loadingFeed = $state(false);
  loadingAlbum = $state(false);
  more = $state(false);
  limited = $state(false);
  discError = $state(false);
  feedError = $state(false);
  albumError = $state(false);
  loadingBatch = $state(false);
  batchError = $state(false);
  private attempted = $state.raw(new Set<string>());
  private page = 0;
  private albums = $state.raw<Release[]>([]);
  private yandexAlbums = $state.raw<AlbumCard[]>([]);
  private deezerAlbums = $state.raw<AlbumCard[]>([]);
  private deezerId=$state<string>();
  private deezerNext=$state<number>();
  private soundAlbums=$state.raw<SoundCloudAlbum[]>([]);
  private hydratedSet=$state.raw<SoundCloudAlbum>();
  private loadedSets=new MemoryCache<SoundCloudAlbum>(12,180_000);
  private soundHandle=$state('');
  loadingSets=$state(false);
  setsLimited=$state(false);
  setsError=$state(false);
  loadingSet=$state(false);
  setError=$state(false);
  discSource=$state<DiscSource|'all'>('all');
  private nextPage=$state<number>();
  moreAlbums=$derived(this.nextPage!==undefined || this.deezerNext!==undefined);
  moreError=$state(false);
  private choices=$state.raw<Candidates>({});
  private selected=$state<Partial<Record<Directory,string>>>({});
  private readonly chartIds=$derived({...this.selected,deezer:this.deezerId,soundcloud:this.soundHandle});
  private charts=$state.raw<Partial<Record<ChartSource,{id:string;rows?:TopTrack[];failed?:boolean}>>>({});
  readonly popular=$derived.by(()=>{
    const rows:Charts={};
    const failed:ChartSource[]=[];
    let loading=this.loadingDisc||this.matching||this.loadingSounds||this.loadingFeed;
    for(const source of chartSources){
      const id=this.chartIds[source];
      if(!id)continue;
      const chart=this.charts[source];
      if(chart?.id!==id)loading=true;
      else if(chart.failed)failed.push(source);
      else if(chart.rows)rows[source]=chart.rows;
      else loading=true;
    }
    return {rows,loading,failed};
  });
  loadPopularity(retry=false){
    for(const source of chartSources){
      const id=this.chartIds[source];
      const old=this.charts[source];
      if(!id || old?.id===id && !(retry&&old.failed))continue;
      this.charts={...this.charts,[source]:{id}};
      const finish=(rows?:TopTrack[])=>{
        if(!this.lifetime.signal.aborted && this.charts[source]?.id===id)
          this.charts={...this.charts,[source]:{id,rows,failed:!rows}};
      };
      void artistTop(source,id).then(finish,()=>finish());
    }
  }
  private moreSongs=$state.raw<Candidates>({});
  private requestedOthers=false;
  loadingOthers=$state(false);
  private ambiguousYandex=$state(false);
  matching=$state(false);
  private opened = $state.raw<Release>();
  private original = $state.raw<Edition>();
  standalone=false;
  private direct = $state.raw<CloudTrack[]>([]);
  private collection = $state.raw<Release>();
  private extra = $state.raw<Record<string,Credit[]>>({});
  private readonly lifetime = new AbortController();
  private account=$state.raw<Feed|string>();
  private sounds = $state.raw<CloudTrack[]>([]);
  private alternatives = $state.raw(new Map<string,CloudTrack>());
  private discovery?:AbortController;
  private editionJob?:AbortController;
  private preparingArchive?:AbortSignal;
  source=$state<AlbumTab>('all');
  private editions=$state.raw<Partial<Record<Source,Edition>>>({});
  private copies=$state.raw<Copies>(new Map());
  private requests=$state<Partial<Record<Source,'loading'|'ready'|'empty'|'error'>>>({});
  private lookup?:Promise<void>;
  checking = $state(false);
  checkingId = $state('');
  loadingSounds = $state(false);
  soundsError = $state(false);

  constructor(artist:Artist, tracks:CloudTrack[], offline:ReadonlySet<string>, autoArchive:()=>boolean, preferred:()=>Service, localCredits:Sample[]=[]) {
    this.localCredits=localCredits;
    this.offline=offline;
    this.autoArchive=autoArchive;
    this.preferred=preferred;
    this.artist = artist;
    this.name = artist.name;
    this.genre = artist.genre ?? '';
    this.seed = artist.namesake && !artist.origin ? [] : tracks.filter(track =>
      !track.fromLikes && playableSource(track) && sameArtist(artist,track));
  }

  releases = $derived.by(() => {
    const items = mergeReleases(this.albums,[...this.yandexAlbums,...this.deezerAlbums],this.ambiguousYandex,this.soundAlbums)
      .map(item=>this.extra[item.id] ? {...item,tracks:this.extra[item.id]} : item);
    if (this.opened) {
      const opened=this.opened;
      const index=items.findIndex(item=>item.id===opened.id || item.yandex?.page===opened.id ||
        item.soundcloud?.page===opened.id || item.deezer?.page===opened.id);
      if (index<0) items.push(opened);
      else {
        const item=items[index];
        items[index]={...opened,soundcloud:item.soundcloud ?? opened.soundcloud,
          yandex:item.yandex ?? (item.card?.provider==='yandex' ? item.card : opened.yandex),
          deezer:item.deezer ?? (item.card?.provider==='deezer' ? item.card : opened.deezer)};
      }
    }
    if (this.collection && !items.some(item=>!item.guest && normalize(releaseName(item))===normalize(releaseName(this.collection!)) &&
        item.count===this.collection!.count && item.tracks.length===item.count &&
        item.tracks.every(credit=>releaseMatch(credit,releaseName(item),this.direct)))) items.unshift(this.collection);
    return items;
  });
  own = $derived(this.releases.filter(r=>!r.guest && !r.unconfirmed));
  groups = $derived({
    'Альбомы и EP': this.own.filter(r=>releaseType(r)!=='Сингл'),
    'Синглы': this.own.filter(r=>releaseType(r)==='Сингл'),
    'Участие': this.releases.filter(r=>r.guest),
    'Другие издания': this.releases.filter(r=>r.unconfirmed),
  });
  incomplete = $derived(this.own.filter(item=>item.tracks.length<item.count && /^\d+$/.test(item.id) && !this.attempted.has(item.id)));
  private nativeTracks = $derived.by(()=>[...this.direct,...this.seed.filter(native)]);
  private widgetTracks = $derived.by(()=>uniqueTracks([...this.sounds,...this.seed.filter(t=>t.access==='widget')]));
  private resolved = $derived.by(()=>{
    const found = new Map(this.alternatives);
    if (this.widgetTracks.length) for (const release of this.releases) {
      for (const credit of release.tracks) {
        const track=releaseMatch(credit,releaseName(release),this.widgetTracks);
        if (track && !found.has(credit.id)) found.set(credit.id,track);
      }
    }
    return found;
  });
  library = $derived.by(() => recordings([...this.nativeTracks,...this.widgetTracks],this.releases,this.resolved));
  album = $derived(this.releases.find(item=>item.id===this.albumId));
  private combined = $derived.by(():Listing[] => {
    if (this.album) return (this.library.byRelease.get(this.album.id) ?? []).map((row,i)=>{
      const original=this.original?.tracks[i];
      if (original && queuePlayer(original)) return {...row,track:original};
      const backup=this.backup(row.credit);
      if (backup && this.offline.has(backup.url)) return {...row,track:backup};
      const copies=this.copies.get(row.credit.id);
      if (!row.track) {
        const file=copies?.find(native);
        if (file) return {...row,track:file};
        return backup && this.autoArchive() ? {...row,track:backup} : row;
      }
      if (row.track.catalog) return row;
      return {...row,track:{...row.track,albumTitle:row.track.albumTitle || releaseName(this.album!),
        credits:row.track.credits || row.credit.artist,copies}};
    });
    if (this.tab!=='Треки') return this.library.all.filter(row=>row.track);
    return this.library.all;
  });
  private soundRows=$derived.by(()=>{
    if (!this.album) return [];
    if (this.album.soundcloud) {
      const set=this.hydratedSet?.page===this.album.soundcloud.page ? this.hydratedSet : this.album.soundcloud;
      return soundCloudRows(this.album,set,this.widgetTracks,this.nativeTracks);
    }
    const title=releaseName(this.album);
    const pool=uniqueTracks(this.nativeTracks.filter(t=>!t.catalog));
    return this.combined.flatMap(row=>{
      if (row.track && !row.track.catalog) return [row];
      const track=releaseMatch(row.credit,title,pool) ?? releaseMatch(row.credit,title,this.widgetTracks);
      return track ? [{...row,track:{...track,copies:this.copies.get(row.credit.id)}}] : [];
    });
  });
  private get remote():Source|undefined {
    if (this.source==='apple' && (this.album?.card || this.soundOnly)) return 'apple';
    if (this.source==='deezer' || this.source==='audiomack' || this.source==='archive' || this.source==='yandex' || this.source==='ytmusic') return this.source;
  }
  private allEdition=$derived.by(()=>{
    if (!this.album || this.original) return this.original;
    const sources=['yandex','deezer','ytmusic'] as const;
    const preferred=this.preferred();
    let best:Edition|undefined;
    let available=this.combined.filter(row=>row.track).length;
    for (const source of sources) {
      const edition=this.editions[source];
      if (!edition || edition.tracks.length<this.combined.length) continue;
      const count=edition.tracks.filter(queuePlayer).length;
      if (count>available || count===available && count>0 && source===preferred) {
        best=edition;
        available=count;
      }
    }
    return best;
  });
  private soundOnly=$derived(!!this.album && this.album.soundcloud?.page===this.album.id);
  showingSet=$derived.by(()=>!!this.album?.soundcloud && (this.source==='soundcloud' || this.source==='all' &&
    (this.soundOnly || this.albumError || this.preferred()==='soundcloud' || this.preferred()==='all' && !!this.artist.handle)));
  selectedEdition=$derived(this.showingSet ? undefined : this.source==='all' ? this.allEdition : this.remote ? this.editions[this.remote] : undefined);
  tabLoading=$derived(this.showingSet ? this.loadingSet : this.source==='all' ? this.loadingAlbum || this.requests.yandex==='loading' : this.remote ? this.requests[this.remote]==='loading' :
    this.source==='soundcloud' && (this.loadingFeed || this.loadingSounds));
  tabError=$derived(this.remote ? this.requests[this.remote]==='error' : this.source==='soundcloud' && (this.soundsError || this.feedError));
  entries=$derived.by(():Listing[]=>{
    if (this.source==='search') return [];
    if (this.showingSet) return this.soundRows;
    if (!this.album || this.source==='all' && (!this.allEdition || this.original)) return this.combined;
    if (this.source==='soundcloud') return this.soundRows;
    const edition=this.selectedEdition;
    if (this.remote==='apple' && !edition) return [];
    const rows=editionRows(edition?.provider ?? this.source,this.combined,this.copies,edition);
    if (!edition || edition.provider==='archive') return rows;
    return rows.map((row,i)=>{
      if (row.track && (this.offline.has(row.track.url) || !this.original && edition.provider!==this.preferred())) return row;
      const track=edition.tracks[i];
      return track && queuePlayer(track) ? {...row,track} : row;
    });
  });
  editionArt=$derived.by(()=>{
    if (this.showingSet) return this.album?.soundcloud?.artwork;
    if (this.source==='apple' && !this.album?.card) return this.album?.artwork;
    if (this.selectedEdition?.artwork) return this.selectedEdition.artwork;
    if (this.source!=='all') {
      const track=this.entries[0]?.track;
      return track?.editionFile?.artwork ?? track?.artwork;
    }
  });
  tabs=$derived.by(():TabInfo[]=>{
    const album=this.album;
    if (!album) return [];
    const tabs:TabInfo[]=[{source:'all',count:this.allEdition?.tracks.length ?? (this.combined.length || album.soundcloud?.total)},{source:'search'}];
    const catalog=/^\d+$/.test(album.id) || !!album.card || !!album.soundcloud;
    if (catalog && !album.guest) {
      for (const source of ['yandex','ytmusic','deezer'] as const) tabs.push({source,count:this.editions[source]?.tracks.length});
    }
    if (catalog) tabs.push({source:'apple',count:album.card || this.soundOnly ? this.editions.apple?.tracks.length : album.tracks.length});
    if (catalog || this.soundRows.length || this.account || this.feedError || this.loadingFeed || this.source==='soundcloud') {
      tabs.push({source:'soundcloud',count:this.soundRows.length || undefined});
    }
    if (catalog && !album.guest) {
      tabs.push({source:'audiomack',count:this.editions.audiomack?.tracks.length});
      if (album.tracks.length===album.count && album.tracks.length) tabs.push({source:'archive',count:this.editions.archive?.tracks.length});
    }
    const bySource=new Map<Service,Set<string>>();
    for (const {credit,track} of this.combined) {
      for (const item of [track,...(this.copies.get(credit.id) ?? [])]) {
        const service=item?.catalog?.provider;
        if (!service || service==='apple') continue;
        if (!bySource.has(service)) bySource.set(service,new Set());
        bySource.get(service)!.add(credit.id);
      }
    }
    for (const [source,ids] of bySource) {
      const tab=tabs.find(t=>t.source===source);
      if (tab) tab.count ??= ids.size;
      else tabs.push({source,count:ids.size});
    }
    return tabs;
  });
  backup(credit:Credit):CloudTrack|undefined {
    const page=credit.page;
    if (!page || !this.album || this.album.card || credit.editionOnly) return;
    const copies=this.copies.get(credit.id)?.filter(marked) ?? [];
    if (!copies.length && !this.offline.has(page)) return;
    return {url:page,title:credit.title,artist:this.name,credits:credit.artist,artwork:this.album.artwork,
      albumTitle:releaseName(this.album),durationMs:credit.durationMs,catalog:{provider:'apple',downloadable:false},copies};
  }
  playable = $derived(uniqueTracks(this.entries.flatMap(row=>row.track ?? [])));
  otherTracks=$derived.by(()=>{
    if (this.tab!=='Треки' || this.albumId || this.loadingDisc || this.matching) return [];
    return otherArtistTracks({...this.choices,...this.moreSongs},this.selected,this.library.all,'');
  });
  get queueSource() {
    return this.album ? {kind:'album' as const,key:`${this.album.id}:${this.source}`,title:releaseName(this.album)} :
      {kind:'artist' as const,key:artistKey(this.artist),title:this.name};
  }
  collectionFor(track:CloudTrack) {
    const group=this.otherTracks.find(group=>group.tracks.includes(track));
    return group ? {tracks:group.tracks,source:{kind:'artist' as const,key:group.key,title:`${group.name} · ${services[group.source]}`}} :
      {tracks:this.playable,source:this.queueSource};
  }
  warm = $derived.by(()=>{
    if (this.tabLoading && !this.entries.length) return this.combined.flatMap(row=>row.track ?? []).slice(0,8);
    return this.tab==='Обзор' || this.tab==='Треки' || this.album ? this.playable.slice(0,8) : [];
  });
  busy = $derived(this.loadingDisc || this.matching || this.loadingFeed || this.loadingAlbum || this.loadingSets || this.loadingSet || this.loadingBatch || this.loadingSounds || this.checking);
  resolving = $derived(this.loadingAlbum || this.loadingFeed || this.loadingSounds || this.checking);

  load() {
    if (this.artist.handle) void this.loadSoundAlbums(this.artist.handle);
    if ((!this.artist.namesake || this.artist.origin) && !this.page) this.lookup=this.loadFeed();
    void this.loadDisc();
  }

  closeRelease() {
    this.albumFilters=emptyFilters();
    this.editionJob?.abort();
    this.editionJob=undefined;
    this.source='all';
    this.opened=undefined;
    this.original=undefined;
    this.hydratedSet=undefined;
    this.loadingSet=this.setError=false;
    this.requests={};
    this.editions={};
    this.copies=new Map();
    this.discovery?.abort();
    this.discovery=undefined;
    this.checking=false;
    this.checkingId='';
    this.albumId='';
    this.loadingAlbum=false;
  }

  dispose() {
    this.lifetime.abort();
    this.editionJob?.abort();
    this.discovery?.abort();
  }

  private async loadSounds(account:Feed|string, refresh=false) {
    if (this.lifetime.signal.aborted || (typeof account!=='string' && !account.userId)) return;
    this.loadingSounds=true;
    this.soundsError=false;
    try {
      const tracks=await artistSounds(account,this.lifetime.signal,refresh);
      if (this.lifetime.signal.aborted) return;
      this.sounds=tracks;
      if (typeof account==='string') {
        this.feedError=!tracks.length;
        this.avatar=tracks[0]?.artistAvatar ?? this.avatar;
        if (tracks.length && this.name.startsWith('@')) this.name=tracks[0].artist;
      }
    }
    catch { this.soundsError=true; }
    finally { this.loadingSounds=false; }
  }

  async loadSoundAlbums(handle=this.soundHandle,refresh=false) {
    if (!handle || this.loadingSets || this.standalone || this.lifetime.signal.aborted) return;
    this.loadingSets=true;
    this.soundHandle=handle;
    this.setsError=false;
    try {
      const data=await soundCloudReleases(handle,refresh);
      if (this.lifetime.signal.aborted) return;
      if (typeof this.account==='object' && this.account.userId && this.account.userId!==data.userId) return;
      this.soundAlbums=data.releases;
      this.setsLimited=data.limited;
      if (this.name.startsWith('@')) {this.name=data.artist;void this.loadDisc();}
      if (this.showingSet) void this.loadSet();
    } catch {this.setsError=true;}
    finally {this.loadingSets=false;}
  }

  async loadSet(refresh=false) {
    let album=this.album?.soundcloud;
    const signal=this.editionJob?.signal;
    if (!album || !signal || signal.aborted || this.loadingSet) return;
    this.setError=false;
    const cached=!refresh && this.loadedSets.get(album.page);
    if (cached) {this.hydratedSet=cached;return;}
    const known=this.soundRows.flatMap(row=>row.track ?? []);
    if (!refresh && album.ids.length && known.length===album.total) return;
    this.loadingSet=true;
    try {
      if (!album.ids.length) {
        const index=await invoke<SetIndex>('soundcloud_set_index',{url:album.page});
        if (signal.aborted) return;
        album={...album,...index};
        this.hydratedSet=album;
      }
      const data=await soundCloudSet(album.page,signal,()=>{},{...album,tracks:[...album.tracks,...known]});
      if (signal.aborted) return;
      const restricted=new Set(album.restricted);
      for (const issue of data.issues) {
        const id=album.ids[issue.position-1];
        if (id && issue.reason==='restricted') restricted.add(id);
      }
      const hydrated={...album,tracks:data.tracks,restricted:[...restricted]};
      this.hydratedSet=hydrated;
      this.setError=data.issues.some(issue=>issue.reason!=='restricted');
      if (!this.setError) this.loadedSets.set(album.page,hydrated);
    } catch {if (!signal.aborted) this.setError=true;}
    finally {if (!signal.aborted) this.loadingSet=false;}
  }

  private async appleReleases(artist:ArtistChoice) {
    const data=await artistDiscography(artist.id);
    if (this.lifetime.signal.aborted) return;
    if (this.selected.apple!==artist.id) {
      this.attempted=new Set();
      this.batchError=false;
    }
    this.selected.apple=artist.id;
    this.genre=artist.genre ?? '';
    this.albums=data.releases;
    this.extra=Object.fromEntries(this.albums.flatMap(item=>{
      const rows=details.get(item.id);
      return rows && rows.length>item.tracks.length ? [[item.id,rows]] : [];
    }));
    this.limited=data.limited;
  }

  private async yandexPages(first:ArtistAlbums) {
    if (this.lifetime.signal.aborted || !first.id) return;
    if (this.selected.yandex!==first.id) this.yandexAlbums=[];
    this.selected.yandex=first.id;
    this.moreError=false;
    let data=first;
    for (let i=0; i<3 && !this.lifetime.signal.aborted; i++) {
      this.yandexAlbums=appendAlbums(this.yandexAlbums,data.releases);
      this.nextPage=data.next;
      if (this.album?.yandex && !this.loadingAlbum) this.fillAlbum();
      if (this.nextPage===undefined || i===2) break;
      try {data=await yandexDiscography(this.name,first.id,this.nextPage);}
      catch {this.moreError=true;break;}
    }
  }

  async loadMoreAlbums() {
    if (this.loadingDisc || this.matching || !this.moreAlbums) return;
    this.loadingDisc=true;
    this.moreError=false;
    try {
      const results=await Promise.allSettled([
        this.selected.yandex && this.nextPage!==undefined && yandexDiscography(this.name,this.selected.yandex,this.nextPage).then(data=>this.yandexPages(data)),
        this.deezerNext!==undefined && this.loadDeezer(this.deezerNext),
      ]);
      this.moreError ||= results.some(r=>r.status==='rejected');
    }
    finally {this.loadingDisc=false;}
  }

  private async loadDeezer(page=0) {
    if (!page && this.deezerId || this.artist.namesake && !this.artist.origin) return;
    const data=await deezerDiscography(this.name,this.deezerId,page);
    if (!data.id || this.lifetime.signal.aborted) return;
    this.deezerId=data.id;
    this.deezerNext=data.next;
    this.deezerAlbums=appendAlbums(this.deezerAlbums,data.releases);
  }

  private knownSongs(source:Directory):Sample[] {
    const other=source==='apple' ? 'yandex' : 'apple';
    const matched=this.choices[other]?.find(c=>c.id===this.selected[other]);
    const known:Sample[]=[...this.direct,...this.sounds,...this.seed,...this.localCredits,...(matched?.songs ?? [])];
    if (source==='yandex') for (const item of this.albums) if (!item.guest) known.push(...item.tracks);
    return known;
  }

  async loadOtherTracks() {
    if (this.requestedOthers || this.lifetime.signal.aborted || (!this.choices.apple && !this.choices.yandex)) return;
    this.requestedOthers=true;
    this.loadingOthers=true;
    try {
      await loadOtherSongs(this.choices,this.lifetime.signal,(source,rows)=>{
        const current=this.moreSongs[source] ?? this.choices[source] ?? [];
        this.moreSongs={...this.moreSongs,[source]:current.map(c=>rows.find(row=>row.id===c.id && row.songs.length) ?? c)};
      });
    } finally {this.loadingOthers=false;}
  }

  private async resolveNamesakes() {
    if (this.loadingDisc || this.matching || this.lifetime.signal.aborted || (!this.choices.apple && !this.choices.yandex)) return;
    this.matching=true;
    try {
      const tried=new Set<Directory>();
      for (const source of ['apple','yandex','apple'] as const) {
        const options=this.choices[source];
        if (!options?.length || this.selected[source] || tried.has(source) || this.lifetime.signal.aborted) continue;
        const choice=matchArtist(this.name,this.knownSongs(source),options,this.artist.origin);
        if (!choice) continue;
        tried.add(source);
        try {
          if (source==='apple') await this.appleReleases(choice);
          else await this.yandexPages(await yandexDiscography(this.name,choice.id));
        }
        catch {this.discError=true;}
      }
    } finally {this.matching=false;}
  }

  async loadDisc() {
    if (this.loadingDisc || this.matching || this.lifetime.signal.aborted || this.name.startsWith('@')) return;
    this.loadingDisc=true;
    this.discError=false;
    const signal=this.lifetime.signal;
    const yandex=async()=>{
      if (this.selected.yandex) return;
      const first=await yandexDiscography(this.name);
      if (signal.aborted) return;
      if (first.choices.length) {
        this.ambiguousYandex=true;
        const choices=await artistCandidates('yandex',first.choices,signal);
        if (!signal.aborted) this.choices={...this.choices,yandex:choices};
      } else if (!this.artist.namesake || this.artist.origin) await this.yandexPages(first);
    };
    const apple=async()=>{
      if (this.selected.apple) return;
      if (this.artist.id && !this.artist.handle) return this.appleReleases({...this.artist,id:this.artist.id});
      const candidates=(await findArtists(this.name)).flatMap(item=>item.id && normalize(item.name)===normalize(this.name) ? [{...item,id:item.id}] : []);
      if (!candidates.length || signal.aborted) return;
      if (candidates.length===1) return this.appleReleases(candidates[0]);
      const choices=await artistCandidates('apple',candidates,signal);
      if (!signal.aborted) this.choices={...this.choices,apple:choices};
    };
    const results=await Promise.allSettled([apple(),yandex(),this.loadDeezer()]);
    this.loadingDisc=false;
    if (signal.aborted) return;
    await this.resolveNamesakes();
    this.discError ||= !this.releases.length && results.some(r=>r.status==='rejected');
  }

  async loadFeed(refresh=false) {
    if (this.loadingFeed || this.loadingSounds) return;
    this.loadingFeed=true;
    this.feedError=false;
    try {
      const {origin,handle} = this.artist;
      if (origin?.startsWith('https://hearthis.at/') || origin?.startsWith('https://archive.org/')) {
        const data=await invoke<Recordings>('artist_recordings',{url:origin,page:this.page+1});
        const tracks=data.tracks.filter(track=>sameArtist(this.artist,track));
        const before=this.direct.length;
        this.direct=uniqueTracks([...this.direct,...tracks]);
        this.avatar=data.avatar ?? this.avatar;
        this.page++;
        this.more=data.more && this.page<100 && this.direct.length>before;
        if (data.collection && tracks.length) {
          this.collection={id:`archive:${origin.split('/')[4]}`,title:data.collection,date:'',artwork:tracks[0].artwork,
            guest:false,count:tracks.length,tracks:tracks.map((track,i)=>({...track,id:track.url,disc:1,number:i+1}))};
        }
        return;
      }
      const feed=await artistFeed(this.artist,refresh).catch(()=>undefined);
      if (this.lifetime.signal.aborted) return;
      if (feed) {
        if (!handle && feed.handle && !this.soundHandle) void this.loadSoundAlbums(feed.handle);
        this.avatar=feed.avatar ?? '';
        if (handle && this.name.startsWith('@')) this.name=feed.name;
        this.direct=feed.tracks;
        if (this.artist.name.startsWith('@')) void this.loadDisc();
        else void this.resolveNamesakes();
      }
      this.account=feed ?? handle;
      if (!this.account) { this.feedError=true; return; }
      this.loadingFeed=false;
      await this.loadSounds(this.account,refresh);
    } catch { this.feedError=true; }
    finally {
      this.loadingFeed=false;
      if (!this.standalone && this.artist.name.startsWith('@') && !this.name.startsWith('@') && !this.albums.length && !this.yandexAlbums.length) void this.loadDisc();
      else void this.resolveNamesakes();
    }
  }

  private async complete(items:Release[]) {
    const ids=items.map(item=>item.id);
    const received=await invoke<Record<string,Credit[]>>('release_tracks',{ids});
    const changes:Record<string,Credit[]>={};
    for (const item of items) {
      const rows=received[item.id];
      if (rows?.length && rows.length>=(this.extra[item.id]?.length ?? item.tracks.length)) {
        changes[item.id]=rows;
        details.set(item.id,rows);
      }
    }
    if (!Object.keys(changes).length) throw new Error('Каталог не вернул треклист.');
    this.extra={...this.extra,...changes};
    this.attempted=new Set([...this.attempted,...ids]);
  }

  async loadMore() {
    if (this.loadingBatch || !this.incomplete.length) return;
    this.loadingBatch=true;
    this.batchError=false;
    try { await this.complete(this.incomplete.slice(0,10)); }
    catch { this.batchError=true; }
    finally { this.loadingBatch=false; }
  }

  openSearchResult(card:AlbumCard) {
    this.standalone=true;
    return this.openRelease(cardRelease(card));
  }

  async openRelease(release:Release,source:DiscSource|'all'='all'):Promise<void> {
    this.closeRelease();
    this.albumId=release.id;
    this.albumQuery=`${this.name} ${releaseName(release)}`.slice(0,250);
    const controller=this.discovery=new AbortController();
    this.editionJob=new AbortController();
    this.albumError=false;
    if (release.id.startsWith('archive:') && !release.tracks.length) {
      this.loadingAlbum=true;
      await this.loadFeed();
      if (controller.signal.aborted || this.lifetime.signal.aborted) return;
      this.loadingAlbum=false;
      this.albumError=!this.collection?.tracks.length;
      return;
    }
    if (source==='soundcloud' && release.soundcloud || source==='apple' && /^\d+$/.test(release.id) ||
      (source==='yandex' || source==='deezer') && (release[source] || release.card?.provider===source)) this.source=source;
    if (release.soundcloud && release.id===release.soundcloud.page) {
      this.opened=release;
      if (this.remote) return this.fetchEdition(this.remote,false);
      return this.loadSet();
    }
    if (this.showingSet) void this.loadSet();
    if (release.card) {
      this.opened=release;
      this.requests[release.card.provider]='loading';
      this.loadingAlbum=true;
      try {
        const data=await openAlbum(release.card);
        if (controller.signal.aborted || this.lifetime.signal.aborted) return;
        this.original=data;
        this.opened={...release,tracks:albumCredits(data),count:data.tracks.length,artwork:data.artwork || release.artwork};
        this.editions={...this.editions,[data.provider]:data};
        this.requests[data.provider]='ready';
      } catch { if (!controller.signal.aborted) {
        this.albumError=true;
        this.requests[release.card.provider]='error';
        if (this.showingSet) void this.loadSet();
      } }
      finally { if (!controller.signal.aborted) this.loadingAlbum=false; }
      if (!controller.signal.aborted && this.remote && this.remote!==release.card.provider) await this.fetchEdition(this.remote,false);
      return;
    }
    if (!release.guest && release.tracks.length<release.count && /^\d+$/.test(release.id)) {
      this.loadingAlbum=true;
      try { await this.complete([release]); }
      catch { if (!controller.signal.aborted) this.albumError=true; }
      finally { if (!controller.signal.aborted) this.loadingAlbum=false; }
    }
    if (controller.signal.aborted || this.lifetime.signal.aborted) return;
    if (this.remote) void this.fetchEdition(this.remote,false);
    this.fillAlbum();
    if (!this.combined.every(row=>row.track)) await this.checkSources(undefined,controller);
  }

  private fillAlbum() {
    const album=this.album;
    if (!album || album.guest || album.card || !/^\d+$/.test(album.id)) return;
    if (this.combined.length===album.count && this.combined.every(row=>row.track)) return;
    if (album.yandex || this.combined.length<album.count || this.preferred()==='yandex') {
      void this.fetchEdition('yandex',false);
    }
  }

  async prepareArchive() {
    const signal=this.editionJob?.signal;
    const album=this.album;
    if (!signal || signal.aborted || !album || album.guest || this.requests.archive || !this.autoArchive() || this.preparingArchive===signal) return;
    this.preparingArchive=signal;
    const rows=this.combined;
    const data=await checkedArchive(this.name,album,rows,signal,this.editions).catch(()=>undefined);
    if (!data || signal.aborted || !this.autoArchive() || this.requests.archive) return;
    const copies=new Map(this.copies);
    data.tracks.forEach((copy,i)=>addCopy(copies,rows[i].credit,copy,rows[i].track));
    this.copies=copies;
  }

  async selectSource(source:AlbumTab, refresh=false) {
    const album=this.album;
    const signal=this.editionJob?.signal;
    if (!album || !signal || signal.aborted || !this.tabs.some(tab=>tab.source===source)) return;
    this.source=source;
    if (this.showingSet) return this.loadSet(refresh);
    if (source==='soundcloud' && (refresh || !this.lookup)) {
      this.lookup=this.loadFeed(refresh);
      return this.lookup;
    }
    const remote=this.remote;
    if (remote) return this.fetchEdition(remote,refresh);
  }

  private async fetchEdition(remote:Source,refresh:boolean) {
    const album=this.album;
    const signal=this.editionJob?.signal;
    if (!album || !signal || signal.aborted || this.requests[remote]==='loading' || (!refresh && this.requests[remote])) return;
    if (refresh && album.card?.provider===remote && !this.original) return this.openRelease(album);
    this.requests[remote]='loading';
    const rows=this.combined;
    try {
      if (remote==='archive') {
        const copies=new Map(this.copies);
        const originals=new Map(rows.map(row=>[row.credit.id,row.track]));
        const include=(credit:Credit,track:CloudTrack)=>{
          if (signal.aborted) return;
          addCopy(copies,credit,track,originals.get(credit.id));
          this.copies=new Map(copies);
        };
        const files=findAlternatives(this.name,releaseName(album),album.tracks,signal,include,'copies',['archive'],refresh);
        const archive=await checkedArchive(this.name,album,rows,signal,this.editions,refresh).catch(()=>undefined);
        if (signal.aborted) return;
        if (archive) {
          this.editions={...this.editions,archive};
          archive.tracks.forEach((file,i)=>addCopy(copies,rows[i].credit,file,rows[i].track));
          this.copies=new Map(copies);
        }
        await files;
        if (!signal.aborted) this.requests.archive=editionRows('archive',this.combined,copies).length ? 'ready' : 'empty';
      } else {
        const data=await loadEdition(remote,this.name,album,rows,signal,refresh);
        if (signal.aborted) return;
        if (data) this.editions={...this.editions,[remote]:data};
        this.requests[remote]=data ? 'ready' : 'empty';
      }
    } catch {if (!signal.aborted) this.requests[remote]='error';}
  }

  async checkSources(credit?:Credit, controller?:AbortController) {
    const album=this.album;
    if (!album || this.lifetime.signal.aborted) return;
    const manual=!controller;
    if (!controller) {
      this.discovery?.abort();
      controller=this.discovery=new AbortController();
    }
    const {signal}=controller;
    this.checking=true;
    this.checkingId=credit?.id ?? '';
    try {
      const missing=this.combined.filter(row=>!row.track && (!credit || credit.id===row.credit.id)).map(row=>row.credit);
      if (!missing.length) return;
      if (manual && (this.account || (this.feedError && !this.artist.origin?.match(/^https:\/\/(hearthis\.at|archive\.org)\//)))) {
        this.lookup=this.loadFeed(true);
      } else if (this.soundsError && this.account) this.lookup=this.loadSounds(this.account);
      const accept=(row:Credit,track:CloudTrack)=>{
        if (signal.aborted || this.lifetime.signal.aborted || this.resolved.has(row.id)) return;
        this.alternatives=new Map(this.alternatives).set(row.id,track);
      };
      await Promise.all([this.lookup,findAlternatives(this.name,releaseName(album),missing,signal,accept,credit ? 'track' : manual ? 'album' : 'auto'),
        credit && findSongUpload(credit,releaseName(album),signal,true).then(track=>{if (track) accept(credit,track);}).catch(()=>{})]);
    } finally {
      if (!signal.aborted) {this.checking=false;this.checkingId='';}
    }
  }
}
