import { invoke } from '@tauri-apps/api/core';
import type { Discovery } from './Affinity';
import { discordSettings, type DiscordSettings, type DiscordUpdate } from './Discord';
import type catalog from './Logos.json';
import { defaultNotice, type NoticeOptions } from './Notice';
import { coverAccent, coverAccentModes, defaultAccent, defaultMaterial, validAccent, type MaterialSettings, type ThemeMode } from './Accent';
import { coverTheme, type CoverColors } from './CoverColors';
import { catalogPage, defaultSearch, defaultSource, type DefaultSource, type SearchSource } from './Catalog';

export const frequencies = [31, 62, 125, 250, 500, 1000, 2000, 4000, 8000, 16000];
export type Glass = { enabled:boolean; tone:'milk'|'dark'; coverBackground:boolean; coverAccent?:ThemeMode; material?:MaterialSettings; transparency:number; blur:number; shine:number; radius:number };
export const defaultGlass:Glass = {enabled:true, tone:'milk', coverBackground:false, transparency:3, blur:0, shine:34, radius:28};
export const defaultAnimationSpeed=100;
export const defaultSleeveIntensity=100;
export const uiScales=Array.from({length:16},(_,i)=>75+i*5);
export type Logo = keyof typeof catalog;
type Logos = {taskbar:Logo};
const defaultLogos:Logos={taskbar:'classic'};
import type { Rotation } from './Rotation';
export type ShuffleSettings={enabled:boolean;randomStart:boolean;separateArtists:boolean;rotation:Rotation};
const defaultShuffle:ShuffleSettings={enabled:false,randomStart:true,separateArtists:true,rotation:'normal'};
type Settings = { accent?:string; discovery?:Discovery; equalizer: { bands: number[]; preamp: number; enabled: boolean }; glass:Glass; animationSpeed:number; sleeveIntensity:number; logos:Logos; disableFailover?:boolean;
  searchSource?:SearchSource; playbackSource?:DefaultSource; vkPlaylists?:string[]; notice?:NoticeOptions; uiScale?:number; screamer?:boolean; disableLyricsSync?:boolean; disableLyricRepeats?:boolean; disableFileMatching?:boolean; shuffle?:ShuffleSettings };
const flat = () => ({ bands:frequencies.map(()=>0), preamp:0 });

export class Preferences {
  value = $state.raw<Settings>({ equalizer:{...flat(),enabled:false}, glass:defaultGlass, animationSpeed:defaultAnimationSpeed, sleeveIntensity:defaultSleeveIntensity, logos:defaultLogos });
  searchSource=$derived(defaultSearch(this.value.searchSource));
  playbackSource=$derived(defaultSource(this.value.playbackSource));
  vkPlaylists=$derived(this.value.vkPlaylists ?? []);
  notice=$derived(this.value.notice ?? defaultNotice);
  shuffle=$derived({...defaultShuffle,...this.value.shuffle});
  uiScale=$derived(this.value.uiScale ?? 100);
  accent=$derived(validAccent(this.value.accent)?this.value.accent.toLowerCase():defaultAccent);
  previewAccent=$state<string>();
  coverColors=$state.raw<CoverColors>();
  reduced = $state(false);
  glass=$derived(coverAccentModes.some(([mode])=>mode===this.value.glass.coverAccent)
    ? this.value.glass : {...this.value.glass,coverAccent:undefined});
  material=$derived(this.value.glass.material ?? defaultMaterial);
  materialActive=$derived(this.glass.coverBackground && this.glass.coverAccent==='material' && !this.reduced);
  palette=$derived(this.materialActive && this.coverColors
    ? coverTheme(this.coverColors.shades)?.(this.value.glass.tone==='dark',this.material.saturation,this.material.backgroundStrength)
    : undefined);
  noticeMaterial=$derived(this.materialActive && this.material.tintNotifications ? this.material : undefined);
  noticeColor(id:string){
    const mode=this.notice.coverAccent;
    if(!this.noticeMaterial && mode && this.coverColors?.id===id)return coverAccent(this.coverColors.shades,mode,this.accent);
  }
  noticePalette(id:string){
    if(this.noticeMaterial && this.coverColors?.id===id)return this.palette;
  }
  appliedScale=$state(100);
  scaleError=$state('');
  private scaleRevision=0;
  noticePreview=$state(0);
  noticeError=$state('');
  logoError = $state('');
  frameError = $state('');
  ready = $state(false);
  saving = $state(false);
  error = $state('');
  discord = $state<DiscordSettings>();
  updatingDiscord = $state(false);
  linkingDiscord = $state(false);
  discordError = $state('');
  private discordRevision = 0;
  private frame?: number;
  private timer?: number;
  private writes = Promise.resolve();

