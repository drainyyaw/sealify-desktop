import {rotationPool,type Weight} from './Rotation.ts';
import {linkedOrder,linkedShuffle,type FlowEdge} from './FlowOrder.ts';

export type QueueSource = {
  kind:'favorites'|'downloads'|'library'|'import'|'recent'|'matches'|'playlist'|'mix'|'album'|'artist'|'profile'|'publication'|'search'|'link'|'recommendations';
  title:string;
  key?:string;
  sorted?:boolean;
  suggestions?:{key:string;originals?:ReadonlySet<string>};
};

export function recommendationSource(key:string,title:string,single=false):QueueSource {
  return {kind:'recommendations',key,title:`Похожие треки · ${title}`,suggestions:single?undefined:{key}};
}

export function createQueue() {
  return {
    source:undefined as QueueSource | undefined,
    ids: [] as string[], automatic: [] as string[], manual: [] as string[], requested: [] as string[],
    inserted: [] as string[], retire:undefined as string|undefined,
    past: [] as string[], forward: [] as string[], bag: [] as string[], shuffle: false,
  };
}
export type Queue = ReturnType<typeof createQueue>;
export type Selection = 'choose' | 'collection' | 'back' | 'advance' | 'repeat';

export function recommendationOrigin(q:Queue,id?:string) {
  const origin=q.source?.suggestions;
  if(id && origin && !origin.originals?.has(id) && !q.inserted.includes(id))return origin.key;
}

export function sameSource(a:QueueSource|undefined,b:QueueSource) {
  return a?.kind===b.kind && (a.key ?? a.title)===(b.key ?? b.title);
}

export function searchQueue(source?:QueueSource) {
  return source?.kind==='search'||source?.kind==='matches'||source?.kind==='link';
}

export function playlistSource(source?:QueueSource) {
  return !source || !source.sorted && ['playlist','mix','favorites','downloads','library','import'].includes(source.kind);
}

export function flowQueue(q:Queue,current:string|undefined,pairs:readonly FlowEdge[]):Queue {
  if (!pairs.length || !playlistSource(q.source)) return q;
  const requested=new Set([...q.requested,...q.manual]);
  const links=requested.size ? pairs.filter(p=>!requested.has(p.to)) : pairs;
  const order=linkedOrder(q.ids,id=>id,links);
  if (!order.next) return q;
  let ids=order.items;
  if (requested.size) {
    const after=new Map<string|undefined,string[]>();
    let anchor:string|undefined;
    for (const id of q.ids) {
      if (!requested.has(id)) {anchor=id;continue;}
      if (!after.has(anchor)) after.set(anchor,[]);
      after.get(anchor)!.push(id);
    }
    ids=[...(after.get(undefined)??[])];
    for (const id of order.items) if (!requested.has(id)) {
      ids.push(id);
      for (const extra of after.get(id)??[]) ids.push(extra);
    }
  }
  const bag=q.shuffle ? linkedShuffle(q.bag,current,order.next) : q.bag;
  return {...q,ids,bag};
}

function shuffled(ids: string[], random = Math.random) {
  for (let i = ids.length - 1; i > 0; i--) {
    const j = Math.floor(random() * (i + 1));
    [ids[i], ids[j]] = [ids[j], ids[i]];
  }
  return ids;
}

function round(ids:string[],current:string|undefined,weight?:Weight,random=Math.random){
  const bag=shuffled(weight?rotationPool(ids,current,weight,random):ids,random);
  if(bag.length>1 && bag[0]===current)[bag[0],bag[1]]=[bag[1],bag[0]];
  return bag;
}

export function setShuffle(q: Queue, current: string | undefined, enabled: boolean, random = Math.random, weight?:Weight) {
  q.shuffle = enabled;
  const inserted=new Set(q.inserted);
  q.bag = enabled ? round(q.ids.filter(id => id !== current && !inserted.has(id)),current,weight,random) : [];
}

export function spaceArtists(q:Queue,current:string,artist:(id:string)=>string|undefined) {
  if (!q.shuffle || q.manual.length || q.forward.length || q.bag.length<2) return;
  const last=artist(current);
  if (!last || artist(q.bag[0])!==last) return;
  for (let i=1;i<Math.min(12,q.bag.length);i++) {
    const other=artist(q.bag[i]);
    if (!other || other===last || q.bag[i]===current) continue;
    const bag=q.bag.slice();
    [bag[0],bag[i]]=[bag[i],bag[0]];
    q.bag=bag;
    return;
  }
}

export function filterQueue(q:Queue,keep:(id:string)=>boolean) {
  for (const key of ['ids','manual','requested','automatic','inserted','past','forward','bag'] as const) q[key]=q[key].filter(keep);
  if (q.retire && !keep(q.retire)) q.retire=undefined;
  if (!q.ids.length) q.source=undefined;
}

