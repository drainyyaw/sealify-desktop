import { invoke } from '@tauri-apps/api/core';
import { searchTracks, type CloudTrack, type SearchHit } from './SoundCloud';
import { catalogPage, directProviders, mainArtist, matchRecording, native, nextSearchId, normalize, playableSource, reference, resolvePage,
  musicPage, musicService, musicServices, services, siteOnly, sourceOf, uniqueTracks, yandexTrack, type DefaultSource, type MusicPage, type MusicService, type Service, type Provider } from './Catalog';
import { MemoryCache } from './MemoryCache';
import { artistCards, artistFeed, findArtists, type Artist, type Feed } from './Artists';
import { soundCloudReleases } from './SoundCloudAlbums';
import { artistSearch, atTitleSearch, joinedQuery, songSearch } from './SearchText';
import { artistShortcut, layoutQuery, nearbyQuery, searchQuery } from './SearchQuery';
import { artistSounds } from './ArtistSounds';
import { uploadCredit } from './UploadCredit';
import { checkSongs, discoverSongs } from './SongDiscovery';
import { findAlternatives, findSongUpload, matchingCredit, releaseMatch, resolveReferences, withAlbum } from './ReleaseSources';
import { albumReferences } from './Editions';
import { rankedAlbums, searchAlbums, type AlbumCard } from './AlbumSearch';
import { knownStreams, rememberStreams } from './PlaybackSources';
import { indexVK, loadVK, queuePlayer, rememberCatalog, searchVK, vkTrack } from './ServicePlayers';
import type { AlbumHit } from './YandexAccount.svelte';

export type Result = SearchHit & { cloud: CloudTrack };
const hit = (cloud: CloudTrack): Result => ({url:cloud.url, title:cloud.title, handle:'', cloud});
const noRecording = 'Не нашли полную версию для воспроизведения в Sealify.';

export class TrackSearch {
  term = $state('');
  typed = $state('');
  literal = $state(false);
  private spelling=$state('');
  private atTitle=$derived(atTitleSearch(this.term));
  private shortcut=$derived(this.literal ? undefined : artistShortcut(this.typed));
  private retried=false;
  private profileTracks=$state.raw<CloudTrack[]>([]);
  private seeds=$state.raw<CloudTrack[]>([]);
  source = $state<Service>('all');
  playbackSource = $state<DefaultSource>('all');
  yandexAccess = $state(false);
  private pending = $state(0);
  private issues = $state<Partial<Record<Service,string>>>({});
  private sound = $state<CloudTrack[]>([]);
  private other = $state<CloudTrack[]>([]);
  yandexAlbums = $state.raw<AlbumHit[]>([]);
  albumHits = $state.raw<AlbumCard[]>([]);
  albumError = $state('');
  private suggestions=$state.raw<CloudTrack[]>([]);
  suggestionsForPlayer=$derived.by(()=>{
    if (!this.suggestions.length) return [];
    const search=songSearch(this.matchedTerm);
    const playable=this.results.map(hit=>hit.cloud);
    const rows=uniqueTracks(this.suggestions);
    const options:CloudTrack[]=[];
    for (const row of search.rank(rows,true)) {
      if (search.score(row)<80 || playable.some(t=>t.url===row.url || matchingCredit(row,row.albumTitle ?? '',[t]))) continue;
      options.push(row);
      if (options.length===5) break;
    }
    return options;
  });
  private runId = 0;
  private timer?: number;
  private extraTimer?: number;
  private artistTimer?: number;
  private launchArtists?:()=>void;
  private launchExtras?:()=>void;
  private directory = $state.raw<Artist[]>([]);
  private headings = $state.raw<SearchHit[]>([]);
  private directArtist = $state.raw<Artist>();
  private localArtists=$derived.by(()=>{
    if (!this.term || this.term.includes('://') || this.term.startsWith('@')) return [];
    const source=this.source;
    const search=artistSearch(this.term);
    return this.local().filter(t=>(source==='all' || sourceOf(t)===source) &&
      (search.score(t.artist)>=120 || search.score(uploadCredit(t)?.lead)>=120));
  });
  artists = $derived.by(() => {
    if (!this.term || this.term.includes('://')) return [];
    if (this.directArtist) return [this.directArtist];
    const tracks=this.publication?.tracks ?? [...this.profileTracks,...this.sound,...this.other,...this.seeds,...this.suggestions];
    return artistCards(this.term,[...tracks,...this.localArtists],this.directory,this.headings,this.albumHits);
  });
  private hasExactMatch=$derived.by(()=>{
    const search=songSearch(this.term);
    return this.artists.some(a=>search.matchesArtist(a.name) || search.matchesArtist(a.handle)) ||
      [this.headings,this.albumHits,this.suggestions,this.seeds,this.sound,this.other].some(rows=>rows.some(row=>search.score(row)>=136));
  });
  matchedTerm=$derived(this.spelling && !this.hasExactMatch ? this.spelling : this.term);
  private linkJob?: Promise<CloudTrack[] | undefined>;
  private request = new AbortController();
  private pages = new MemoryCache<CloudTrack[]>(56, 120_000);
  private links = new MemoryCache<MusicPage>(24, 300_000);
  publication = $state.raw<MusicPage>();
  private references = new Map<string,CloudTrack>();
  private matches = $state.raw(new Map<string,CloudTrack>());
  checking = $state('');
  checked = $state.raw(new Set<string>());
  recording=$derived.by(()=>{
    const data=this.publication;
    if (!data) return this.matches;
    const rows=new Map(this.matches);
    for (const row of data.tracks) {
      if (this.hasSource(row.url) || this.yandexAccess && yandexTrack(row) ||
        (this.playbackSource!=='all' || (!this.loading && !rows.has(row.url))) && queuePlayer(row)) rows.set(row.url,row);
    }
    return rows;
  });
  private queries = new MemoryCache<SearchHit[]>(32, 90_000);
  private recentNames=new Map<string,{title:string;artist?:string}>();
  private preferred = new MemoryCache<CloudTrack>(32, 180_000);
  private readonly local: () => CloudTrack[];