  async load() {
    try {
      const saved=await invoke<Settings>('player_settings');
      this.value={...saved,glass:{...defaultGlass,...saved.glass,tone:saved.glass?.tone==='dark'?'dark':'milk'},animationSpeed:saved.animationSpeed ?? defaultAnimationSpeed,
        sleeveIntensity:saved.sleeveIntensity ?? defaultSleeveIntensity,logos:{taskbar:saved.logos?.taskbar ?? defaultLogos.taskbar}};
      this.applyLogos(this.value.logos);
      await this.applyScale(this.uiScale);
    } catch (e) { this.error=String(e); }
    finally { this.ready=true; }
  }

  async refreshDiscord(update?: DiscordUpdate) {
    if (this.updatingDiscord) return;
    const revision = ++this.discordRevision;
    this.updatingDiscord = !!update;
    this.linkingDiscord = !!update && 'link' in update;
    if (this.linkingDiscord) this.discordError='';
    try {
      const value = await discordSettings(update);
      if (this.discordRevision===revision) this.discord=value;
    } finally {
      if (this.discordRevision===revision) this.updatingDiscord=this.linkingDiscord=false;
    }
  }

  async toggleDiscordLink() {
    if (!this.discord || this.updatingDiscord || this.discord.status==='unconfigured') return;
    try { await this.refreshDiscord({link:!this.discord.username}); }
    catch (error) { this.discordError=String(error); }
  }

  private send(preview: boolean) {
    const settings = this.value;
    this.writes = this.writes.then(async ()=>{
      if (settings!==this.value) return;
      try {
        await invoke('player_settings',{settings,preview});
        if (!preview && settings===this.value) this.error='';
      }
      catch (e) { if (settings===this.value) this.error=String(e); }
      finally { if (!preview && settings===this.value) this.saving=false; }
    });
  }

  commit() {
    if (!this.saving) return;
    clearTimeout(this.timer);
    if (this.frame!==undefined) cancelAnimationFrame(this.frame);
    this.frame=undefined;
    this.send(false);
  }

  private change(value: Settings, drag: boolean) {
    if (!this.ready) return;
    const audioChanged=value.equalizer!==this.value.equalizer;
    this.error='';
    this.saving=true;
    this.value=value;
    if (!drag) return this.commit();
    if (this.frame===undefined && audioChanged) this.frame=requestAnimationFrame(()=>{this.frame=undefined;this.send(true);});
    clearTimeout(this.timer);
    this.timer=window.setTimeout(()=>this.commit(),250);
  }

  setGlass(update:Partial<Glass>, drag=false) {
    this.change({...this.value,glass:{...this.value.glass,...update}},drag);
  }

  setMaterial(update:Partial<MaterialSettings>,drag=false){
    this.setGlass({material:{...this.material,...update}},drag);
  }

  setAccent(color:string,drag=false){
    if(!validAccent(color))return;
    const accent=color.toLowerCase();
    if(accent!==this.accent)this.change({...this.value,accent:accent===defaultAccent?undefined:accent},drag);
  }

  setNotice(update:Partial<NoticeOptions>,drag=false) {
    this.change({...this.value,notice:{...this.notice,...update}},drag);
  }

