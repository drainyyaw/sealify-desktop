import { checkLikes, likesLink, profileLikes } from './Likes';
import { checkPlaylist, playlistLink, type Playlist, type Preview, type Progress } from './Playlists';
import type { Session } from './Session.svelte';

export class PlaylistTransfer {
  constructor(private readonly player:Session) {}

  input=$state('');
  profileMode=$state(false);
  likes=$derived(likesLink(this.input) ?? (this.profileMode ? profileLikes(this.input) : undefined));
  link=$derived(this.likes ?? playlistLink(this.input));
  fileName=$state('');
  private request=$state.raw<AbortController>();
  checking=$derived(!!this.request);
  progress=$state.raw<Progress>();
  report=$state.raw<Preview>();
  saving=$state(false);
  saved=$state.raw<Playlist>();
  error=$state('');

  reset() {
    if (this.saving) return;
    this.request?.abort();
    this.request=this.progress=this.report=this.saved=undefined;
    this.fileName=this.error='';
  }

  prepare(url:string) {
    if (this.checking || this.report) {
      if (url!==this.link?.url) this.player.error='Завершите текущий перенос или нажмите «Отмена», чтобы начать другой.';
      return;
    }
    this.reset();
    this.profileMode=false;
    this.input=url;
  }

  async check(retry=false,file?:File) {
    const store=this.player.playlists;
    if (store.busy || this.checking || (this.report && !retry)) return;
    this.reset();
    const {likes,link}=this;
    if (!link) {
      this.error='Вставьте ссылку на плейлист или лайки, например soundcloud.com/имя/likes.';
      return;
    }
    this.fileName=file?.name ?? '';
    const controller=this.request=new AbortController();
    const progress=(value:Progress)=>{if (this.request===controller) this.progress=value;};
    try {
      const known=!likes && link.service==='spotify' ? [...store.lists.flatMap(item=>item.tracks),...this.player.songs.flatMap(s=>s.cloud ?? [])] : [];
      const result=likes ? await checkLikes(likes,controller.signal,progress,file) :
        await checkPlaylist(link,link.service==='yandex' && this.player.yandex.musicAccess,known,controller.signal,progress);
      if (this.request===controller) this.report=result;
    } catch (e) {
      if (this.request===controller) this.error=e instanceof Error ? e.message : String(e);
    } finally {
      if (this.request===controller) this.request=undefined;
    }
  }

  async confirm() {
    const list=this.report?.playlist;
    if (!list?.tracks.length || list.url!==this.link?.url || this.player.playlists.busy || this.saving) return;
    this.saving=true;
    this.error='';
    try {
      if (await this.player.playlists.save(list)) {
        this.saved=list;
        this.report=this.progress=undefined;
        this.profileMode=false;
        this.input=this.fileName='';
      }
    } catch (e) { this.error=String(e); }
    finally { this.saving=false; }
  }
}