  private readonly catalog:()=>CloudTrack[];
  private readonly hasSource:(id:string)=>boolean;
  constructor(local: () => CloudTrack[] = () => [],catalog:()=>CloudTrack[]=()=>[],hasSource:(id:string)=>boolean=()=>false) {
    this.local=local;
    this.catalog=catalog;
    this.hasSource=hasSource;
  }

  loading = $derived(this.pending > 0);
  error = $derived(this.issues[this.source] ?? this.issues.soundcloud ?? '');
  results = $derived.by(() => {
    if (this.publication) return uniqueTracks(this.publication.tracks.flatMap(row=>this.recording.get(row.url) ?? [])).map(hit);
    const streams=[...this.profileTracks,...this.sound,...this.other,...this.seeds].filter(playableSource);
    const preferred=this.playbackSource;
    const search=songSearch(this.matchedTerm);
    const primary=this.suggestions.filter(t=>(this.hasSource(t.url) || sourceOf(t)===preferred && queuePlayer(t)) && search.score(t)>=80);
    if (preferred!=='all') streams.sort((a,b)=>Number(sourceOf(b)===preferred)-Number(sourceOf(a)===preferred));
    const rows=uniqueTracks([...primary,...streams.filter(t=>!primary.some(p=>releaseMatch(p,p.albumTitle ?? '',[t])))]);
    if (this.source==='all' && this.suggestions.length) {
      const extra=search.rank(this.suggestions,true).filter(t=>{
        const match=search.score(t);
        if (this.yandexAccess && yandexTrack(t)) return match>=80;
        if (!['vk','ytmusic'].includes(sourceOf(t)) || match<95 || !queuePlayer(t)) return false;
        return !this.loading || match>=148 && (search.wantsVersion || search.original(t));
      });
      for (const track of extra.slice(0,20)) {
        if (rows.some(row=>row.url===track.url || matchingCredit(track,track.albumTitle ?? '',[row]))) continue;
        rows.push(track);
      }
    }
    if(this.atTitle) {
      const titles=this.atTitle.rank(rows);
      return (titles.length ? titles : rows).map(hit);
    }
    const ranked=this.term.includes('://') ? rows : search.rank(rows,true);
    if (this.shortcut) {
      return ranked.filter(t=>t.url.startsWith(`https://soundcloud.com/${this.shortcut}/`) || search.matchesArtist(t.credits || t.artist) ||
        search.matchesArtist(uploadCredit(t)?.lead)).map(hit);
    }
    return ranked.map(hit);
  });
  warm = $state.raw<CloudTrack[]>([]);

