export type Plays={count:number;last?:number;recent:number[]};
export type Rotation='off'|'gentle'|'normal'|'strong';
export type Weight=(id:string)=>number;
const day=86_400_000;

export class PlayMeter {
  private elapsed=0;
  private counted=false;
  private position:number;
  private clock:number;
  constructor(position:number,clock=performance.now()){
    this.position=position;this.clock=clock;
  }
  seek(position:number,clock=performance.now()){
    this.position=position;this.clock=clock;
  }
  tick(position:number,duration:number,clock=performance.now()){
    if(this.counted||!Number.isFinite(position)||position<0)return false;
    const delta=position-this.position,interval=clock-this.clock;
    this.seek(position,clock);
    if(delta<=0||delta>interval+1000)return false;
    this.elapsed+=delta;
    if(this.elapsed<(duration>0?Math.min(duration/2,30000):30000))return false;
    this.counted=true;
    return true;
  }
}

export function rotationWeight(row:Plays|undefined,mode:Rotation,now:number){
  if(!row||mode==='off'||row.recent.length<=2)return 1;
  let heat=0;
  for(const at of row.recent)heat+=2**(-Math.max(0,now-at)/day);
  const extra=Math.max(0,heat-2);
  const strength=mode==='strong' ? 3 : mode==='gentle' ? .25 : 1;
  return Math.max(.05,1/(1+strength*extra*extra));
}

export function rotationPool(ids:string[],current:string|undefined,weight:Weight,random=Math.random){
  if(ids.length<2)return ids;
  const weights=ids.map(weight);
  let max=0;
  for(const w of weights)max=Math.max(max,w);
  const kept:string[]=[];
  for(let i=0;i<ids.length;i++){
    if(weights[i]===max||random()*max<weights[i])kept.push(ids[i]);
  }
  if(kept.length===1&&kept[0]===current){
    const alternatives=ids.filter(id=>id!==current);
    if(alternatives.length)kept.push(alternatives[weightedIndex(alternatives,id=>id,weight,random)]);
  }
  return kept;
}

export function weightedIndex<T>(items:T[],id:(item:T)=>string,weight:Weight,random=Math.random){
  const weights=items.map(item=>weight(id(item)));
  let point=random()*weights.reduce((sum,w)=>sum+w,0);
  for(let i=0;i<items.length;i++)if((point-=weights[i])<0)return i;
  return Math.max(0,items.length-1);
}
