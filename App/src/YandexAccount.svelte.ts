import { invoke } from '@tauri-apps/api/core';

type Action = 'status' | 'login' | 'disconnect';
type Status = { configured:boolean; saved: boolean; username?: string; musicAccess: boolean; warning?:string };
export type AlbumHit = { id: number; title: string; url: string };

export class YandexAccount {
  username = $state('');
  configured = $state(false);
  saved = $state(false);
  musicAccess = $state(false);
  pending = $state<Action>();
  error = $state('');

  async update(action: Action, clientId?: string) {
    if (this.pending) return;
    this.pending = action;
    this.error = '';
    try {
      const status = await invoke<Status>('yandex_account', clientId ? {action, clientId} : {action});
      this.configured = status.configured === true;
      this.saved = status.saved;
      this.musicAccess = status.musicAccess === true;
      this.username = status.username ?? '';
      this.error = status.warning ?? '';
      return status;
    } catch (error) {
      this.error = String(error);
      throw error;
    } finally {
      this.pending = undefined;
    }
  }

  cancel() { return invoke<void>('cancel_yandex_login'); }
}