  reset() {
    clearTimeout(this.timer);
    clearTimeout(this.extraTimer);
    clearTimeout(this.artistTimer);
    this.launchArtists=undefined;
    this.launchExtras=undefined;
    this.directory = [];
    this.headings = [];
    this.directArtist=undefined;
    this.profileTracks=[];
    this.seeds=[];
    this.typed='';
    this.spelling='';
    this.literal=false;
    this.retried=false;
    this.publication=undefined;
    this.references.clear();
    this.matches=new Map();
    this.checking='';
    this.checked=new Set();
    if (this.pending) void invoke('cancel_catalog', {requestId:this.runId}).catch(()=>{});
    this.request.abort();
    this.request = new AbortController();
    this.runId=nextSearchId();
    this.linkJob = undefined;
    this.timer = this.extraTimer = undefined;
    this.term = '';
    this.issues = {};
    this.pending = 0;
    this.sound = [];
    this.other = [];
    this.yandexAlbums = [];
    this.albumHits = [];
    this.albumError = '';
    this.suggestions=[];
    this.warm = [];
  }

  selected(track: CloudTrack) {
    if (this.term && native(track)) this.preferred.set(`${this.source}:${normalize(this.term)}`, track);
  }

  choose(source: Service, query: string) {
    if (this.source === source) return;
    const literal=this.literal && this.typed===query.trim().replace(/\s+/g,' ');
    this.reset();
    this.source = source;
    if (query.trim()) this.run(query,true,literal);
  }

  private useOriginal(data:MusicPage) {
    return data.provider==='yandex' && this.yandexAccess ||
      this.playbackSource!=='all' && data.tracks.every(queuePlayer);
  }

  previewLink(page: string) {
    this.reset();
    this.timer = window.setTimeout(() => { void this.link(page); }, 180);
  }

  showDownload(page:string,data:MusicPage) {
    if (this.term===page && this.publication===data) return;
    this.reset();
    this.term=page;
    this.publication=data;
    this.plan();
  }

  link(page: string) {
    if (this.term===page && this.publication && !this.loading && !this.error) return Promise.resolve(this.results.map(hit=>hit.cloud));
    if (this.term === page && this.linkJob && !this.error) return this.linkJob;
    this.reset();
    return this.linkJob = this.lookup(page);
  }

  private async publicationFor(service:MusicService,page:string):Promise<MusicPage> {
    const known=service==='vk' && vkTrack(page);
    if (known) return {provider:service,title:known.title,artist:known.artist,collection:false,tracks:[known]};
    if (service!=='apple' && service!=='audiomack' && (service!=='deezer' || page.includes('/playlist/'))) return musicPage(page);
    const tracks=await resolvePage(page);
    if (!tracks.length) throw noRecording;
    const collection=page.includes('/album/') && !page.includes('?i=');
    const first=tracks[0];
    return {provider:service,title:collection ? first.albumTitle || 'Альбом' : first.title,artist:first.artist,
      artwork:first.artwork,collection,tracks};
  }

  private async lookup(page: string) {
    const token = this.runId;
    this.term = page;
    this.pending = 1;
    try {
      if (siteOnly(page)) throw 'Введите имя исполнителя и название трека для поиска в Sealify.';
      const service=musicService(page);
      if (service) {
        const cached=this.links.get(page);
        const data=cached ?? await this.publicationFor(service,page);
        if (token!==this.runId) return;
        if (data.provider!==service || !data.tracks?.length || data.tracks.some(t=>t.catalog?.provider!==service || !reference(t))) throw 'Не удалось прочитать треклист.';
        if (!cached) this.links.set(page,data);
        if (service==='vk') {
          indexVK(page,data.tracks);
          data.tracks=data.tracks.map(row=>vkTrack(row.url) ?? row);
        }
        this.publication=data;
        if (this.useOriginal(data)) {
          this.plan();
          return this.results.map(hit=>hit.cloud);
        }
        await this.matchPage(data,token);
        if (token!==this.runId) return;
        this.pending=0;
        return this.results.map(hit=>hit.cloud);
      }
      const rows = await resolvePage(page);
      if (token !== this.runId) return;
      const tracks = rows.some(reference) ? await this.match(rows, token) : rows.filter(native);
      if (token !== this.runId) return;
      if (!tracks.length) throw noRecording;
      this.other = tracks;
      this.plan();
      return tracks;
    } catch (e) {
      if (token === this.runId) this.issues[this.source] = String(e);
    } finally { if (token === this.runId) this.pending = 0; }
  }

