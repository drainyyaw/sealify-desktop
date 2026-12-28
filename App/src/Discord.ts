import { invoke } from '@tauri-apps/api/core';
import type { Song } from './Session.svelte';
import { artistDiscography, artistFeed, artistOf, exactArtist, findArtists, releaseName, type Credit, type Release } from './Artists.ts';
import { identity, mainArtist, normalize } from './Catalog.ts';
import type { CloudTrack } from './SoundCloud';

export const statusText = {
  disabled: 'Выключен',
  idle: 'При воспроизведении',
  waiting: 'Ожидание Discord',
  mismatch: 'В Discord открыт другой аккаунт. Войдите в привязанный профиль.',
  connected: 'Discord принял статус',
  rejected: 'Discord отклонил статус',
  unconfigured: 'Недоступно в этой сборке',
};
export type DiscordSettings = { enabled: boolean; voiceIcon: boolean; status: keyof typeof statusText; username: string | null };
export type DiscordUpdate = { link: boolean } | { enabled: boolean } | { voiceIcon: boolean };

export const discordSettings = (update?: DiscordUpdate) => invoke<DiscordSettings>('discord_settings', update ?? {});

function sameTime(track:CloudTrack, credit:Credit) {
  return !!track.durationMs && !!credit.durationMs && Math.abs(track.durationMs-credit.durationMs)<=1500 &&
    (!track.isrc || !credit.isrc || track.isrc===credit.isrc) && (!track.upc || !credit.upc || track.upc===credit.upc);
}

function swappedLetters(a:string,b:string) {
  if (a.length<8 || a.length!==b.length) return false;
  let i=0;
  while (i<a.length && a[i]===b[i]) i++;
  return /^\p{L}{2}$/u.test(a.slice(i,i+2)) && a[i]===b[i+1] && a[i+1]===b[i] && a.slice(i+2)===b.slice(i+2);
}

function key(track:CloudTrack) {
  return identity({title:track.title,artist:track.credits || track.artist});
}

export function albumFor(track:CloudTrack, releases:Release[], siblings?:CloudTrack[]) {
  const wanted=key(track);
  const [title,...by]=wanted.split('\n');
  const hits=new Set<string>();
  const similar:Release[]=[];
  for (const release of releases) {
    for (const credit of release.tracks) {
      if (!sameTime(track,credit)) continue;
      const candidate=identity(credit);
      if (candidate===wanted) hits.add(releaseName(release));
      else if (track.artwork && !release.guest) {
        const [name,...artists]=candidate.split('\n');
        if (by.join('\n')===artists.join('\n') && swappedLetters(title,name)) similar.push(release);
      }
    }
  }
  if (hits.size) return hits.size===1 ? [...hits][0] : undefined;
  if (similar.length!==1) return;
  if (!siblings) return null;
  const owner=artistOf(track).handle;
  if (!owner) return;
  const matches=new Set<string>();
  for (const other of siblings) {
    if (other.url===track.url || other.artwork!==track.artwork || artistOf(other).handle!==owner) continue;
    const name=key(other);
    if (name!==wanted && similar[0].tracks.some(c=>identity(c)===name && sameTime(other,c))) matches.add(name);
  }
  if (matches.size>=2) return releaseName(similar[0]);
}

export async function lookupAlbum(track:CloudTrack, signal:AbortSignal) {
  if (signal.aborted || track.fromLikes || !track.durationMs || !artistOf(track).handle) return;
  const name=mainArtist(track);
  if (!name || name.startsWith('@')) return;
  const artist=exactArtist(name,await findArtists(name));
  if (!artist?.id || signal.aborted) return;
  const {releases}=await artistDiscography(artist.id);
  if (signal.aborted) return;
  const album=albumFor(track,releases);
  if (album!==null) return album;
  const feed=await artistFeed(artistOf(track));
  if (signal.aborted || normalize(feed.name)!==normalize(name)) return;
  return albumFor(track,releases,feed.tracks);
}

export function listening(song: Song, position: number, duration: number, paused = false, fallbackAlbum?:string) {
  return {
    title: song.title,
    artist: song.cloud ? song.artist : 'Локальный файл',
    albumTitle: song.cloud ? song.cloud.albumTitle?.trim() || fallbackAlbum || null : null,
    artwork: song.cloud?.artwork ?? null,
    permalink: song.cloud?.url ?? null,
    paused,
    positionMs: Math.max(0, Math.round(position)),
    durationMs: Math.max(0, Math.round(duration)),
  };
}

export function publishTrack(song?: Song, position = 0, duration = 0, paused = false, album?:string) {
  const track = song ? listening(song, position, duration, paused, album) : null;
  void invoke('discord_presence', { track }).catch(() => {});
}
