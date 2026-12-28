import { artistFeed } from './Artists.ts';
import { artistSounds, trackSound } from './ArtistSounds.ts';
import { songSearch } from './SearchText.ts';
import type { CloudTrack, SearchHit } from './SoundCloud';

export async function checkSongs(hits:SearchHit[], signal:AbortSignal, known:Set<string>, publish:(rows:CloudTrack[])=>void, refresh=false) {
  const queue=hits.values();
  let checked=0,available=0;
  const worker=async()=>{
    for (const hit of queue) {
      if (signal.aborted) return;
      if (known.has(hit.url)) continue;
      if (checked>=5 && (available || checked>=8)) return;
      checked++;
      const row=await trackSound(hit,signal,refresh).catch(()=>undefined);
      if (row && !signal.aborted && !known.has(row.url)) {
        available++;
        publish([row]);
      }
    }
  };
  await Promise.all([worker(),worker()]);
}

export async function discoverSongs(term:string,hits:SearchHit[],signal:AbortSignal,publish:(rows:CloudTrack[])=>void) {
  const search=songSearch(term);
  const ranked=search.rank(hits,true);
  const byArtist=(hit:SearchHit)=>!search.atTitle && (search.matchesArtist(hit.artist) || search.matchesArtist(hit.handle));
  const owner=ranked.find(byArtist);
  const listed=new Set(hits.map(hit=>hit.url));
  const known=new Set<string>();
  const handles=[...new Set([...(owner ? [owner.handle] : []),...ranked.map(hit=>hit.handle)])].values();
  let profile:Promise<void>|undefined;

  const feedWorker=async()=>{
    for (const handle of handles) {
      if (signal.aborted) return;
      const feed=await artistFeed({name:handle,handle}).catch(()=>undefined);
      if (signal.aborted) return;
      const artist=!search.atTitle && (search.matchesArtist(handle) || search.matchesArtist(feed?.name) || owner?.handle===handle);
      const matches=(track:CloudTrack)=>artist || listed.has(track.url) || search.score(track)>=95;
      const rows=feed?.tracks.filter(matches) ?? [];
      for (const row of rows) known.add(row.url);
      if (rows.length) publish(rows);
      if (profile || !artist || (feed && !feed.userId)) continue;
      profile=artistSounds(feed ?? handle,signal).catch(()=>[]).then(async tracks=>{
        if (signal.aborted) return;
        const extra=tracks.filter(row=>!known.has(row.url));
        for (const row of extra) known.add(row.url);
        if (extra.length) publish(extra);
        const missing=ranked.filter(hit=>hit.handle===handle && byArtist(hit) && !known.has(hit.url));
        if (missing.length) await checkSongs(missing,signal,known,publish);
      });
    }
  };

  const candidates=ranked.filter(hit=>!byArtist(hit) && search.score(hit)>=(owner ? 120 : 40));
  await Promise.all([feedWorker(),feedWorker(),checkSongs(candidates,signal,known,publish)]);
  await profile;
}