  private updatePage(data:MusicPage,found:Map<string,CloudTrack>) {
    this.matches=new Map(found);
    const tracks=data.tracks.flatMap(row=>found.get(row.url) ?? []);
    this.other=uniqueTracks(tracks);
    this.plan();
  }

  private async matchPage(data:MusicPage,token:number) {
    const found=new Map<string,CloudTrack>();
    const local=this.local();
    const groups=new Map<string,CloudTrack[]>();
    const rows=await albumReferences(data,this.term,this.request.signal).catch(()=>data.tracks);
    if (token!==this.runId) return;
    if (rows!==data.tracks) {
      this.references=new Map(rows.map(row=>[row.url,row]));
      this.publication={...data,tracks:data.tracks.map((row,i)=>({...row,artist:rows[i].artist}))};
    }
    for (const row of rows) {
      if(this.hasSource(row.url)) continue;
      const track=matchRecording(row,local) ?? knownStreams(row)[0];
      if (track) {found.set(row.url,withAlbum(track,row));continue;}
      const name=normalize(mainArtist(row));
      if (!groups.has(name)) groups.set(name,[]);
      groups.get(name)!.push(row);
    }
    this.updatePage(data,found);
    const budget=data.provider==='vk' && rows.length<=5 ? 5 : 3;
    const jobs=[...groups.values()].slice(0,budget).values();
    const worker=async()=>{
      for (const group of jobs) {
        if (token!==this.runId) return;
        await this.match(group,token,'',(row,track)=>found.set(row.url,track)).catch(()=>[]);
        if (token!==this.runId) return;
        if (rows.length<=5 && group.length===1 && !found.has(group[0].url)) {
          const row=group[0];
          const song=await findSongUpload(row,row.albumTitle ?? '',this.request.signal).catch(()=>undefined);
          if (token!==this.runId) return;
          if (song) found.set(row.url,withAlbum(song,row));
        }
        this.updatePage(data,found);
      }
    };
    await Promise.all([worker(),worker()]);
  }

  async checkRow(row:CloudTrack) {
    const data=this.publication;
    if (!data || !data.tracks.includes(row) || this.checking || this.loading) return;
    this.checking=row.url;
    const token=this.runId;
    try {
      const wanted=this.references.get(row.url) ?? row;
      const signal=this.request.signal;
      const [track]=await this.match([wanted],token,'',undefined,true);
      const found=track ?? await findSongUpload(wanted,wanted.albumTitle ?? '',signal,true);
      if (token!==this.runId) return;
      if (found) this.updatePage(data,new Map(this.matches).set(row.url,withAlbum(found,wanted)));
      else this.checked=new Set(this.checked).add(row.url);
    } catch {if (token===this.runId) this.checked=new Set(this.checked).add(row.url);}
    finally {if (token===this.runId) this.checking='';}
  }

  private async searchHits(term:string, signal:AbortSignal, refresh=false) {
    const key = normalize(term);
    const cached = refresh ? undefined : this.queries.get(key);
    if (cached) return cached;
    const rows=await searchTracks(term,signal);
    signal.throwIfAborted();
    if (!Array.isArray(rows)) return [];
    if (rows.length) {
      this.queries.set(key,rows);
      for(const {url,title,artist} of rows.slice(0,12)){
        this.recentNames.delete(url);
        this.recentNames.set(url,{title,artist});
      }
      while(this.recentNames.size>128)this.recentNames.delete(this.recentNames.keys().next().value!);
    }
    return rows;
  }

  private async searchHandles(term:string, refresh=false) {
    const signal=this.request.signal;
    const rows=await this.searchHits(term,signal,refresh);
    const alternative=!rows.length && songSearch(term).alternative;
    return alternative ? this.searchHits(alternative,signal,refresh) : rows;
  }

