<script lang="ts">
  import { onMount, setContext, tick, untrack } from 'svelte';
  import { floatingPanel } from './FloatingPanel';
  import { prefersReducedMotion, Tween } from 'svelte/motion';
  import { quadOut } from 'svelte/easing';
  import AudioLines from '@lucide/svelte/icons/audio-lines';
  import PlatformLogo from './PlatformLogo.svelte';
  import PlayingMeter from './PlayingMeter.svelte';
  import ArrowRight from '@lucide/svelte/icons/arrow-right';
  import Heart from '@lucide/svelte/icons/heart';
  import ListPlus from '@lucide/svelte/icons/list-plus';
  import LoaderCircle from '@lucide/svelte/icons/loader-circle';
  import Play from '@lucide/svelte/icons/play';
  import Plus from '@lucide/svelte/icons/plus';
  import Pause from '@lucide/svelte/icons/pause';
  import Disc from '@lucide/svelte/icons/disc-3';
  import Ellipsis from '@lucide/svelte/icons/ellipsis';
  import TrackPage, { TrackView } from './TrackPage.svelte';
  import MusicDrop from './MusicDrop.svelte';
  import LyricsPage from './LyricsPage.svelte';
  import TrackMenu from './TrackMenu.svelte';
  import Screamer from './Screamer.svelte';
  import TrackWindow from './TrackWindow.svelte';
  import TrackSort from './TrackSort.svelte';
  import { orderedTracks,type TrackOrder } from './TrackFilters';
  import PopularityBar from './PopularityBar.svelte';
  import { trackInfo, type TrackInfo } from './TrackInfo';
  import { artistLabel, lookupArtist } from './UploadCredit';
  import { sealCover, trackImage } from './Artwork';
  import CoverBackground from './CoverBackground.svelte';
  import Check from '@lucide/svelte/icons/check';
  import SearchX from '@lucide/svelte/icons/search-x';
  import Search from '@lucide/svelte/icons/search';
  import X from '@lucide/svelte/icons/x';
  import { logoSrc } from './LogoImages';
  import { logoTap } from './LogoTap.svelte';
  import { accentPalette, coverAccent, defaultAccent, interpolateAccent, themeDuration } from './Accent';
  import { clearMaterial, materialSurface, themeTween } from './Theme.svelte';
  import type { Piece } from './Notice';
  import Transport from './Transport.svelte';
  import TrackNotice from './TrackNotice.svelte';
  import FlowEditor from './FlowEditor.svelte';
  import FlowLink from './FlowLink.svelte';
  import WindowTools from './WindowTools.svelte';
  import CircleArrowUp from '@lucide/svelte/icons/circle-arrow-up';
  import { updates } from './Updates.svelte';
  import Startup from './Startup.svelte';
  import SettingsPage, { type SettingsTab } from './SettingsPage.svelte';
  import { Preferences } from './Preferences.svelte';
  import { glassLens, glassSurface } from './Glass';
  import { downloadsTitle, formatTime } from './Player';
  import { TrackSearch, type Result } from './TrackSearch.svelte';
  import { modification, songSearch } from './SearchText';
  import TrackTitle from './TrackTitle.svelte';
  import PlayCount from './PlayCount.svelte';
  import { playlistLayout, queueLayout } from './IntelligentQueue';
  import { ArtistProfile } from './ArtistProfile.svelte';
  import type { AlbumCard } from './AlbumSearch';
  import AlbumResults from './AlbumResults.svelte';
  import AlbumPlaylistButton from './AlbumPlaylistButton.svelte';
  import { albumRef } from './AlbumRef';
  import ArtistPage from './ArtistPage.svelte';
  import HomeHero from './HomeHero.svelte';
  import HomeCollections from './HomeCollections.svelte';
  import { HomeQuotes } from './HomeQuotes.svelte';
  import LibraryPage, { type LibraryTab } from './LibraryPage.svelte';
  import TransferTabs from './TransferTabs.svelte';
  import RecentPage from './RecentPage.svelte';
  import type { RecentAlbum } from './RecentAlbums';
  import PlaylistEditor from './PlaylistEditor.svelte';
  import { playlistLink } from './Playlists';
  import { likesLink } from './Likes';
  import PinnedPlaylists from './PinnedPlaylists.svelte';
  import { playlistNavigation } from './AlbumPlaylist';
  import { artistKey, artistOf, releaseName, type Artist, type Credit, type Listing } from './Artists';
  import { openSite, type CloudTrack } from './SoundCloud';
  import { browseSource, catalogPage, credit, defaultSource, inBrowser, musicService, native, providers, services, siteOnly, sourceName, sourceOf, viewPage, type ProfileService, type Provider, type Service } from './Catalog';
  import ServiceProfile from './ServiceProfile.svelte';
  import MusicPage from './MusicPage.svelte';
  import OfficialPlayer from './OfficialPlayer.svelte';
  import AudioSourceDialog from './AudioSourceDialog.svelte';
  import { configureVK, servicePlayer } from './ServicePlayers';
  import ExternalLink from '@lucide/svelte/icons/external-link';
  import CloudOff from '@lucide/svelte/icons/cloud-off';
  import Cloud from '@lucide/svelte/icons/cloud';
  import Download from './Download.svelte';
  import { Session, type PlaybackList, type Song } from './Session.svelte';

  const preferences = new Preferences();
  const player = new Session(preferences);
  let noticeActive=$state(false);
  $effect(()=>{
    if(!preferences.ready)return;
    preferences.shuffle.enabled;
    preferences.shuffle.rotation;
    untrack(()=>player.applyShuffle());
  });
  $effect(()=>{player.autoSwitch=!preferences.value.disableFailover;});
  $effect(()=>{
    const enabled=preferences.ready && !preferences.value.disableFileMatching;
    untrack(()=>player.files.links.enable(enabled));
  });
  const appIcon = $derived(logoSrc(preferences.value.logos.taskbar));
  let starting = $state(true);
  let brand = $state<HTMLButtonElement>();
  const startupProgress = new Tween(0, {easing:quadOut});
  const speed = $derived(preferences.ready && !prefersReducedMotion.current ? preferences.value.animationSpeed : 0);
  $effect(()=>{
    const root=document.documentElement;
    root.style.setProperty('--motion-speed',String(speed/100 || 1));
    root.dataset.motion=speed ? 'on' : 'off';
  });
  const applyGlass = glassSurface();
  const glass = $derived(preferences.glass);
  let playingCover=$state<HTMLImageElement>();
  const backdrop=$derived(glass.coverBackground && !preferences.reduced && !!player.current);
  const automatic=$derived(backdrop && glass.coverAccent && glass.coverAccent!=='material'
    ? coverAccent(preferences.coverColors?.shades??[],glass.coverAccent,preferences.accent) : undefined);
  const tint=new Tween<string>(defaultAccent,{easing:quadOut,interpolate:interpolateAccent});
  let wasAutomatic=false;
  $effect(()=>{
    const target=preferences.previewAccent ?? automatic ?? preferences.accent;
    const animate=(automatic!==undefined || wasAutomatic) && speed && !preferences.reduced;
    wasAutomatic=automatic!==undefined;
    void tint.set(target,{duration:animate ? 60000/speed : 0});
  });
  const darkTone=$derived(glass.tone==='dark');
  const manualBase=$derived(accentPalette(preferences.accent,darkTone).base);
  const materialDuration=$derived(preferences.materialActive ? themeDuration(preferences.material,speed) : 0);
  const theme=themeTween(()=>preferences.coverColors?.id===player.current?.id ? preferences.palette : undefined,
    ()=>preferences.accent,()=>darkTone,()=>materialDuration);
  $effect(()=>{
    const root=document.documentElement;
    const accent=tint.current;
    const palette=preferences.materialActive ? theme.current : undefined;
    if(palette)materialSurface(root,palette,preferences.material,manualBase,materialDuration);
    else clearMaterial(root);
    const {base,ink,on}=palette && !preferences.previewAccent ? palette : accentPalette(accent,darkTone);
    root.style.setProperty('--accent',base);
    root.style.setProperty('--accent-ink',ink);
    root.style.setProperty('--on-accent',on);
    if(!palette && accent===defaultAccent)root.style.removeProperty('--custom-ink');
    else root.style.setProperty('--custom-ink',ink);
  });
  $effect(()=>{
    if (preferences.ready) applyGlass(glass,preferences.reduced,error=>preferences.frameError=error);
  });
  const searchCatalog=$derived(player.playlists.lists.flatMap(list=>list.tracks).filter(t=>!t.fromLikes));
  const results = new TrackSearch(() => player.savedSources(),()=>searchCatalog,id=>!!player.audioOverride(id));
  $effect(()=>{results.yandexAccess=player.yandex.musicAccess;});
  $effect(()=>configureVK(preferences.vkPlaylists));
  $effect(()=>{
    const source=preferences.searchSource;
    if (!preferences.ready) return;
    untrack(()=>{
      player.searchSource=defaultSource(source);
      if (isLink) results.source=source;
      else results.choose(source,query);
    });
  });
  $effect(()=>{
    player.playbackSource=preferences.playbackSource;
    results.playbackSource=preferences.playbackSource;
  });
  const titles = {home:'Главная', library:'Медиатека', settings:'Настройки', search:'Поиск'};
  type Section = Exclude<keyof typeof titles,'settings'>;
  type Detail = {kind:'artist';profile:ArtistProfile;scroll:number} | {kind:'service';id:ProfileService;scroll:number} | {kind:'lyrics'|'settings';scroll:number} | {kind:'recent';album?:RecentAlbum;scroll:number} | TrackView;
  const tabs = ['home','library','settings'] as const;
  const positions:Partial<Record<Section | LibraryTab,number>> = {};
  let base = $state<Section>('home');
  let history = $state.raw<Detail[]>([]);
  const detail = $derived(history.at(-1));
  const section = $derived(detail?.kind ?? base);
  const profile = $derived(detail?.kind==='artist' ? detail.profile : undefined);
  const profileTracks=$derived.by(()=>{
    if (detail?.kind!=='service') return [];
    const service=detail.id;
    return player.favorites.flatMap(song=>song.cloud && sourceOf(song.cloud)===service ? [song.cloud] : []);
  });
  $effect(()=>{
    if (section==='lyrics' && !player.current) void back();
  });
  let libraryTab = $state<LibraryTab>('playlists');
  let settingsTab = $state<SettingsTab>('sound');
  const sampleCover=$derived(!!(backdrop && glass.coverAccent || preferences.notice.coverAccent && (preferences.notice.mode!=='off' || section==='settings' && settingsTab==='notifications')));
  const queueOpen = $derived(section==='library' && libraryTab==='queue');
  const playlistOpen = $derived(section==='library' && libraryTab==='playlists' && !!player.playlists.selected);
  const queueLinks=$derived.by(()=>{
    if (!queueOpen || player.repeat) return;
    return queueLayout(player.queue,player.currentIndex,player.upcoming[0]?.id,
      player.shuffle,player.flow.options.enabled,player.flow.pairs);
  });
  const scrollKey = $derived(base==='library' ? libraryTab : base);
  const quotes = new HomeQuotes();
  onMount(()=>quotes.listen());
  onMount(()=>updates.listen());
  const from=$derived.by(()=>{
    const parent=history.at(-2);
    if (parent?.kind==='settings') return titles.settings;
    if (parent?.kind==='service') return services[parent.id];
    if (parent?.kind==='lyrics') return 'Текст песни';
    if (parent?.kind==='recent') return parent.album?.title ?? recentSource.title;
    if (parent?.kind==='track') return parent.item.title;
    if (parent?.kind==='artist') return parent.profile.album ? releaseName(parent.profile.album) : parent.profile.name;
    return titles[base];
  });
  let artistListExpanded = $state(false);
  const featuredArtists = $derived(results.artists.filter(item=>!item.namesake).slice(0,3));
  let removeDialog: HTMLDialogElement;
  let localDialog: HTMLDialogElement;
  let removingLocal = $state<Song>();
  let confirmDialog: HTMLDialogElement;
  $effect(()=>{
    if (player.confirmation && !confirmDialog.open) confirmDialog.showModal();
    if (!player.confirmation && confirmDialog.open) confirmDialog.close();
  });
  let removing = $state<CloudTrack>();
  let offlineOnly = $state(true);
  const libraryKey=$derived(section!=='library'?'':libraryTab==='playlists'?player.playlists.selected:
    libraryTab==='queue'||libraryTab==='favorites'||(libraryTab==='tracks'&&offlineOnly)?'system:'+libraryTab:'');
  const currentPin=$derived(player.playlists.shelves.pins.has(libraryKey)?libraryKey:'');
  const activeTab=$derived(history.some(entry=>entry.kind==='settings')?'settings':currentPin?undefined:base);
  let query = $state('');
  let sourceMenu = $state<HTMLDivElement>();
  let sourceButton = $state<HTMLButtonElement>();
  let linkGeneration = 0;
  let intent = $state<CloudTrack>();
  let hoverTimer: number | undefined;
  let leaveTimer: number | undefined;
  let searchOrder=$state<TrackOrder>();
  let libraryOrder=$state<TrackOrder>();
  const resultView=$derived(orderedTracks(section==='search' ? results.results.map(hit => hit.cloud) : [],results.publication ? undefined : searchOrder,player));
  const visibleResults=$derived(resultView.items);
  const predictions = $derived(detail?.kind==='track' ? (detail.item.cloud && detail.play ? [detail.item.cloud] : []) :
    section==='artist' ? profile?.warm ?? [] : section==='search' ? results.warm : []);
  let visible=$state.raw<CloudTrack[]>([]);
  let hidden=$state(document.hidden);
  $effect(()=>{
    if (starting || hidden || section!=='home') return;
    quotes.revision;
    const ids=[...player.liked];
    return untrack(()=>quotes.start(player,ids));
  });
  const warm=$derived(hidden ? [] : [...visible,...predictions]);
  const rowsInView=new Map<Element,CloudTrack>();
  const watched=new WeakMap<Element,CloudTrack>();
  let viewportTimer:number;
  function publishVisible() {
    clearTimeout(viewportTimer);
    if (hidden) return;
    viewportTimer=window.setTimeout(()=>{
      const rows=[];
      for (const [node,track] of rowsInView) {
        if (node.isConnected) rows.push({top:node.getBoundingClientRect().top,track});
      }
      rows.sort((a,b)=>a.top-b.top);
      if (rows.length!==visible.length || rows.some(({track},i)=>visible[i]!==track)) {
        visible=rows.map(({track})=>track);
      }
    },130);
  }
  const observer=new IntersectionObserver(entries=>{
    for (const {target,isIntersecting} of entries) {
      const track=watched.get(target);
      if (track && isIntersecting) rowsInView.set(target,track);
      else rowsInView.delete(target);
    }
    publishVisible();
  },{threshold:0.15});
  function observeTrack(track:CloudTrack|undefined) {
    return (node:HTMLElement)=>{
      if (!track) return;
      watched.set(node,track);
      observer.observe(node);
      return ()=>{
        watched.delete(node);
        observer.unobserve(node);
        if (rowsInView.delete(node)) publishVisible();
      };
    };
  }
  let searchBox = $state<HTMLInputElement>();
  let keyboardNavigation = $state(false);
  const forcedColors = matchMedia('(forced-colors: active)');
  let main = $state<HTMLElement>()!;
  let trackMenu: TrackMenu;
  let nav: HTMLElement;
  let tabBounds = $state.raw<{left:number;width:number}[]>([]);
  const selected = $derived(tabBounds[tabs.findIndex(tab=>tab===activeTab)]);
  const localMatches = $derived.by(() => {
    if (isLink) return [];
    const search = songSearch(results.typed ? results.matchedTerm : query);
    const matches = player.songs.filter(t => {
      if (t.cloud && !player.offline.has(t.id) && !native(t.cloud) && !player.audioOverride(t.id)) return false;
      return search.inLibrary(t.cloud ?? t,[t.cloud?.url,t.format,t.album,t.cloud?.albumTitle,t.fileInfo?.keywords,
        t.fileMatch?.tracks.map(row=>`${sourceName(row)} ${row.url}`).join(' ')].filter(Boolean).join(' '));
    });
    return query.trim() ? search.rank(matches,true) : matches;
  });
  const libraryResults = $derived.by(()=>{
    const visibleHits = results.results.length && new Set(results.results.map(row=>row.url));
    const matches=visibleHits ? localMatches.filter(song=>!visibleHits.has(song.id)) : localMatches;
    return orderedTracks(matches,libraryOrder,player);
  });
  const shown=$derived(libraryResults.items);
  const totalTracks=$derived(visibleResults.length+shown.length+results.suggestionsForPlayer.length);
  const recentAlbum=$derived(detail?.kind==='recent' ? detail.album : undefined);
  const recentSource=$derived({kind:'recent' as const,title:recentAlbum?.title ?? 'Недавно слушали',key:recentAlbum?.key});
  const recent=$derived(recentAlbum?.songs ?? player.recentSongs);
  const artistFiles=$derived.by(()=>{
    if(!profile || profile.album || profile.tab!=='Обзор')return [];
    const {origin,handle}=profile.artist;
    const pages=new Set(profile.releases.flatMap(r=>r.tracks.flatMap(t=>t.page?[t.page]:[])));
    if(origin)pages.add(origin);
    return player.songs.filter(song=>{
      const match=song.fileMatch;
      if(!match?.profile || song.local===undefined)return false;
      if(pages.has(match.profile.url) || match.tracks.some(t=>pages.has(t.url)))return true;
      return !!handle && match.profile.url.startsWith(`https://soundcloud.com/${handle}/`);
    });
  });
  const libraryList=$derived.by(():PlaybackList|undefined=>{
    if(section==='artist' && profile && artistFiles.length)return {songs:artistFiles,
      source:{kind:'artist',key:`files:${artistKey(profile.artist)}`,title:`${profile.name} · На компьютере`}};
    if (section==='home' || section==='recent') return {songs:recent,source:recentSource};
    if (section==='search') return {songs:shown,source:{kind:'matches',title:query.trim() ? `В медиатеке · ${query.trim()}` : 'В медиатеке'}};
    if (section!=='library') return;
    if (libraryTab==='playlists' && player.playlists.personal) {
      const {key,title}=player.playlists.personal;
      return {songs:player.personalTracks,source:{kind:'playlist',key,title}};
    }
    if (libraryTab==='favorites') return {songs:player.favorites,source:{kind:'favorites',title:'Любимые'}};
    if (libraryTab==='import') return {songs:player.lastImport,source:{kind:'import',title:'Импорт'}};
    if (libraryTab==='tracks') return offlineOnly ? {songs:player.downloads,source:{kind:'downloads',title:downloadsTitle}} :
      {songs:player.songs,source:{kind:'library',title:'Все треки'}};
  });
  const songView=$derived(section==='library' && libraryList && 'songs' in libraryList
    ? playlistLayout(libraryList.songs,s=>s.id,player.flow.pairs) : undefined);
  const flowList=$derived.by(():PlaybackList|undefined=>{
    if (section!=='library') return;
    if (libraryTab==='playlists' && player.playlists.current) {
      const {tracks,url,title}=player.playlists.current;
      return {tracks,source:{kind:'playlist',key:url,title}};
    }
    return libraryList;
  });
  const flowChoices=$derived.by(():TrackInfo[]=>{
    if (!flowList) return [];
    if ('songs' in flowList) return songView?.items ?? flowList.songs;
    return playlistLayout(flowList.tracks,t=>t.url,player.flow.pairs).items.map(t=>trackInfo(t));
  });
  function openFlow(item:TrackInfo) {
    const at=flowChoices.findIndex(t=>t.id===item.id);
    if (at<0) player.flow.open(player,item);
    else player.flow.editor={a:item,b:flowChoices[at+1]};
  }
  const looksLikeLink = (value: string) => /^(?:[a-z][\w+.-]*:\/\/|\/\/|(?:(?:m|www|on)\.)?soundcloud\.com\/)/i.test(value.trim());
  let directPage = $derived(catalogPage(query));
  const likeSource=$derived(likesLink(query));
  const transferLink=$derived(likeSource ?? playlistLink(query));
  let isLink = $derived(!!directPage || !!transferLink || looksLikeLink(query));
  const linkedService=$derived(directPage && musicService(directPage));
  const selectedSource=$derived(linkedService || results.source);
  const sourceLabel=$derived(services[selectedSource]);
  const invalidMusicLink=$derived(!transferLink && !directPage && /^(?:https?:\/\/)?(?:music\.(?:yandex\.|youtube\.com)|(?:www\.|m\.)?vk\.(?:com|ru)\/)/i.test(query.trim()));
  let external = $derived(directPage && siteOnly(directPage));
  let webSearch = $derived(!isLink && query.trim() && inBrowser.find(key => key === results.source));
  let missing = $derived(player.missingLink);

  let songList: {reveal:(index:number)=>void};
  function revealCurrent() {
    if (!queueOpen || !player.current) return;
    const row=main.querySelector('#library-content .track.current');
    if (row) row.scrollIntoView({block:'nearest'});
    else songList?.reveal(player.currentIndex);
  }

  function openLibrary(tab:LibraryTab) {
    if (tab==='favorites' && (section==='home'||libraryTab==='playlists')) positions.favorites=0;
    if (tab==='tracks' && libraryTab!=='tracks' && !offlineOnly) {offlineOnly=true; positions.tracks=0;}
    if (tab==='import') positions.import=0;
    if (tab==='playlists' && player.playlists.selected) positions.playlists=0;
    return navigate('library',tab);
  }

  function openPlaylists(url='') {
    if(player.albumSaved?.key===url)player.albumSaved=undefined;
    player.playlists.selected=url;
    positions.playlists=0;
    if(section==='library'&&libraryTab==='playlists')main.scrollTop=0;
    void openLibrary('playlists');
  }
  setContext(playlistNavigation,openPlaylists);
  $effect(()=>{
    const saved=player.albumSaved;
    if(!saved)return;
    const timer=window.setTimeout(()=>player.albumSaved=undefined,6000);
    return ()=>clearTimeout(timer);
  });

  function openPin(key:string){
    if(key==='system:queue')void openLibrary('queue');
    else if(key==='system:favorites')void openLibrary('favorites');
    else if(key==='system:tracks'){
      if(!offlineOnly){offlineOnly=true;positions.tracks=0;if(section==='library'&&libraryTab==='tracks')main.scrollTop=0;}
      void openLibrary('tracks');
    }else openPlaylists(key);
  }

  function createPlaylist(songs:Song[]=[],title=''){
    const shelves=player.playlists.shelves;
    if(!shelves.ready||shelves.saving)return;
    if(!shelves.draft)positions.create=0;
    shelves.begin(songs,title);
    void openLibrary('create');
  }

  function closeCreateTab(){
    if(libraryTab!=='create')return;
    const shelves=player.playlists.shelves;
    if(!shelves.draft?.dirty)shelves.draft=undefined;
    libraryTab='playlists';
  }

  async function noticeSettings(piece:Piece){
    if(document.querySelector('dialog[open]'))return;
    settingsTab='notifications';
    await navigate('settings');
    await tick();
    const target=main.querySelector<HTMLButtonElement>(`.fixedNotice [data-piece=${piece}]`);
    target?.scrollIntoView({block:'center',behavior:'instant'});
    target?.click();
  }

  async function updateSettings() {
    settingsTab='services';
    await navigate('settings');
    await tick();
    main.querySelector('#updates-heading')?.closest('section')?.scrollIntoView({block:'center'});
  }

  async function recentSettings() {
    settingsTab='custom';
    await navigate('settings');
    await tick();
    const input=main.querySelector<HTMLInputElement>('#recent-limit');
    input?.closest('dialog')?.showModal();
    input?.scrollIntoView({block:'center'});
    input?.select();
  }

  function transferPlaylist() {
    if (!transferLink) return;
    player.playlistTransfer.prepare(transferLink.url);
    void openLibrary('import');
  }

  async function showTransfer() {
    await openLibrary('import');
    main.querySelector('.transfer')?.scrollIntoView({block:'nearest'});
  }

  async function showDownload(page:string) {
    const data=player.downloadPage;
    if (!data) return;
    await navigate('search');
    if (section!=='search') return;
    linkGeneration++;
    query=page;
    main.scrollTop=0;
    results.showDownload(page,data);
  }

  function openProfile(id:ProfileService) {
    if (detail?.kind==='service') {
      if (detail.id!==id) history=[...history.slice(0,-1),{kind:'service',id,scroll:0}];
      main.scrollTop=0;
    } else pushDetail({kind:'service',id,scroll:0});
  }

  async function searchProfile(id:ProfileService) {
    if (base!=='search' || isLink) return openSource(id);
    await navigate('search');
    setSource(id);
  }

  async function openSearch() {
    await navigate('search');
    if (section==='search') main.scrollTop=0;
  }

  async function navigate(tab: keyof typeof titles, library?: LibraryTab) {
    if (tab==='settings') {
      if (section!=='settings') pushDetail({kind:'settings',scroll:0});
      return;
    }
    if (section !== tab || (library && library!==libraryTab)) {
      const previous=main.scrollTop;
      if (!detail) positions[scrollKey] = previous;
      if (library!=='create') closeCreateTab();
      for (const entry of history) if (entry.kind==='artist') entry.profile.dispose();
      history=[];
      linkGeneration++;
      clearIntent();
      if (library) libraryTab=library;
      base = tab;
      const destination=scrollKey;
      await tick();
      if (detail || destination!==scrollKey) return;
      const restore=positions[destination] ?? 0;
      if (previous || restore) main.scrollTop = restore;
    }
    if (tab === 'search') {
      searchBox?.focus({ preventScroll: true });
    }
    if (library==='queue') revealCurrent();
  }

  function pushDetail(entry:Detail) {
    clearIntent();
    linkGeneration++;
    if (detail) detail.scroll=main.scrollTop;
    else positions[scrollKey]=main.scrollTop;
    closeCreateTab();
    const stack=history.slice();
    if (stack.length>=12) {
      const oldest=stack.shift();
      if (oldest?.kind==='artist') oldest.profile.dispose();
    }
    history=[...stack,entry];
    main.scrollTop=0;
  }

  function showLyrics() {
    if (section==='lyrics') void back();
    else if (player.current) pushDetail({kind:'lyrics',scroll:0});
  }

  function inspect(item:TrackInfo,fromPlayer=false,playback?:PlaybackList) {
    if (detail?.kind==='track' && detail.item.id===item.id) { main.scrollTop=0; return; }
    const song=player.songById(item.id);
    const list=fromPlayer ? undefined : playback ?? libraryList;
    const play=song===item ? ()=>choose(song,list) : item.cloud && player.canPlay(item.cloud) ? recordingAction(item.cloud,playback) : undefined;
    pushDetail(new TrackView(item,play));
  }

  function openAlbum(card:AlbumCard) {
    openArtist({name:card.artist,image:card.artwork},card);
  }

  function openArtist(artist:Artist, card?:AlbumCard, selected?:CloudTrack) {
    if (!artist.name) return;
    cancelSelection();
    const tracks = [...(selected ? [selected] : []),...player.savedSources(),...results.results.map(row=>row.cloud),
      ...player.songs.flatMap(song=>song.cloud ?? []),...player.ordered.flatMap(song=>song.cloud ?? []),
      ...searchCatalog];
    const localCredits=player.songs.flatMap(song=>song.fileMatch?.tracks.filter(t=>t.artist===artist.name) ?? []);
    const profile = new ArtistProfile(artist,tracks,player.offline,()=>player.autoArchive,
      ()=>player.playbackSource==='all' && player.yandex.musicAccess ? 'yandex' : player.playbackSource,localCredits);
    if (card) void profile.openSearchResult(card);
    else profile.load();
    pushDetail({kind:'artist',profile,scroll:0});
  }

  function showArtist(track:CloudTrack) { openArtist(artistOf(track),undefined,track); }

  async function back() {
    if (!detail) return;
    clearIntent();
    if (profile?.albumId && !profile.standalone) {
      const current=profile;
      current.closeRelease();
      await tick();
      if (profile===current) main.scrollTop=current.albumScroll;
      return;
    }
    profile?.dispose();
    const stack=history.slice(0,-1);
    history=stack;
    const position=stack.at(-1)?.scroll ?? positions[scrollKey] ?? 0;
    await tick();
    if (history===stack) {
      main.scrollTop=position;
      if (section==='search') searchBox?.focus({preventScroll:true});
    }
  }

  function choose(song: Song,list?:PlaybackList) {
    linkGeneration++;
    player.playFrom(song,list);
  }

  function remove(track: CloudTrack) {
    removing = track;
    removeDialog.showModal();
  }

  function cancelSelection() {
    linkGeneration++;
    clearIntent();
    player.missingLink = undefined;
    player.error = '';
    player.failedPage = '';
    player.cancelResolve();
  }

  function resetSearch() {
    cancelSelection();
    searchOrder=libraryOrder=undefined;
    results.reset();
  }

  function liveSearch(text: string) {
    query = text;
    artistListExpanded=false;
    cancelSelection();
    main.scrollTop = 0;
    if (directPage && !external && !player.offline.has(directPage)) results.previewLink(directPage);
    else if (transferLink || looksLikeLink(text) || invalidMusicLink) results.reset();
    else results.run(text);
  }

  function setSource(source: Service) {
    sourceMenu?.hidePopover();
    artistListExpanded=false;
    cancelSelection();
    main.scrollTop = 0;
    if (isLink && source!==linkedService) { query=''; results.reset(); }
    results.choose(source, isLink ? '' : query);
    if (directPage && !external && !player.offline.has(directPage)) results.previewLink(directPage);
    searchBox?.focus({preventScroll:true});
  }

  async function openSource(source:Service) {
    resetSearch();
    query='';
    results.choose(source,'');
    await navigate('search');
    main.scrollTop=0;
  }

  const positionMenu=floatingPanel(()=>sourceButton,'bottom-end',8);

  function searchSite(source: Provider) {
    void browseSource(source,results.matchedTerm || query).catch(error=> player.error = String(error));
  }

  function searchMusic(text:string) {
    results.choose('all','');
    liveSearch(text);
    searchBox?.focus({preventScroll:true});
  }

  async function search(text: string) {
    await navigate('search');
    query = text.trim();
    if (!query || invalidMusicLink) return;
    cancelSelection();
    main.scrollTop = 0;
    if (isLink) {
      if (likeSource || transferLink && transferLink.service!=='yandex') return transferPlaylist();
      const page = directPage;
      if (page) {
        const saved = (player.offline.has(page) || player.audioOverride(page)) && player.songById(page);
        if (saved) { choose(saved,{songs:[saved],source:{kind:'link',title:'По ссылке'}}); return; }
        if (external) return;
        const version = linkGeneration;
        const selection = player.frameKey;
        const rows = await results.link(page);
        if (version !== linkGeneration || section !== 'search' || player.frameKey !== selection || player.serviceDialog || player.audioDialog) return;
        if (results.publication?.collection && visibleResults.length) player.startCollection(visibleResults,{kind:'publication',key:page,title:results.publication.title});
        else if (rows?.length === 1) player.playFrom(rows[0],{tracks:rows,source:{kind:'link',title:'По ссылке'}});
        return;
      }
      results.reset();
      const added = await player.addCloud(query);
      if (added && section === 'search') await openLibrary('queue');
    } else {
      results.run(query,true,results.literal);
    }
  }

  function clearIntent() {
    clearTimeout(hoverTimer);
    clearTimeout(leaveTimer);
    intent = undefined;
  }

  function leaveRow() {
    clearTimeout(hoverTimer);
    clearTimeout(leaveTimer);
    leaveTimer = window.setTimeout(clearIntent, 450);
  }

  function prioritize(track: CloudTrack | undefined, immediate = false) {
    if (!track || hidden) return;
    clearTimeout(hoverTimer);
    clearTimeout(leaveTimer);
    const prepare = () => { intent = track; };
    if (immediate) prepare();
    else hoverTimer = window.setTimeout(prepare, 50);
  }

  function recordingList(track:CloudTrack):PlaybackList {
    if (detail?.kind==='service') return {tracks:profileTracks,source:{kind:'profile',title:`Любимые · ${services[detail.id]}`}};
    if (flowList && 'tracks' in flowList) return flowList;
    if (profile) return profile.collectionFor(track);
    if (results.publication?.collection) return {tracks:visibleResults,source:{kind:'publication',key:directPage,title:results.publication.title}};
    if (isLink) return {tracks:[track],source:{kind:'link',title:'По ссылке'}};
    return {tracks:visibleResults,source:{kind:'search',title:`Поиск · ${results.term}`}};
  }

  function recordingAction(track:CloudTrack,playback?:PlaybackList) {
    const list=playback ?? recordingList(track);
    return ()=>{
      player.error='';
      linkGeneration++;
      if (list.source.kind==='search') results.selected(track);
      player.playFrom(track,list);
    };
  }

  function resultAction(hit: Result, action: 'like' | 'next') {
    player.error = '';
    const song = player.remember(hit.cloud);
    player[action](song.id);
  }

  function shortcut(e: KeyboardEvent) {
    if (e.ctrlKey && !e.altKey && !e.metaKey && !e.isComposing) {
      const step=['Equal','NumpadAdd'].includes(e.code)?1:['Minus','NumpadSubtract'].includes(e.code)?-1:
        ['Digit0','Numpad0'].includes(e.code)?0:undefined;
      if (step!==undefined) {
        e.preventDefault();
        if (!starting && !e.repeat) preferences.setUiScale(step ? preferences.uiScale+step*5 : 100);
        return;
      }
    }
    if (starting) {
      if (e.code==='F5' || (e.ctrlKey && ['KeyR','KeyP','KeyK','KeyF','KeyO'].includes(e.code))) e.preventDefault();
      return;
    }
    if (e.isComposing || (e.target instanceof Element && e.target.closest('select')) || document.querySelector('dialog[open], :popover-open')) return;
    if (player.current && e.ctrlKey && !e.altKey && e.code==='KeyL') {
      e.preventDefault();
      if (!e.repeat) showLyrics();
      return;
    }
    if (e.target instanceof HTMLElement && e.target.closest('[role=tablist]') && !e.altKey &&
        ['ArrowLeft','ArrowRight','Home','End','Space','Enter'].includes(e.code)) return;
    if (detail && (e.code==='Escape' || (e.altKey && e.code==='ArrowLeft'))) {
      e.preventDefault();
      if (section==='artist' && profile?.filter && !profile.album && profile.tab==='Треки' && e.target instanceof HTMLInputElement) profile.filter='';
      else void back();
      return;
    }
    if (e.code === 'F6' && !e.ctrlKey && !e.altKey) {
      e.preventDefault();
      if (e.repeat) return;
      keyboardNavigation = !keyboardNavigation;
      if (keyboardNavigation) {
        const pin=document.querySelector<HTMLButtonElement>('header .pins [aria-selected=true]');
        (pin??nav.querySelector<HTMLButtonElement>('[aria-current=page]')??nav.querySelector('button'))?.focus();
      }
      else if (document.activeElement instanceof HTMLElement) document.activeElement.blur();
      return;
    }
    if (e.code === 'Tab' && !keyboardNavigation && !forcedColors.matches && !e.ctrlKey && !e.altKey && !(section==='library'&&libraryTab==='create')) {
      e.preventDefault();
      return;
    }
    if (e.code === 'F5' || (e.ctrlKey && ['KeyR', 'KeyP'].includes(e.code))) {
      e.preventDefault();
      return;
    }
    if (e.ctrlKey && ['KeyK', 'KeyF', 'KeyO'].includes(e.code)) {
      e.preventDefault();
      if (e.code === 'KeyO') player.addFiles();
      else void openSearch();
      return;
    }
    if ((e.code==='Escape'||(e.altKey&&e.code==='ArrowLeft')) && section==='library') {
      e.preventDefault();
      if(libraryTab!=='playlists'||player.playlists.selected)openPlaylists();
      else void navigate('home');
      return;
    }
    if (e.code === 'Escape') {
      if (section === 'search' && results.term) resetSearch();
      else navigate('home');
    }
    if (e.ctrlKey || e.altKey || e.metaKey || e.defaultPrevented) return;
    if (e.target instanceof HTMLTextAreaElement || e.target instanceof HTMLInputElement && (e.target.type === 'text' || e.target.type === 'number' || e.code.startsWith('Arrow') || e.code==='Space')) return;
    if (e.code === 'Space' && e.target instanceof HTMLButtonElement && (keyboardNavigation || forcedColors.matches || e.target.closest('.composer,.settingsPage'))) return;
    if (e.code==='Digit1') void navigate('home');
    if (e.code==='Digit2') openPlaylists();
    if (e.code==='Digit3') void openLibrary('favorites');
    if (e.code==='Digit4') void openLibrary('queue');
    if (e.code==='Digit5') void navigate('settings');
    if (e.code === 'Space') {
      e.preventDefault();
      if (!e.repeat) player.toggle();
    }
    if (e.code === 'ArrowLeft' || e.code === 'ArrowRight') player.skip(e.code === 'ArrowRight' ? 1 : -1);
    if (e.code === 'KeyM') player.mute();
  }

  function visibilityChanged() {
    hidden=document.hidden;
    if (hidden) clearIntent();
    else player.resumeWaveform();
    publishVisible();
  }

  let previousResize=-Infinity, resizeEnd:number|undefined;
  function resizeWindow() {
    const now=performance.now();
    if (now-previousResize<110 || resizeEnd!==undefined) {
      const root=document.documentElement;
      if (resizeEnd===undefined) root.dataset.resizing='';
      clearTimeout(resizeEnd);
      resizeEnd=window.setTimeout(()=>{
        delete root.dataset.resizing;
        resizeEnd=undefined;
      },130);
    }
    previousResize=now;
  }

  $effect(()=>{
    if (!player.playing || player.busy || player.widgetId) return;
    let stopped=false;
    function delay() {
      const remaining=player.duration-player.position;
      const mix=player.nextFlow && player.nextFlow.start-player.position;
      if (player.duration>0 && (remaining<400 || (mix!==undefined && Math.abs(mix)<400))) return 20;
      if (hidden && noticeActive) return 250;
      if (hidden) return remaining>1500 && (mix===undefined || mix>1500) ? 1000 : 250;
      return player.overlap || section==='lyrics' ? 50 : 250;
    }
    async function poll() {
      await player.poll();
      if (!stopped) timer=window.setTimeout(poll,delay());
    }
    let timer=window.setTimeout(poll,hidden ? untrack(delay) : 0);
    return ()=>{stopped=true;clearTimeout(timer);};
  });

  onMount(() => {
    const reduce=matchMedia('(prefers-reduced-transparency: reduce), (forced-colors: active)');
    const syncTransparency=()=>{preferences.reduced=reduce.matches;};
    syncTransparency();
    reduce.addEventListener('change',syncTransparency);
    let disposed = false;
    const finish=()=>{
      if (disposed || !starting) return;
      clearTimeout(deadline);
      starting=false;
    };
    const deadline=window.setTimeout(()=>{
      void startupProgress.set(1,{duration:0});
      finish();
    },2500);
    const artwork=main.querySelector<HTMLImageElement>('.heroBg')?.decode() ?? Promise.resolve();
    const fonts=document.fonts.load('700 1rem Manrope','Sealify Медиатека');
    const tasks=[preferences.load(),player.flow.load(),player.restore(),fonts,artwork];
    let completed=0;
    const advance=()=>{
      completed++;
      if (disposed || !starting || !preferences.ready) return;
      const filled=startupProgress.set(completed/tasks.length,{
        duration:speed ? (from,to)=>Math.max(100,(to-from)*Math.min(800,56000/speed)) : 0,
      });
      if (completed===tasks.length) void filled.then(finish);
    };
    for (const task of tasks) void task.then(advance,advance);
    const buttons=Array.from(nav.querySelectorAll('button'));
    const resizeNav=new ResizeObserver(()=>{
      const bounds=buttons.map(button=>({left:button.offsetLeft,width:button.offsetWidth}));
      if (bounds.some((b,i)=>b.left!==tabBounds[i]?.left || b.width!==tabBounds[i]?.width)) tabBounds=bounds;
    });
    resizeNav.observe(nav);
    for(const button of buttons) resizeNav.observe(button);
    return () => {
      disposed = true;
      player.files.links.enable(false);
      player.playlistTransfer.reset();
      resizeNav.disconnect();
      clearTimeout(resizeEnd);
      delete document.documentElement.dataset.resizing;
      clearTimeout(deadline);
      observer.disconnect(); clearTimeout(viewportTimer); resetSearch(); reduce.removeEventListener('change',syncTransparency);
    };
  });
