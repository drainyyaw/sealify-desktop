export type FlowEdge={from:string;to:string};

export function linkedOrder<T>(items:T[],key:(item:T)=>string,pairs:readonly FlowEdge[]) {
  if (!pairs.length || items.length<2) return {items};
  const members=new Map<string,T>();
  const repeated=new Set<string>();
  for (const item of items) {
    const id=key(item);
    if (members.has(id)) repeated.add(id);
    members.set(id,item);
  }
  const next=new Map<string,string>(),previous=new Map<string,string>();
  for (const {from,to} of pairs) {
    if (!members.has(from) || !members.has(to) || repeated.has(from) || repeated.has(to)) continue;
    if (next.has(from) || previous.has(to)) continue;
    let tail=to;
    while (next.has(tail)) tail=next.get(tail)!;
    if (tail===from) continue;
    next.set(from,to);
    previous.set(to,from);
  }
  if (!next.size) return {items};
  const ordered:T[]=[];
  for (const item of items) {
    const id=key(item);
    if (previous.has(id)) continue;
    ordered.push(item);
    for (let to=next.get(id);to!==undefined;to=next.get(to)) ordered.push(members.get(to)!);
  }
  return {items:ordered,next,previous};
}

export function linkedShuffle(bag:string[],current:string|undefined,next:Map<string,string>) {
  const left=new Set(bag);
  const previous=new Map<string,string>();
  for (const [a,b] of next) if (left.has(a) && left.has(b)) previous.set(b,a);
  const result:string[]=[];
  function take(id:string|undefined) {
    while (id!==undefined && left.delete(id)) {
      result.push(id);
      id=next.get(id);
    }
  }
  if (current && !left.has(current)) take(next.get(current));
  for (let id of bag) {
    if (!left.has(id)) continue;
    while (previous.has(id)) id=previous.get(id)!;
    if (!result.length && id===current) continue;
    take(id);
  }
  if (current && left.has(current)) {
    if (!result.length) take(next.get(current));
    take(current);
  }
  return result;
}