  private async searchArtists(term:string, token:number) {
    const rows=await findArtists(term);
    if (token!==this.runId) return;
    this.directory=rows;
    this.trySpelling(rows.map(row=>({title:row.name})),token);
    const joined=!this.literal && joinedQuery(term);
    if (!joined) return;
    const search=artistSearch(term);
    if (this.artists.some(a=>search.score(a.name)>=120 || search.score(a.handle)>=145)) return;
    const extra=await findArtists(joined);
    if (token!==this.runId) return;
    this.directory=[...rows,...extra.filter(a=>search.score(a.name)>=120 && !rows.some(row=>row.id===a.id))];
    this.trySpelling(this.directory.map(row=>({title:row.name})),token);
  }

  private trySpelling(rows:{title:string;artist?:string}[],token:number) {
    if (this.retried || this.literal || this.source!=='all' || !rows.length || this.directArtist || token!==this.runId) return;
    const suggestion=nearbyQuery(this.term,rows);
    if (!suggestion || normalize(suggestion)===normalize(this.term) || this.hasExactMatch) return;
    this.retried=true;
    this.pending++;
    const signal=AbortSignal.any([this.request.signal,AbortSignal.timeout(10_000)]);
    void this.searchHits(suggestion,signal).then(async hits=>{
      if (signal.aborted || token!==this.runId) return;
      const corrected=songSearch(suggestion);
      const extra=hits.filter(row=>corrected.score(row)>=95 && !this.headings.some(h=>h.url===row.url));
      if (!extra.length || this.hasExactMatch) return;
      this.spelling=suggestion;
      this.headings=[...this.headings,...extra];
      await discoverSongs(suggestion,extra,signal,tracks=>{
        if (signal.aborted || token!==this.runId) return;
        rememberStreams(tracks);
        this.sound=uniqueTracks([...this.sound,...tracks]);
        this.plan();
      });
    }).catch(()=>{}).finally(()=>{if (token===this.runId) this.pending--;});
  }

  private async match(rows: CloudTrack[], token: number, term = '', matchedRow?:(row:CloudTrack,track:CloudTrack)=>void, refresh=false) {
    if (!rows.length) return [];
    const artist = mainArtist(rows[0]);
    const local = this.local();
    const known=new Map<string,CloudTrack>();
    const publish=(row:CloudTrack,track:CloudTrack)=>{
      known.set(row.url,track);
      matchedRow?.(row,track);
    };
    const ordered=()=>uniqueTracks(rows.flatMap(row=>known.get(row.url) ?? []));
    for (const row of rows) {
      const track=matchRecording(row,local) ?? (term && !refresh ? knownStreams(row)[0] : undefined);
      if (track) publish(row,withAlbum(track,row));
    }
    const missing=rows.filter(row=>!known.has(row.url));
    if (!missing.length) return ordered();
    const query = term || artist;
    const hits = await this.searchHandles(query,refresh).catch(()=>[]);
    if (token!==this.runId) return [];
    const ranked=term ? songSearch(term).rank(hits,true) : hits;
    const handles = [...new Set(ranked.map(row=>row.handle))].slice(0,4);
    const feeds = await Promise.all(handles.map(handle=>artistFeed({handle,name:handle},refresh).catch(()=>undefined)));
    if (token!==this.runId) return [];
    const signal=this.request.signal;
    await resolveReferences(missing,[],feeds.filter((feed):feed is Feed=>!!feed),signal,!term,
      publish,refresh);
    if (signal.aborted) return [];
    if (!term || known.size===rows.length) return ordered();
    const titles=new Set(rows.filter(row=>!known.has(row.url) && row.durationMs).map(row=>normalize(row.title)));
    const candidates=ranked.filter(hit=>titles.has(normalize(hit.title)));
    const verified:CloudTrack[]=[];
    if (candidates.length) await checkSongs(candidates,AbortSignal.any([signal,AbortSignal.timeout(8000)]),new Set(ordered().map(t=>t.url)),songs=>verified.push(...songs));
    if (signal.aborted) return [];
    for (const row of rows.filter(row=>!known.has(row.url))) {
      const match=releaseMatch(row,row.albumTitle ?? '',verified);
      if (match) publish(row,withAlbum(match,row));
    }
    const first=rows.find(row=>row.durationMs && !known.has(row.url));
    if (first) await findAlternatives(mainArtist(first),first.albumTitle ?? '',[{...first,id:first.url,disc:1,number:1}],signal,
      (_,song)=>publish(first,withAlbum(song,first)),'track');
    return ordered();
  }