  setShuffle(update:Partial<ShuffleSettings>) {
    this.change({...this.value,shuffle:{...this.shuffle,...update}},false);
  }

  setDiscovery(discovery:Discovery) {
    this.change({...this.value,discovery},false);
  }

  setScreamer(screamer:boolean) {
    if (this.value.screamer!==screamer) this.change({...this.value,screamer},false);
  }

  scaleApplied(percent:number) {
    if (!uiScales.includes(percent)) return;
    this.appliedScale=percent;
    document.documentElement.style.setProperty('--ui-zoom',String(percent/100));
  }

  private async applyScale(percent:number) {
    const revision=++this.scaleRevision;
    this.scaleError='';
    try {
      const applied=await invoke<number>('window_scale',{percent});
      if (revision===this.scaleRevision) this.scaleApplied(applied);
    } catch (error) {
      if (revision===this.scaleRevision) this.scaleError=String(error);
    }
  }

  setUiScale(percent:number) {
    if (!this.ready || !uiScales.includes(percent) || (percent===this.uiScale && !this.scaleError)) return;
    this.change({...this.value,uiScale:percent===100?undefined:percent},false);
    void this.applyScale(percent);
  }

  toggleFailover() {
    this.change({...this.value,disableFailover:!this.value.disableFailover},false);
  }

  toggleFileMatching() {
    this.change({...this.value,disableFileMatching:!this.value.disableFileMatching},false);
  }

  toggleLyricsSync() {
    this.change({...this.value,disableLyricsSync:!this.value.disableLyricsSync},false);
  }

  toggleLyricRepeats() {
    this.change({...this.value,disableLyricRepeats:!this.value.disableLyricRepeats},false);
  }

  setSource(key:'searchSource'|'playbackSource',source:string) {
    this.change({...this.value,[key]:key==='searchSource' ? defaultSearch(source) : defaultSource(source)},false);
  }

  setVKPlaylist(input:string,enabled:boolean) {
    const page=catalogPage(input);
    if (!page?.startsWith('https://vk.ru/music/playlist/')) return;
    const links=this.vkPlaylists.filter(url=>url!==page);
    if (enabled) links.unshift(page);
    if (links.length<=12) this.change({...this.value,vkPlaylists:links},false);
  }

  private applyLogos(logos:Logos) {
    this.logoError='';
    void invoke('window_logos',{logos}).catch(error=>{
      if (this.value.logos===logos) this.logoError=String(error);
    });
  }

  setLogo(taskbar:Logo) {
    if (!this.ready || taskbar===this.value.logos.taskbar) return;
    const logos={taskbar};
    this.change({...this.value,logos},false);
    this.applyLogos(logos);
  }

  setAnimationSpeed(animationSpeed:number, drag=false) {
    if (animationSpeed!==this.value.animationSpeed) this.change({...this.value,animationSpeed},drag);
  }

  setSleeveIntensity(sleeveIntensity:number, drag=false) {
    if (sleeveIntensity!==this.value.sleeveIntensity) this.change({...this.value,sleeveIntensity},drag);
  }

  toggle() {
    const eq=this.value.equalizer;
    this.change({...this.value,equalizer:{...eq,enabled:!eq.enabled}},false);
  }

  reset() {
    this.change({...this.value,equalizer:{...flat(),enabled:this.value.equalizer.enabled}},false);
  }

  adjust(index: number, gain: number, drag=true) {
    const eq=this.value.equalizer;
    if (!Number.isFinite(gain) || !Number.isInteger(index) || index<0 || index>=eq.bands.length) return;
    gain=Math.round(Math.max(-12,Math.min(12,gain))*10)/10;
    if (gain===eq.bands[index]) return;
    const bands=eq.bands.slice();
    bands[index]=gain;
    const equalizer={...eq,bands,enabled:true};
    this.change({...this.value,equalizer},drag);
  }
}
