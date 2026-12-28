import { defaultNotice, type NoticeOptions, type NoticeData } from './Notice';
import phases from './Assets/Phases.webp';
import current from './Assets/Current.webp';
import solstice from './Assets/Solstice.webp';
import bloom from './Assets/Bloom.webp';
import petals from './Assets/Petals.webp';

export const demos=[
  ['Phases','Forma',phases,'#ff7549'],['Low Tide','Nami',current,'#66dfcc'],
  ['After Hours','Sunset Lines',solstice,'#ff8650'],['Soft Focus','Elara',bloom,'#bfa4ff'],
  ['Slow Motion','Mira Vale',petals,'#fca1bf'],
];
export const demoWave=Uint8Array.from({length:160},(_,i)=>{
  const pulse=i%32;
  return 15+Math.round(165*Math.exp(-pulse/8)+65*Math.abs(Math.sin(i*.46)));
});
export function demoCard(index:number,look:NoticeOptions['look'],tone:NoticeData['tone']):NoticeData {
  const [title,artist,artwork,color]=demos[index];
  return {id:title,title,artist,artwork,color,duration:[258000,234000,203000,281000,208000][index],options:{...defaultNotice,look},tone,
    speed:100,preview:true,demo:true,serial:0};
}