  private async albums(term: string, requestId: number) {
    try {
      const rows = await invoke<AlbumHit[]>('yandex_search', {query:term});
      if (this.runId !== requestId || !Array.isArray(rows)) return;
      const unique = new Map<number,AlbumHit>();
      for (const row of rows) {
        if (Number.isSafeInteger(row.id) && row.id > 0 && row.title?.trim() && row.url===`https://music.yandex.ru/album/${row.id}`) unique.set(row.id,row);
      }
      this.yandexAlbums = songSearch(term).rank([...unique.values()]).slice(0,6);
    } catch (error) {
      if (requestId===this.runId) this.albumError=String(error);
    } finally { if (requestId===this.runId) this.pending--; }
  }

  private async extra(source: Provider, term: string, requestId: number) {
    const key = `${source}:${normalize(term)}`;
    try {
      if (source==='vk') await loadVK(this.request.signal);
      if (requestId!==this.runId) return;
      const cached = source==='vk' ? searchVK(term) : this.pages.get(key);
      const found = cached ?? await invoke<CloudTrack[]>('catalog_search',{source,query:term,requestId});
      if (requestId !== this.runId || !Array.isArray(found)) return;
      const rows=this.atTitle ? this.atTitle.rank(found) : found;
      if (!cached && rows.length) this.pages.set(key,rows);
      if (rows.length && rows.every(row=>reference(row) && row.catalog?.provider===source) &&
          (source==='yandex' || source==='vk' || source==='ytmusic' || source==='apple' || source==='deezer')) {
        rememberCatalog(source,term,rows);
        if (this.source==='all') {
          this.suggestions=[...this.suggestions,...rows];
          this.trySpelling(rows,requestId);
          this.plan();
          return;
        }
        const data:MusicPage={provider:source,title:term,tracks:songSearch(term).rank(rows,true),collection:false};
        this.publication=data;
        if (this.useOriginal(data)) {this.plan();return;}
        const matches=new Map<string,CloudTrack>();
        await this.match(data.tracks,requestId,term,(row,track)=>{
          if (requestId!==this.runId) return;
          matches.set(row.url,track);
          this.updatePage(data,matches);
        });
        return;
      }
      const tracks = rows.filter(native);
      rememberStreams(tracks);
      this.other.push(...tracks);
      this.plan();
    } catch (error) {
      if (requestId === this.runId) this.issues[source] = `${services[source]}: ${String(error)}`;
    } finally { if (requestId === this.runId) this.pending--; }
  }

  run(input: string, immediate = false, literal = false, confirmed?:string) {
    const typed=input.trim().replace(/\s+/g,' ');
    if (!typed) return this.reset();
    const catalog=this.catalog();
    const term=confirmed ?? (literal ? typed : searchQuery(typed,[...catalog,...this.recentNames.values()],'catalog'));
    const direct = (this.source==='soundcloud' || this.source==='all') && /^@[-a-z0-9_]{1,128}$/i.test(term);
    if (!confirmed && this.typed===typed && this.literal===literal && !this.error) {
      if (!immediate) return;
      if (this.pending || this.results.length || this.yandexAlbums.length || this.albumHits.length || this.artists.length || this.launchArtists) {
        if (this.timer!==undefined) {
          clearTimeout(this.timer);
          this.timer=undefined;
          void this.query(this.term,this.runId,direct);
        }
        this.launchArtists?.();
        this.launchExtras?.();
        return;
      }
    }
    const previous = normalize(this.term);
    const key = normalize(term);
    const retained = previous && (key.startsWith(previous) || previous.startsWith(key)) ? this.warm : [];
    this.reset();
    this.typed=typed;
    this.literal=literal;
    this.term = term;
    const token = this.runId;
    const sc = direct || this.source === 'soundcloud' || this.source === 'all';
    if(sc && this.atTitle) {
      this.seeds=this.atTitle.rank(catalog.filter(t=>playableSource(t) && (this.source==='all' || sourceOf(t)===this.source)));
    } else if (sc && !direct && key.length>=3) {
      const search=songSearch(term);
      this.seeds=catalog.filter(row=>playableSource(row) && search.score(row)>=108);
      if (this.shortcut) this.directArtist={name:key,handle:key};
    }
    const all: readonly Provider[]=key.length>=3 ? [...directProviders,...musicServices] : directProviders;
    const extras: readonly Provider[] = this.source === 'soundcloud' || direct && (!this.atTitle || key.length<3) ? []
      : this.source === 'all' ? all : [this.source];
    const albums=!this.atTitle && this.source==='yandex' && key.length>=2;
    this.pending = Number(sc) + extras.length + Number(albums);
    if (!direct && !this.directArtist && key.length >= 2 && ['all','apple','deezer','yandex','ytmusic'].includes(this.source)) {
      const launch=()=>{
        clearTimeout(this.artistTimer);
        this.launchArtists=undefined;
        if (token===this.runId) void this.searchArtists(term,token).catch(()=>{});
      };
      if (immediate) launch();
      else {
        this.launchArtists=launch;
        this.artistTimer=window.setTimeout(launch,260);
      }
    }
    const guess = this.preferred.get(`${this.source}:${key}`) ?? (key.length >= 3 ? this.preferred.predict(`${this.source}:${key}`) : undefined);
    this.warm = guess ? [guess, ...retained.filter(track => track.url !== guess.url)] : retained;
    if (extras.length) {
      const launch = () => {
        clearTimeout(this.extraTimer);
        this.launchExtras=undefined;
        this.extraTimer = undefined;
        if (this.runId !== token) return;
        if (albums) void this.albums(term,token);
        if (this.source==='all' && !this.atTitle && key.length>=3) {
          for (const source of ['yandex','deezer','apple'] as const) {
            void searchAlbums(source,term).then(items=>{
              if (token===this.runId && items.length) this.albumHits=rankedAlbums(term,[...this.albumHits,...items]).slice(0,6);
            }).catch(()=>{});
          }
        }
        for (const source of extras) void this.extra(source,term,token);
      };
      if (immediate) launch();
      else {
        this.launchExtras=launch;
        this.extraTimer = window.setTimeout(launch,this.source === 'all' ? 340 : 260);
      }
    }
    if (!sc) return;
    if (this.queries.get(key) || immediate) void this.query(term,token,direct);
    else this.timer = window.setTimeout(() => {
      this.timer = undefined;
      void this.query(term,token,direct);
    }, 170);
  }