export function updateFavorite(q:Queue,current:string|undefined,id:string,liked:boolean,weight?:Weight) {
  if (q.source?.kind!=='favorites') return;
  if (liked) {
    if (id===q.retire) q.retire=undefined;
    q.inserted=q.inserted.filter(other=>other!==id);
    if (!q.ids.includes(id)) appendFiles(q,[id],weight);
  } else if (id===current || q.manual.includes(id)) {
    if (id===current) q.retire=id;
    if (!q.inserted.includes(id)) q.inserted=q.inserted.concat(id);
    q.bag=q.bag.filter(other=>other!==id);
  } else filterQueue(q,other=>other!==id);
}

export function appendFiles(q: Queue, ids: string[],weight?:Weight) {
  const existing = new Set(q.ids);
  const fresh:string[]=[];
  for (const id of ids) {
    if (existing.has(id)) continue;
    existing.add(id);
    fresh.push(id);
  }
  if (fresh.length) q.ids=q.ids.concat(fresh);
  if (q.shuffle) {
    const additions=weight && q.bag.length ? fresh.filter(id=>Math.random()<weight(id)) : fresh;
    q.bag=q.bag.concat(round(additions,undefined,q.bag.length?undefined:weight));
  }
  return fresh;
}

export function appendRecommendations(q: Queue, ids: string[],weight?:Weight) {
  const fresh = appendFiles(q, ids,weight);
  if (fresh.length) q.automatic=q.automatic.concat(fresh);
  return fresh;
}

export function playNext(q: Queue, current: string | undefined, id: string) {
  if (current === id) return;
  if (q.source && !q.ids.includes(id)) q.inserted=q.inserted.concat(id);
  q.manual = [id, ...q.manual.filter(other => other !== id)];
  q.automatic = q.automatic.filter(other => other !== id);
  q.forward = q.forward.filter(other => other !== id);
  const ids = q.ids.filter(other => other !== id);
  ids.splice(current ? ids.indexOf(current) + 1 : 0, 0, id);
  q.ids = ids;
}

function startList(q: Queue, current:string|undefined, id:string, ids:readonly string[], source?:QueueSource,weight?:Weight) {
  const members=new Set(ids);
  const same=source && sameSource(q.source,source);
  if (!same) q.past=[];
  else {
    q.past=q.past.filter(other=>members.has(other));
    if (current && current!==id && members.has(current)) q.past=[...q.past.slice(-99),current];
  }
  q.source=source;
  q.retire=undefined;
  q.requested=[];
  q.forward=[];
  q.automatic=[];
  q.inserted=q.manual.filter(other=>!members.has(other));
  const pending=new Set(q.manual);
  const ordered=[...members].filter(other=>!pending.has(other));
  q.bag=q.shuffle ? round(ordered.filter(other=>other!==id),id,weight) : [];
  ordered.splice(ordered.indexOf(id)+1,0,...q.manual);
  q.ids=ordered;
}

export function selectTrack(q: Queue, current: string | undefined, id: string,
    kind: Selection = 'choose', search?: readonly string[], source?:QueueSource,weight?:Weight) {
  if (q.manual.includes(id) && !q.requested.includes(id)) q.requested=q.requested.concat(id);
  q.manual=q.manual.filter(other=>other!==id);
  if (kind==='collection' && search?.includes(id)) {
    startList(q,current,id,search,source,weight);
    return;
  }
  if (q.retire && q.retire!==id) {
    const retired=q.retire;
    filterQueue(q,other=>other!==retired);
    if (current===retired) current=undefined;
  }
  if (kind==='choose' && (search || !q.ids.includes(id))) {
    if (q.source && q.source.kind!=='search' && q.source.kind!=='link') {
      q.ids=[];
      q.automatic=[];
      q.past=[];
      q.bag=[];
      current=undefined;
    }
    q.inserted=[];
    q.requested=[];
    q.source=source;
  }
  const previous = current!==id ? current : undefined;
  if (kind === 'back') {
    if (q.past.at(-1) === id) q.past=q.past.slice(0,-1);
    if (previous) q.forward = [previous, ...q.forward.filter(other => other !== previous && other !== id)];
  } else if (kind !== 'repeat') {
    if (previous) q.past = [...q.past.slice(-99), previous];
    q.forward = kind === 'advance' ? q.forward.filter(other => other !== id) : [];
  }

  if (search?.includes(id)) {
    const manual = new Set(q.manual);
    const automatic = new Set(q.automatic);
    const played = new Set(q.past);
    const at = search.indexOf(id);
    const context = [...search.slice(at + 1), ...search.slice(0, at)]
      .filter(other => !played.has(other) && other !== id && !manual.has(other));
    const keep = q.ids.filter(other => !automatic.has(other) && !manual.has(other) && other !== id);
    const before = keep.filter(other => played.has(other));
    const after = new Set(keep.filter(other => !played.has(other)));
    q.automatic = [...new Set(context.filter(other => !after.has(other)))];
    q.ids = [...new Set([...before, id, ...q.manual, ...context, ...after])];
    if (q.shuffle) q.bag = shuffled(q.ids.filter(other => other !== id && !played.has(other)));
  } else if (!q.ids.includes(id)) {
    q.ids=q.ids.concat(id);
  }
  if (q.manual.length && !search) {
    const pending = new Set(q.manual);
    const ids = q.ids.filter(other => !pending.has(other));
    ids.splice(ids.indexOf(id) + 1, 0, ...q.manual);
    q.ids = ids;
  }
  q.automatic = q.automatic.filter(other => other !== id);
  if (q.shuffle && kind !== 'repeat') {
    q.bag = q.bag.filter(other => other !== id);
    if (!q.bag.length && q.ids.length > 1 && !q.manual.length) {
      const inserted=new Set(q.inserted);
      const cycle=q.ids.filter(other=>!inserted.has(other));
      if (cycle.length>1 || cycle[0]!==id) q.bag=round(cycle,id,weight);
    }
  }
}