</script>

<svelte:document onvisibilitychange={visibilityChanged} />
<svelte:window onkeydown={shortcut} onresize={resizeWindow}
  oncontextmenu={e => { if (!(e.target instanceof HTMLTextAreaElement || e.target instanceof HTMLInputElement && e.target.type === 'text')) e.preventDefault(); }} />

{#if starting}
  <Startup icon={appIcon} {speed} {brand} volume={player.volume} progress={startupProgress.current} />
{/if}
<MusicDrop {player} show={()=>{void openLibrary('import');main.scrollTop=0;}} />

<header class={{keyboardNavigation,starting}} data-tauri-drag-region="deep">
  <button bind:this={brand} class="brand" inert={starting} aria-label="Sealify" {@attach logoTap(()=>hidden ? 0 : player.volume)}
    onclick={() => navigate('home')}><img src={appIcon} alt="" /><span>sealify</span></button>
  <nav bind:this={nav} inert={starting} aria-label="Разделы">
    {#each tabs as tab, i}
      <button id={tab==='library'?'library-playlists':undefined} aria-current={activeTab === tab ? 'page' : undefined} onclick={() => tab==='library'?openPlaylists():navigate(tab)} title="{titles[tab]} · {tab==='settings' ? 5 : i+1}">{titles[tab]}</button>
    {/each}
    <i style:transform={selected ? `translateX(${selected.left}px) scaleX(${selected.width/64})` : undefined} class={{hidden:!selected}}></i>
  </nav>
  <div class="tools">
    <PinnedPlaylists {player} {starting} current={currentPin} open={openPin} />
    <TransferTabs {player} {showTransfer} {showDownload} />
    {#if !starting && updates.label}
      <button class="updateBadge" title={updates.label} aria-label={updates.label} onclick={updateSettings}>
        <CircleArrowUp /><span>{updates.status?.ready ? 'Готово' : updates.status?.progress!=null ? `${updates.status.progress}%` : 'Обновление'}</span>
      </button>
    {/if}
    <button class={['search','searchSurface','glassTile', {active: activeTab === 'search'}]} inert={starting} aria-label="Поиск" title="Поиск · Ctrl+K" onclick={openSearch}><Search /><span>Поиск</span><kbd>Ctrl K</kbd></button>
    <WindowTools {player} {preferences} {speed} />
  </div>
</header>

<dialog class="removeCopy" bind:this={confirmDialog} aria-labelledby="confirm-title" oncancel={()=>player.confirmation=undefined}>
  <h2 id="confirm-title">Сохранить из Internet Archive?</h2>
  {#if player.confirmation}
    {const plan=$derived(player.confirmation)}
    <p>{plan.title} · Файлов: {plan.tracks.length}</p>
    <p>Загрузивший файлы пользователь указал Public Domain Mark. Эта отметка не подтверждает права на музыку. Сохраняйте только записи, которые вы вправе скачать.</p>
    <p><button class="minor" onclick={()=>plan.item && void viewPage(plan.item).catch(e=>player.error=String(e))}>Проверить источник <ExternalLink /></button></p>
    <button class="solid" onclick={()=>player.confirmation=undefined}>Отмена</button>
    <button class="minor" onclick={()=>void player.downloadPlan(plan)}>Подтверждаю право скачать</button>
  {/if}
</dialog>

<dialog class="removeCopy" bind:this={localDialog} aria-labelledby="local-title">
  <h2 id="local-title">Удалить трек из Sealify?</h2>
  <p>{removingLocal?.title}</p>
  <p>Копия, лайк и запись в очереди будут удалены. Исходный файл останется на месте.</p>
  <button class="solid" onclick={()=>localDialog.close()}>Отмена</button>
  <button class="minor" onclick={()=>{if (removingLocal) void player.forgetLocal(removingLocal); localDialog.close();}}>Удалить из Sealify</button>
</dialog>

<dialog class="removeCopy" bind:this={removeDialog} aria-labelledby="remove-title">
  <h2 id="remove-title">Удалить копию из Sealify?</h2>
  <p>{removing?.title}</p>
  <p>Лайк и исходный файл сохранятся.{#if removing && !removing.fromLikes && (removing.access==='rss' || player.autoArchive && (removing.catalog?.provider==='archive' || player.copySources.get(removing.url)?.catalog?.provider==='archive'))} При следующем прослушивании доступный MP3 скачается снова.{/if}</p>
  <button class="solid" onclick={() => removeDialog.close()}>Отмена</button>
  <button class="minor" onclick={() => { if (removing) void player.removeCopy(removing); removeDialog.close(); }}>Удалить копию</button>
</dialog>

<svg class="rowSymbols" aria-hidden="true">
  <defs>
    <Disc id="row-disc" /><Play id="row-play" fill="inherit" />
    <Check id="row-check" /><Heart id="row-heart" fill="inherit" />
    <ListPlus id="row-next" /><Ellipsis id="row-more" />
  </defs>
</svg>

{#snippet rowIcon(name:'disc'|'play'|'check'|'heart'|'next'|'more')}
  <svg viewBox="0 0 24 24" fill="none" aria-hidden="true"><use href="#row-{name}" /></svg>
{/snippet}

{#snippet trackLead(item:TrackInfo,index:number,play:()=>void,playback?:PlaybackList)}
  {const active=$derived(player.current?.id===item.id)}
  {const playing=$derived(active && player.playing)}
  {const track=$derived(item.cloud)}
  {const audio=$derived(track && !track.fromLikes ? player.audioOverride(item.id) ?? (active ? player.playingSource : undefined) : undefined)}
  {const effect=$derived(modification(item,track))}
  {const action=$derived(active && player.busy ? 'Отменить загрузку' : playing ? 'Пауза' : 'Слушать')}
  <button class="trackPlay" title={action} aria-label="{action}: {item.title}" onclick={play}
    onpointerenter={()=>prioritize(track)} onpointerleave={leaveRow} onfocus={()=>prioritize(track)} onblur={leaveRow}
    onpointerdown={()=>prioritize(track,true)}>
    <span class="num">
      {#if active && player.busy}<LoaderCircle class="spin" />
      {:else if playing}<PlayingMeter />
      {:else if track?.access==='unavailable' && !player.canPlay(track)}<CloudOff />
      {:else}{String(index+1).padStart(2,'0')}{/if}
    </span>
    <span class="thumb trackCover">
      {@render rowIcon('disc')}
      {#key item.artwork}
        <img alt="" loading="lazy" decoding="async" fetchpriority="low" referrerpolicy="no-referrer" {...trackImage(item.id,item.artwork,'thumb',item.embeddedArtwork)} />
      {/key}
      <span>{#if playing}<Pause />{:else}{@render rowIcon('play')}{/if}</span>
    </span>
  </button>
  <button class="trackName text" onclick={()=>inspect(item,false,playback)} title={item.title}
    aria-label={`О треке: ${item.title}${effect ? ` · Изменённая версия: ${effect}` : ''}`}
    data-source={audio ? sourceOf(audio) : player.copySources.get(item.id)?.catalog?.provider ?? track?.editionFile?.catalog?.provider ?? track?.catalog?.provider ?? (track ? 'soundcloud' : 'local')}>
    <TrackTitle {item} {effect} />
  </button>
{/snippet}

{#snippet moreTrack(item:TrackInfo)}
  <button class="icon trackMore" title="Меню трека" aria-label="Меню трека: {item.title}" aria-controls="track-menu" aria-haspopup="menu"
    onclick={e=>trackMenu.open(e,item)}>{@render rowIcon('more')}</button>
{/snippet}

{#snippet homeRow(song:Song,index:number,playback:PlaybackList)}
  {const liked=$derived(player.liked.has(song.id))}
  {const artist=$derived(song.cloud ?? song.fileMatch?.profile)}
  {const shelves=$derived(player.playlists.shelves)}
  <div class={['track','homeRow',{current:song.id===player.current?.id}]} role="group" aria-label={song.title}
    {@attach observeTrack(player.current ? song.cloud : undefined)} oncontextmenu={e=>trackMenu.open(e,song,playback)}>
    <div class="trackLead">
      {@render trackLead(song,index,()=>choose(song,playback),playback)}
      {#if artist && song.artist}
        <button class="artistLink" title="Профиль: {song.artist}" onclick={()=>showArtist(artist)}>{artistLabel(song.artist,artist)}</button>
      {:else}
        <span class="artistLink">{artistLabel(song.artist)}</span>
      {/if}
    </div>
    <time>{song.durationMs ? formatTime(song.durationMs) : '—:—'}</time>
    <button class={['icon',{liked}]} aria-pressed={liked} aria-label="Любимые в Sealify" title={liked?'Убрать лайк':'Поставить лайк'} onclick={()=>player.like(song.id)}>{@render rowIcon('heart')}</button>
    {#if !song.cloud?.fromLikes}
      <button class="icon" title="Добавить в плейлист" aria-label="Добавить в плейлист: {song.title}" disabled={!shelves.ready||shelves.saving}
        onclick={()=>shelves.editor={title:'',songs:[song],pick:true}}><Plus /></button>
    {/if}
    <button class="icon trackMore" title="Меню трека" aria-label="Меню трека: {song.title}" aria-controls="track-menu" aria-haspopup="menu"
      onclick={e=>trackMenu.open(e,song,playback)}>{@render rowIcon('more')}</button>
  </div>
{/snippet}

{#snippet playlistAlbum(album?:string)}
  {#if playlistOpen}<span class="playlistAlbum" title={album} dir="auto">{album ?? ''}</span>{/if}
{/snippet}

{#snippet rows(tracks: (Song|string)[])}
  {const view=$derived(songView?.items ?? tracks)}
  {const links=$derived(songView?.links ?? queueLinks)}
  <TrackWindow items={view} keyOf={item=>typeof item==='string' ? item : item.id} compact {links} bind:this={songList}>
    {#snippet children(item,i,playback)}
    {const song=$derived(typeof item==='string' ? player.songById(item)! : item)}
    {const liked=$derived(player.liked.has(song.id))}
    <div class={['track', {current: song.id === player.current?.id}]} role="group" aria-label={song.title} {@attach observeTrack(section==='home' && !player.current ? undefined : song.cloud)} oncontextmenu={e=>trackMenu.open(e,song)}>
      <div class="trackLead">
      {@render trackLead(song,i,()=>choose(song,playback ?? libraryList),playback)}
      {#if song.cloud && song.artist}
        <button class="artistLink" title="Профиль: {song.artist}" onclick={() => song.cloud && showArtist(song.cloud)}>{artistLabel(song.artist,song.cloud)}</button>
      {:else if song.fileMatch?.profile && section!=='artist'}
        {const profile=$derived(song.fileMatch.profile)}
        {const origin=$derived(song.fileInfo?.origin)}
        <button class="artistLink matchedArtist" title="Профиль: {song.artist}" onclick={()=>showArtist(profile)}>
          {#if origin}<PlatformLogo source={origin.provider} />{/if}
          {#each song.fileMatch.tracks.filter(t=>sourceOf(t)!==origin?.provider).slice(0,2) as link}
            <PlatformLogo source={sourceOf(link)} />
          {/each}
          <span>{artistLabel(song.artist)}{#if song.album}<span class="inlineAlbum"> · {song.album}</span>{/if}</span>
        </button>
      {:else}
        {const origin=$derived(song.fileInfo?.origin)}
        <span class="artistLink">{#if origin}<PlatformLogo source={origin.provider} /> {/if}{artistLabel(song.artist)}{#if song.album}<span class="inlineAlbum"> · {song.album}</span>{/if}</span>
      {/if}
      </div>
      {@render playlistAlbum(song.album || song.cloud?.albumTitle || song.fileInfo?.album)}
      <PlayCount {player} id={song.id} popularity={section==='search' ? libraryResults.popularity : undefined} />
      {#if song.cloud?.catalog?.license}
        <button class="minor license" title="Открыть условия лицензии" onclick={() => void viewPage(song.cloud!.catalog!.license!).catch(e => player.error=String(e))}>{credit(song.cloud)}</button>
      {/if}
      {#if song.local!==undefined && section==='library' && !queueOpen}
        {#if playlistOpen}<span class="playlistSource">{song.fileInfo?.origin ? services[song.fileInfo.origin.provider] : 'На компьютере'}</span>{/if}
        <button class="minor queued" title="Управление импортированной копией" disabled={!!player.importing || !!player.removingLocal}
          onclick={()=>{removingLocal=song;localDialog.showModal();}}>{@render rowIcon('check')}Офлайн</button>
      {:else if song.cloud && (!queueOpen || player.saving.has(song.id))}
        <Download {player} track={song.cloud} {remove} playlist={playlistOpen} />
      {:else if queueOpen && player.current?.id===song.id}
        <small class="source queueState">{player.busy ? 'Загрузка…' : player.paused ? 'На паузе' : player.playing ? 'Сейчас играет' : 'Выбрано'}</small>
      {:else if queueOpen && player.manual.includes(song.id)}
        <small class="source queued">{player.manual[0]===song.id && !player.repeat ? 'Далее · вручную' : 'Вручную'}</small>
      {:else if queueOpen && !player.repeat && player.upcoming[0]?.id === song.id}
        <small class="source" title="Предзагрузка начала трека в память">
          {#if player.isPrepared(song)}<span class="queued">Далее · в памяти</span>
          {:else if song.cloud?.widgetId && player.usesWidget(song.cloud) && player.online.frames.get(song.cloud.widgetId)?.ready}
            <span class="queued" title="Плеер SoundCloud подготовлен. Нужен интернет">Далее · готово</span>
          {:else}Далее{/if}
        </small>
      {:else}
        {const pinned=$derived(song.cloud && !song.cloud.fromLikes ? player.audioOverride(song.id) : undefined)}
        <small class="source">{#if pinned}<PlatformLogo source={sourceOf(pinned)} /> {sourceName(pinned)}{:else if player.offline.has(song.id)}Офлайн{:else if song.cloud}<PlatformLogo source={sourceOf(song.cloud)} /> {sourceName(song.cloud)}{:else}На компьютере{/if}</small>
      {/if}
      <button class={['icon', {liked}]} aria-pressed={liked} title="Любимые в Sealify" aria-label="Любимые в Sealify" onclick={() => player.like(song.id)}>{@render rowIcon('heart')}</button>
      <time>{song.durationMs ? formatTime(song.durationMs) : '—:—'}</time>
      <button class="icon" aria-label="Слушать следующим" title="Слушать следующим" disabled={song.id === player.current?.id || (!!song.cloud && !player.canPlay(song.cloud))} onclick={() => player.next(song.id)}>{@render rowIcon('next')}</button>
      {@render moreTrack(song)}
    </div>
    {const target=$derived(!playback && links?.target(i))}
    {const to=$derived(target && player.songById(target))}
    {#if to}<FlowLink {player} from={song} {to} adjacent={!queueOpen || player.queue[i+1]===to.id} />{/if}
    {/snippet}
  </TrackWindow>
{/snippet}

{#snippet resultRow(hit: Result, index: number, active: boolean, liked: boolean, next: boolean, playback?:PlaybackList, display?:Credit, row?:Listing)}
  {const inAlbum=$derived(section==='artist' && !!profile?.album)}
  {const cover=$derived(inAlbum && display ? profile?.editionArt ?? hit.cloud.artwork : hit.cloud.artwork)}
  {const item=$derived(trackInfo(hit.cloud,display,cover,row))}
  {const byline=$derived(artistLabel(item.artist,hit.cloud))}
  <div class={['track', 'hit', {current: active}]} role="group" aria-label={item.title} {@attach observeTrack(hit.cloud)} oncontextmenu={e=>trackMenu.open(e,item)}>
    <div class="trackLead">
    {@render trackLead(item,index,recordingAction(hit.cloud,playback),playback)}
    {#if section==='artist' || !hit.cloud.artist}
      <span class="artistLink">{byline}</span>
    {:else}
      <button class="artistLink" title="Профиль: {item.artist}" onclick={() => showArtist(hit.cloud)}>{byline}{#if !playlistOpen && !hit.cloud.catalog && hit.cloud.access!=='widget' && (linkedService || results.source !== 'soundcloud')} · SoundCloud{/if}</button>
    {/if}
    </div>
    {@render playlistAlbum(hit.cloud.albumTitle)}
    <PlayCount {player} id={hit.url} popularity={section==='search' ? resultView.popularity : undefined} />
    {#if hit.cloud.catalog?.license}
      <button class="minor license" title="Открыть условия лицензии" onclick={() => void viewPage(hit.cloud.catalog!.license!).catch(e => player.error=String(e))}>{credit(hit.cloud)}</button>
    {/if}
    {#if active && player.duration && !player.audioOverride(item.id)}<time>{formatTime(player.duration)}</time>{:else if item.durationMs}<time>{formatTime(item.durationMs)}</time>{:else if playlistOpen}<time>—:—</time>{/if}
    <Download {player} track={hit.cloud} {remove} {inAlbum} playlist={playlistOpen} />
    <button class={['icon', {liked}]} aria-pressed={liked} title="Любимые в Sealify" aria-label="Любимые в Sealify" onclick={() => resultAction(hit, 'like')}>{@render rowIcon('heart')}</button>
    <button class={['icon', {queued: next}]} aria-label="Слушать следующим" title={next ? 'Следующий в очереди' : 'Слушать следующим'} disabled={active || !player.canPlay(hit.cloud)} onclick={() => resultAction(hit, 'next')}>
      {#if next}{@render rowIcon('check')}{:else}{@render rowIcon('next')}{/if}
    </button>
    {@render moreTrack(item)}
  </div>
{/snippet}

{#snippet musicRow(track: CloudTrack, index:number, playback?:PlaybackList, display?:Credit, row?:Listing)}
  {@render resultRow({url:track.url,title:track.title,handle:'',cloud:track},index,player.current?.id===track.url,
    player.liked.has(track.url),!player.repeat && (player.upcoming[0]?.id ?? (!player.current ? player.queue[0] : null)) === track.url,playback,display,row)}
{/snippet}

<main bind:this={main} inert={starting} aria-busy={starting} class={{home:section==='home'}}>
  {#key detail ?? section}
    <div class={['view','appear',{lyricsView:section==='lyrics',homeWithRecent:section==='home'&&recent.length>0}]}>
      {#if section==='lyrics' && player.current}
        {#key player.current.id}
          <LyricsPage {player} song={player.current} {back} {from} {showArtist} {speed} sleeveIntensity={preferences.value.sleeveIntensity}
            sync={!preferences.value.disableLyricsSync} restoreRepeats={!preferences.value.disableLyricRepeats} />
        {/key}
      {:else if detail?.kind==='track'}
        <TrackPage {player} view={detail} {back} {from} {showArtist} {showLyrics} />
      {:else if detail?.kind==='service'}
        <ServiceProfile {player} service={detail.id} favorites={profileTracks} {back} {from} openSource={searchProfile} {musicRow} />
      {:else if section==='recent'}
        <RecentPage {player} songs={recent} source={recentSource} album={recentAlbum} {back} {from} {rows} settings={recentSettings} />
      {:else if section === 'home'}
        <HomeHero {player} {quotes} {openSearch} />
        {#if !starting}
          <HomeCollections {player} {openPlaylists} {createPlaylist} {homeRow} {recentSource}
            openLikes={()=>openLibrary('favorites')} openRecent={album=>pushDetail({kind:'recent',album,scroll:0})} />
        {/if}
      {:else if section==='artist' && profile}
        {#key profile}
          <ArtistPage {profile} {player} {main} {back} {musicRow} {inspect} {prioritize} {leaveRow} clear={clearIntent} {from} {openAlbum} {artistFiles} {rows} />
        {/key}
      {:else if section === 'search'}
        <form class="find" onsubmit={e => { e.preventDefault(); search(query); }}>
          <Search />
          <input bind:this={searchBox} value={query} type="text" autocomplete="off" spellcheck="false" maxlength="512"
            oninput={e => { if (!(e instanceof InputEvent && e.isComposing)) liveSearch(e.currentTarget.value); }}
            oncompositionend={e => liveSearch(e.currentTarget.value)}
            aria-label="Поиск музыки" placeholder="Трек, исполнитель или ссылка" />
          <button class="sourcePicker glassTile" bind:this={sourceButton} type="button" title="Выбрать источник" aria-label="Источники музыки" popovertarget="source-menu">
            {#if selectedSource==='all'}<AudioLines />{:else}<PlatformLogo source={selectedSource} />{/if}{sourceLabel} <span class="chevron" aria-hidden="true">▾</span>
          </button>
          {#if query}
            <button type="button" class="icon" aria-label="Очистить" onclick={() => { query = ''; resetSearch(); searchBox?.focus(); }}><X /></button>
          {/if}
          {#if isLink && !likeSource && (!transferLink || transferLink.service==='yandex') && !external && !invalidMusicLink && !(linkedService && results.error)}
            <button class="solid" type="submit" disabled={player.resolving || !!results.publication && !results.loading && !results.results.length}>
              {#if player.resolving}<LoaderCircle class="spin" />Загрузка{:else}<Play />{results.publication?.collection ? 'Слушать всё' : 'Слушать'}{/if}
            </button>
          {/if}
        </form>
        <div id="source-menu" class="glassPopup" {@attach glassLens} {@attach positionMenu} bind:this={sourceMenu} popover="auto">
          {#each providers as source}
            <button type="button" data-service={source} aria-pressed={selectedSource===source} onclick={() => setSource(source)}>
              <span class="sourceMark" aria-hidden="true">{#if source==='all'}<AudioLines />{:else}<PlatformLogo {source} />{/if}</span>
              {services[source]}
              {#if selectedSource===source}<Check />{:else if preferences.searchSource===source}<small>По умолчанию</small>{:else if source==='vk'}<small>Из плейлистов</small>{/if}
            </button>
          {/each}
        </div>
        {#if !isLink && results.typed && results.matchedTerm!==results.typed}
          <div class="searchCorrection">
            <span>Поиск по запросу «<bdi>{results.matchedTerm}</bdi>»</span>
            <button class="minor" onclick={()=>{results.run(query,true,true);searchBox?.focus({preventScroll:true});}}>Искать как введено</button>
          </div>
        {/if}
        {#if transferLink}
          <button class="minor" onclick={transferPlaylist}>{likeSource ? 'Перенести лайки' : 'Перенести плейлист'} · {services[transferLink.service]} <ArrowRight /></button>
        {/if}
        {#if results.artists.length && !isLink}
          <section aria-label="Исполнители" class="artistResults">
            <div class="sectionHead"><h2>Исполнители</h2>
              {#if results.artists.length>featuredArtists.length}
                <button class="minor" aria-expanded={artistListExpanded} onclick={()=>artistListExpanded=!artistListExpanded}>{artistListExpanded ? 'Свернуть' : `Все · ${results.artists.length}`} <ArrowRight /></button>
              {/if}
            </div>
            <div class="artistCards">
              {#each artistListExpanded ? results.artists : featuredArtists as artist (artistKey(artist))}
                <button class="artistCard glassTile" title={artist.name} aria-label="Открыть профиль: {artist.name}" onclick={()=>openArtist(artist)}>
                  <span class="portrait">{artist.name.slice(0,1)}{#if artist.image}<img src={artist.image} alt="" referrerpolicy="no-referrer" onerror={e=>e.currentTarget.setAttribute('hidden','')} />{/if}</span>
                  <span class="text"><strong>{artistLabel(artist.name,artist.handle)}</strong><small>{artist.handle ? `@${artist.handle}` : artist.genre ?? 'Исполнитель'}{artist.namesake && !artist.handle && artist.id ? ` · №${artist.id}` : ''}</small></span>
                </button>
              {/each}
            </div>
          </section>
        {/if}
        {#if results.albumHits.length}
          <section aria-label="Альбомы">
            <div class="sectionHead"><h2>Альбомы</h2></div>
            <AlbumResults items={results.albumHits} {openAlbum} {player} />
          </section>
        {/if}
        {#if results.yandexAlbums.length}
          <section aria-label="Альбомы Яндекс Музыки">
            <div class="sectionHead"><h2>Альбомы · Яндекс Музыка</h2></div>
            <div class="artistCards">
              {#each results.yandexAlbums as album (album.id)}
                <div class="albumResult">
                  <button class="artistCard glassTile" title={album.title} onclick={()=>liveSearch(album.url)}>
                    <Disc /><span class="text"><TrackTitle item={album} /></span>
                  </button>
                  <AlbumPlaylistButton {player} item={albumRef({page:album.url,title:album.title,artist:'',date:''})} />
                </div>
              {/each}
            </div>
          </section>
        {:else if results.albumError}<p class="hint" role="status">Альбомы Яндекс Музыки: {results.albumError}</p>{/if}
        {#if invalidMusicLink}
          <p class="hint" role="status">Не удалось распознать ссылку. Скопируйте публичную ссылку из меню «Поделиться».</p>
        {:else if results.publication}
          <MusicPage data={results.publication} {results} {musicRow} {inspect} {player} {preferences} search={searchMusic} />
        {:else if results.term}
          <section aria-label="Результаты поиска" aria-busy={results.loading}>
            <div class="sectionHead">
              <h2>Треки {#if visibleResults.length}<span class="count">{visibleResults.length}</span>{/if}</h2>
              {#if (visibleResults.length>1 || searchOrder) && !isLink}
                <TrackSort bind:order={searchOrder} ready={player.counts.ready} defaultLabel="По совпадению" />
              {/if}
              {#if webSearch && !results.loading && !results.results.length}
                <button class="minor" onclick={() => webSearch && searchSite(webSearch)}>Найти на {services[webSearch]} <ExternalLink /></button>
              {:else if results.loading}<LoaderCircle class="spin" />{/if}
            </div>
            {#if !isLink}<PopularityBar bind:order={searchOrder} view={resultView.popularity} loading={results.loading} />{/if}
            {#if results.term.startsWith('@') && results.artists.length && !totalTracks && !results.loading}
              <p class="hint" role="status">Откройте профиль исполнителя выше, чтобы посмотреть альбомы и треки SoundCloud.</p>
            {:else if results.suggestionsForPlayer.length && !results.results.length}
              <p class="hint" role="status">{results.loading ? 'Проверяем полные записи…' : 'Выберите запись, чтобы проверить другие источники или открыть плеер площадки.'}</p>
            {:else if !results.results.length && results.artists.length}
              <p class="hint" role="status">{results.loading ? 'Ищем треки…' : 'Откройте профиль исполнителя, чтобы посмотреть треки и релизы.'}</p>
            {:else if !results.results.length && results.albumHits.length}
              <p class="hint" role="status">{results.loading ? 'Ищем треки…' : 'Откройте альбом выше, чтобы посмотреть треклист.'}</p>
            {:else if !results.results.length && shown.length && !isLink && !webSearch}
              <p class="hint" role="status">{results.loading ? 'Ищем ещё в каталогах…' : results.error || 'Совпадения в медиатеке показаны ниже.'}</p>
            {:else if results.loading && !results.results.length}
              <p class="loading" role="status"><LoaderCircle class="spin" /> Ищем доступные треки…</p>
            {:else if results.error && !results.results.length}
              <div class="empty" role="alert">
                <p>{results.error}</p>
                {#if directPage}
                  {#if linkedService}<button class="minor" onclick={()=>void results.link(directPage!)}>Повторить</button>{/if}
                  {#if servicePlayer(directPage)}<button class="minor" onclick={()=>player.showPlayers(directPage)}>Плеер площадки</button>{/if}
                  <button class="solid" onclick={() => directPage && void viewPage(directPage).catch(e=>player.error=String(e))}>Открыть на сайте <ExternalLink /></button>
                {:else}
                  <button class="solid" onclick={() => search(query)}>Повторить поиск</button>
                {/if}
              </div>
            {:else if webSearch && !results.results.length}
              <p class="hint">{webSearch==='vk' ? 'В открытых и сохранённых плейлистах VK совпадений нет. Вставьте ссылку на публичный плейлист или поищите на сайте.' : `Не нашли доступную запись. Попробуйте вставить ссылку из ${services[webSearch]}.`}</p>
              <button class="minor" onclick={()=>searchMusic(query)}>Искать во всех источниках <ArrowRight /></button>
            {:else if !results.results.length}
              <div class="empty" role="status"><SearchX /><h2>Нет доступных записей</h2><p>Попробуйте другое название или добавьте свой аудиофайл.</p></div>
            {:else}
              <TrackWindow items={visibleResults} keyOf={track=>track.url} children={musicRow} />
            {/if}
            {#if results.suggestionsForPlayer.length}
              <div class="sectionHead"><h2>На других площадках</h2></div>
              {#each results.suggestionsForPlayer as row (row.url)}
                <div class="track playerSuggestion">
                  <button class="text" onclick={()=>liveSearch(row.url)} title="Проверить другие источники">
                    <TrackTitle item={row} /><small>{artistLabel(row.artist)}</small>
                  </button>
                  {#if row.durationMs}<time>{formatTime(row.durationMs)}</time>{/if}
                  <button class="minor" onclick={()=>player.showPlayers(row.url,row)}><PlatformLogo source={sourceOf(row)} />{sourceName(row)}</button>
                </div>
              {/each}
            {/if}
          </section>
        {:else}
          {#if player.resolving}<p class="hint">Получаем информацию о треке…</p>
          {:else if isLink && missing}
            {#if !player.offline.has(missing.url)}
              <p class="hint">Гостевой плеер недоступен. Откройте трек в окне SoundCloud.</p>
              <button class="minor" onclick={()=>void openSite(missing.url).catch(e=>player.error=String(e))}><Cloud />Открыть трек в SoundCloud</button>
            {/if}
            {@render resultRow({url:missing.url, title:missing.title, handle:missing.artist, cloud:missing}, 0, player.current?.id === missing.url, player.liked.has(missing.url), false)}
          {:else if likeSource || transferLink && transferLink.service!=='yandex' || external && directPage}
            <p class="hint">{transferLink ? 'Откройте импорт, чтобы проверить треки и подтвердить перенос в медиатеку.' : 'Для поиска в Sealify введите имя исполнителя и название трека.'}</p>
            {#if servicePlayer(directPage)}<button class="minor" onclick={()=>player.showPlayers(directPage)}>Плеер площадки</button>{/if}
            {#if directPage}<button class="minor" onclick={() => directPage && void viewPage(directPage).catch(e=>player.error=String(e))}>Открыть на сайте <ExternalLink /></button>{/if}
          {:else if isLink}<p class="hint">Нажмите «Слушать», чтобы открыть трек или альбом.</p>
          {:else if !query.trim()}
            {#if results.source==='vk'}
              <p class="hint">Вставьте публичную ссылку на плейлист или трек VK Музыки. Поиск по названию учитывает открытые и сохранённые плейлисты.</p>
              <button class="minor" onclick={()=>liveSearch('https://vk.ru/music/playlist/-147845620_5')}>Открыть подборку VK Музыки <ArrowRight /></button>
            {:else if results.source==='yandex' && player.yandex.musicAccess}
              <p class="hint">Введите название песни, исполнителя или ссылку. Нажмите на обложку, чтобы слушать. Стрелка вниз сохранит трек в «{downloadsTitle}».</p>
            {:else if results.source==='yandex' || results.source==='ytmusic' || results.source==='deezer'}
              <p class="hint">Введите исполнителя, название или ссылку на трек, альбом либо плейлист. Sealify ищет доступные полные записи по данным {sourceLabel}.</p>
            {:else if results.source==='apple'}
              <p class="hint">По каталогу Apple Music ищем совпадающие записи для основного плеера Sealify.</p>
            {/if}
          {/if}
        {/if}
        {#if shown.length && !isLink}
          <div class="sectionHead">
            <h2>В медиатеке</h2>
            {#if shown.length>1 || libraryOrder}<TrackSort bind:order={libraryOrder} ready={player.counts.ready} defaultLabel={query.trim()?'По совпадению':'Исходный порядок'} />{/if}
          </div>
          <PopularityBar bind:order={libraryOrder} view={libraryResults.popularity} />
          {@render rows(shown)}
        {/if}
      {:else if section==='settings'}
        <SettingsPage {player} {preferences} {openSource} {openProfile} tab={settingsTab} select={tab=>{settingsTab=tab;main.scrollTop=0;}} />
      {:else if section==='library'}
        <LibraryPage {player} tab={libraryTab} select={openLibrary} search={openSearch}
          bind:offlineOnly {openPlaylists} {createPlaylist} {rows} {musicRow} {revealCurrent} {main} />
      {/if}
    </div>
  {/key}
</main>

<TrackMenu bind:this={trackMenu} {player} {showArtist} {inspect} {openFlow} />
{#if player.audioDialog}
  {#key player.audioDialog}<AudioSourceDialog {player} item={player.audioDialog} />{/key}
{/if}
{#if player.playlists.shelves.editor}
  <PlaylistEditor {player} open={openPlaylists} {createPlaylist} />
{/if}
{#if !starting && preferences.ready && preferences.value.screamer!==false}
  <Screamer {preferences} volume={player.volume} />
{/if}
<TrackNotice {player} {preferences} {speed} bind:active={noticeActive} configure={noticeSettings} />
{#if player.serviceDialog}
  {#key player.serviceDialog}<OfficialPlayer {player} request={player.serviceDialog} />{/key}
{/if}
{#if player.flow.editor}
  <FlowEditor {player} initial={player.flow.editor} results={visibleResults} playlist={flowChoices} list={flowList} />
{/if}
{#if (backdrop || sampleCover) && player.current}
  <CoverBackground id={player.current.id} image={playingCover} placeholder={sealCover(player.current.id,'player')} local={!player.current.cloud}
    background={backdrop} sample={sampleCover} colors={colors=>preferences.coverColors=colors} />
{/if}
<Transport {player} searching={section==='search'&&!results.publication?.collection} bind:cover={playingCover}
  results={warm} {intent} {showArtist} {showLyrics} lyricsOpen={section==='lyrics'} {queueOpen} showQueue={() => openLibrary('queue')}
  showTrack={()=>player.current && inspect(player.current,true)} />
{#if preferences.discordError}
  <div class="error" role="alert">
    {preferences.discordError}
    <button class="icon" aria-label="Закрыть сообщение" onclick={()=>preferences.discordError=''}><X /></button>
  </div>
{:else if player.error}
  <div class="error" role="alert">
    {player.error}
    {#if player.failedPage}
      {#if player.current?.cloud && !player.current.cloud.fromLikes}
        <button class="icon" aria-label="Сменить источник звука" title="Сменить источник звука" onclick={()=>player.audioDialog=player.current}><AudioLines /></button>
      {/if}
      {#if player.failedPage.startsWith('https://soundcloud.com/')}
        <button class="icon" aria-label="Открыть трек в SoundCloud" title="Открыть в окне SoundCloud" onclick={()=>void openSite(player.failedPage).catch(e=>player.error=String(e))}><Cloud /></button>
      {/if}
      {#if player.current?.cloud && !player.current.cloud.fromLikes && player.duration}
        <button class="icon" aria-label="Другие площадки" title="Другие площадки" onclick={()=>player.current?.cloud && player.showPlayers(undefined,{...player.current.cloud,artist:lookupArtist(player.current),title:player.current.title,durationMs:player.duration})}><AudioLines /></button>
      {/if}
      <button class="icon" aria-label="Открыть трек на сайте" title="Открыть трек на сайте" onclick={() => void viewPage(player.failedPage).catch(e=>player.error=String(e))}><ExternalLink /></button>
    {/if}
    <button class="icon" aria-label="Закрыть сообщение" onclick={() => { player.error = ''; player.failedPage = ''; }}><X /></button>
  </div>
{:else if player.albumSaved}
  {const saved=$derived(player.albumSaved)}
  <div class="albumSaved" role="status">
    <span>Создан плейлист «<bdi>{saved.title}</bdi>»{#if saved.count<saved.total} · Добавлено {saved.count} из {saved.total}{/if}</span>
    <button onclick={()=>openPlaylists(saved.key)}>Открыть</button>
    <button class="icon" aria-label="Закрыть сообщение" onclick={()=>player.albumSaved=undefined}><X /></button>
  </div>
{/if}