  private async loadOwner(handle:string,token:number) {
    const signal=AbortSignal.any([this.request.signal,AbortSignal.timeout(12_000)]);
    const feed=await artistFeed({name:handle,handle}).catch(()=>undefined);
    if (signal.aborted || token!==this.runId || feed && feed.handle!==handle) return;
    const publish=(rows:CloudTrack[])=>{
      if (token!==this.runId || signal.aborted) return;
      const tracks=rows.filter(t=>t.url.startsWith(`https://soundcloud.com/${handle}/`) && playableSource(t));
      this.profileTracks=uniqueTracks([...this.profileTracks,...tracks]);
      this.directArtist={name:feed?.name || tracks[0]?.artist || handle,handle,image:feed?.avatar || tracks[0]?.artistAvatar};
      rememberStreams(tracks);
      this.plan();
    };
    if (feed) publish(feed.tracks);
    if (!feed || feed.userId) publish(await artistSounds(feed ?? handle,signal).catch(()=>[]));
  }

  private async profile(handle:string,token:number) {
    const albums=soundCloudReleases(handle).then(data=>{
      if(token===this.runId && !this.directArtist) this.directArtist={name:data.artist,handle,image:data.releases[0]?.artwork};
    }).catch(()=>{});
    const feed=await artistFeed({name:handle,handle}).catch(async error=>{
      await albums;
      if(!this.directArtist) throw error;
    });
    if(token!==this.runId || !feed || feed.handle && feed.handle!==handle) return;
    if(feed.name?.trim()) this.directArtist={name:feed.name,handle,image:feed.avatar};
    this.profileTracks=feed.tracks;
    rememberStreams(feed.tracks);
    this.plan();
  }

  private async titleTracks(term:string,token:number,search:NonNullable<ReturnType<typeof atTitleSearch>>) {
    const signal=AbortSignal.any([this.request.signal,AbortSignal.timeout(12_000)]);
    const hits=search.rank(await this.searchHits(term,signal));
    if(!hits.length || token!==this.runId || signal.aborted) return;
    const listed=new Set(hits.map(h=>h.url));
    const publish=(rows:CloudTrack[])=>{
      if(token!==this.runId || signal.aborted) return;
      const valid=rows.filter(row=>listed.has(row.url) && search.score(row) && playableSource(row));
      if(!valid.length) return;
      rememberStreams(valid);
      this.sound=uniqueTracks([...this.sound,...valid]);
      this.plan();
    };
    await discoverSongs(term,hits,signal,publish);
  }