export function planAhead(q: Queue, current: string | undefined, at=current ? q.ids.indexOf(current) : -1): string[] {
  if (!current) return q.ids.slice(0, 2);
  if (at < 0) return [];
  const next = new Set<string>();
  for (const group of [q.manual,q.forward,q.shuffle ? q.bag : []]) {
    for (const id of group) {
      if (id!==current) next.add(id);
      if (next.size===2) return [...next];
    }
  }
  if (!q.shuffle) {
    const inserted=new Set(q.inserted);
    for (let i=at+1;i<q.ids.length && next.size<2;i++) {
      if (!inserted.has(q.ids[i])) next.add(q.ids[i]);
    }
  }
  return [...next];
}

export function adjacentId(q:Queue,at:number,direction:-1|1) {
  const length=q.ids.length;
  const inserted=new Set(q.inserted);
  for (let i=1;i<=length;i++) {
    const id=q.ids[(at+direction*i+length)%length];
    if (!inserted.has(id)) return id;
  }
}

export function playlistLayout<T>(items:T[],key:(item:T)=>string,pairs:readonly FlowEdge[]) {
  const order=linkedOrder(items,key,pairs);
  if (!order.next) return {items};
  const links=new Map<number,string>();
  order.items.forEach((item,i)=>{
    const to=order.next!.get(key(item));
    if (to!==undefined) links.set(i,to);
  });
  return {items:order.items,links:linkOffsets(links)};
}

export function queueLayout(ids:readonly string[],at:number,next:string|undefined,shuffle:boolean,
    enabled:boolean,pairs:readonly {from:string;to:string}[]) {
  const last=Math.max(0,ids.length-1);
  if (enabled && !shuffle) {
    const correction=Number(!!next)-Number(at<last);
    return {
      target:(i:number)=>i===at ? next : ids[i+1],
      before:(i:number)=>Math.min(i,last)+(at>=0 && i>at ? correction : 0),
    };
  }
  const links=new Map<number,string>();
  if (pairs.length) {
    const saved=new Map<string,Set<string>>();
    for (const {from,to} of pairs) {
      const targets=saved.get(from);
      if (targets) targets.add(to);
      else saved.set(from,new Set([to]));
    }
    for (let i=0;i<last;i++) {
      if (i!==at && saved.get(ids[i])?.has(ids[i+1])) links.set(i,ids[i+1]);
    }
  }
  if (at>=0 && next) links.set(at,next);
  return linkOffsets(links);
}

function linkOffsets(links:Map<number,string>) {
  const positions=Array.from(links.keys()).sort((a,b)=>a-b);
  return {
    target:(i:number)=>links.get(i),
    before(i:number) {
      let lo=0,hi=positions.length;
      while (lo<hi) {
        const mid=(lo+hi)>>>1;
        if (positions[mid]<i) lo=mid+1;
        else hi=mid;
      }
      return lo;
    },
  };
}

export function headTargets(active: string | undefined, recent: string[], intent: string | undefined,
    upcoming: string[], search: string[], limit=2): Set<string> {
  const result = new Set<string>();
  for (const url of [intent, ...upcoming, ...search]) {
    if (url && url !== active && (!recent.includes(url) || url===intent || upcoming.includes(url))) result.add(url);
    if (result.size === limit) break;
  }
  return result;
}

export function onlineTargets<T extends {widgetId?:string}>(active:string|undefined,
    queue:T[], intent:T|undefined, results:T[]) {
  const wanted=new Map<string,T>();
  for (const item of [queue[0],intent,queue[1],...results.slice(0,3)]) {
    if (item?.widgetId && item.widgetId!==active) wanted.set(item.widgetId,item);
    if (wanted.size===2) break;
  }
  return [...wanted.values()];
}

