import type { NoticeLayout, NoticeOptions, Piece } from './Notice';

export function pieceOrder(layout:NoticeLayout):Piece[]{
  if(layout.order)return [...layout.order];
  return layout.buttons==='middle'?['art','keys','text','wave']:['art','text','keys','wave'];
}

export function inRow(layout:NoticeLayout,showWave:boolean){
  return pieceOrder(layout).filter(k=>k==='wave'?showWave && layout.wave==='inline':k!=='keys' || layout.buttons!=='under');
}

export type Destination=Piece|'row'|'under'|'top'|'bottom'|'cover'|'controls';
export function movePiece(layout:NoticeLayout,key:Piece,target:Destination):NoticeLayout{
  if(target==='under')return {...layout,buttons:'under',order:pieceOrder(layout)};
  if(target==='top'||target==='bottom'||target==='cover'||target==='controls')return {...layout,wave:target};
  const order=pieceOrder(layout);
  if(target!=='row'){
    const to=order.indexOf(target);
    order.splice(order.indexOf(key),1);
    order.splice(to,0,key);
  }
  const under=layout.buttons==='under' && key!=='keys';
  return {...layout,order,buttons:under?'under':order.indexOf('keys')<order.indexOf('text')?'middle':'right',wave:key==='wave'?'inline':layout.wave};
}

export function dropDestination(options:NoticeOptions,key:Piece,x:number,y:number):Destination|undefined {
  if(x<0 || x>286 || y<0 || y>58)return;
  const layout=options[options.look];
  const boxes=arrangement(options);
  const over=(k:Piece)=>x>=boxes[k].x && x<=boxes[k].x+boxes[k].w;
  const inside=(k:Piece)=>over(k) && y>=boxes[k].y && y<=boxes[k].y+boxes[k].h;
  if(key==='wave'){
    if(y<12)return layout.wave==='top'?undefined:'top';
    if(y>46)return layout.wave==='bottom'?undefined:'bottom';
    if(inside('wave'))return;
    if(over('art'))return layout.wave==='cover'?undefined:'cover';
    if(inside('keys'))return layout.wave==='controls'?undefined:'controls';
  }
  if(key==='keys' && y>35 && over('text'))return layout.buttons==='under'?undefined:'under';
  const line=inRow(layout,options.showWave);
  if(!line.includes(key) && inside(key))return;
  const target=line.find(k=>x>=boxes[k].x-3 && x<=boxes[k].x+boxes[k].w+3);
  if(target===key)return;
  return target ?? (!line.includes(key)?'row':undefined);
}

export function moveSide(layout:NoticeLayout,showWave:boolean,key:Piece,step:-1|1){
  const line=inRow(layout,showWave);
  const dest=line.includes(key)?line[line.indexOf(key)+step]:'row';
  return dest ? movePiece(layout,key,dest) : undefined;
}

export function arrangement(options:NoticeOptions){
  const layout=options[options.look];
  const poster=options.look==='poster',under=layout.buttons==='under';
  const wave=options.showWave?layout.wave:'off';
  const wide=wave==='top'||wave==='bottom';
  const order=inRow(layout,options.showWave);
  const compact=wave==='inline'&&!under;
  const gap=compact?5:9;
  const art=poster?58:compact?56:66;
  const left=poster && order[0]==='art'?0:7;
  const right=poster && order.at(-1)==='art'?0:9;
  const sizes={art,keys:under?0:78,wave:wave==='inline'?42:0,text:0};
  sizes.text=286-left-right-gap*(order.length-1)-sizes.art-sizes.keys-sizes.wave;
  const x={art:0,keys:0,text:0,wave:0};
  let offset=left;
  for(const key of order){x[key]=offset;offset+=sizes[key]+gap;}
  const y=wave==='top'?5:wave==='bottom'?-5:0;
  const box=(x:number,y:number,w:number,h:number)=>({x,y,w,h});
  const boxes={
    art:box(x.art,poster?0:7,art,poster?58:44),
    text:box(x.text,under?(wide?(wave==='top'?13:1):5):9+y,sizes.text,under?18:40),
    keys:box(under?x.text:x.keys,under?(wide?(wave==='top'?32:20):27):wave==='controls'?27:17+y,under?86:78,25),
    wave:box(x.wave,17,42,24),
  };
  if(wide){
    const start=order[0]==='art'?x.art+art+gap:left;
    const end=order.at(-1)==='art'?x.art-gap:286-right;
    boxes.wave=box(start,wave==='top'?3:45,end-start,9);
    if(order.indexOf('art')===1 && !under)boxes.wave=box(x.text,boxes.wave.y,sizes.text,9);
  }else if(wave==='controls'){
    boxes.wave=under?box(x.text+90,29,sizes.text-90,20):box(x.keys+2,6,74,19);
  }else if(wave==='cover')boxes.wave=box(x.art+3,poster?37:32,poster?50:38,17);
  return boxes;
}