  private async query(term: string, token: number, direct: boolean) {
    try {
      const key = normalize(term).replace(/^@/, '');
      if (direct || this.atTitle) {
        const [titles,profile]=await Promise.allSettled([
          this.atTitle ? this.titleTracks(term,token,this.atTitle) : undefined,
          direct ? this.profile(key,token) : undefined,
        ]);
        if(token!==this.runId || this.directArtist || this.results.length) return;
        if(titles.status==='rejected') throw titles.reason;
        if(!this.atTitle && profile.status==='rejected') throw profile.reason;
        return;
      }
      const owner=this.directArtist?.handle;
      if (owner) {
        this.pending++;
        void this.loadOwner(owner,token).catch(()=>{}).finally(()=>{if (token===this.runId) this.pending--;});
      }
      let hits=await this.searchHits(term,this.request.signal);
      if (token !== this.runId) return;
      if (owner) hits=hits.filter(h=>h.handle===owner);
      this.headings=[...this.headings,...hits];
      const rank = new Map(hits.map((row,i) => [row.url,i]));
      const rows=new Map<string,CloudTrack>();
      const signal=AbortSignal.any([this.request.signal,AbortSignal.timeout(12_000)]);
      const publish=(matches:CloudTrack[])=>{
        if (!matches.length || token!==this.runId || signal.aborted) return;
        rememberStreams(matches);
        for (const row of this.sound) rows.set(row.url,row);
        for (const row of matches) {
          if (!rows.has(row.url) || native(row)) rows.set(row.url,row);
        }
        this.sound=[...rows.values()].sort((a,b)=>(rank.get(a.url) ?? Infinity) - (rank.get(b.url) ?? Infinity));
        this.plan();
      };
      const extend=async()=>{
        if (this.literal || owner) return;
        const search=songSearch(term);
        if (hits.some(h=>search.matchesArtist(h.artist) || search.matchesArtist(h.handle) || search.score(h)>=148)) return;
        const layout=term===this.typed && layoutQuery(term);
        if (layout && layout.plausible && !hits.some(h=>search.score(h)>=95)) {
          const candidate=songSearch(layout.term);
          const more=await this.searchHits(layout.term,signal).catch(()=>[]);
          if (token!==this.runId || signal.aborted) return;
          if (more.some(row=>candidate.score(row)>=105) && !this.results.some(r=>search.score(r.cloud)>=105) && !this.hasExactMatch) {
            this.run(this.typed,true,false,layout.term);
            return;
          }
        }
        const alternative=(!hits.length && search.alternative) || joinedQuery(term);
        if (!alternative || signal.aborted) return;
        const more=await this.searchHits(alternative,signal).catch(()=>[]);
        if (token!==this.runId || signal.aborted || !more.length) return;
        const names=artistSearch(term);
        const extra=more.filter(h=>!rank.has(h.url) && (names.score(h.artist)>=120 || names.score(h.handle)>=120 || search.score(h)>=95 || alternative===search.alternative));
        if (!extra.length) return;
        this.headings=[...this.headings,...extra];
        for (const row of extra) rank.set(row.url,rank.size);
        await discoverSongs(term,extra,signal,publish);
      };
      const discovery=owner ? checkSongs(songSearch(term).rank(hits,true),signal,new Set(this.profileTracks.map(t=>t.url)),publish) : discoverSongs(term,hits,signal,publish);
      await Promise.race([Promise.all([discovery,extend()]),new Promise<void>(resolve=>{
        signal.addEventListener('abort',()=>resolve(),{once:true});
      })]);
      if (token===this.runId && signal.aborted && !rows.size) this.issues.soundcloud='SoundCloud не ответил вовремя. Повторите поиск.';
    } catch (error) {
      if (token === this.runId) this.issues.soundcloud = String(error);
    } finally { if (token === this.runId) this.pending--; }
  }

  private plan() {
    const previous = this.preferred.get(`${this.source}:${normalize(this.term)}`);
    const tracks = this.results.map(hit => hit.cloud);
    const at = tracks.findIndex(track => track.url === previous?.url);
    if (at > 0) tracks.unshift(...tracks.splice(at, 1));
    this.warm = tracks;
  }
}
