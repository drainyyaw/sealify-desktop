export function pickPicture(favorite:string,frequent:string[],others:string[],last:string) {
  if (last!==favorite && Math.random()<(last ? 2/3 : .4)) return favorite;
  const pool=Math.random()<.75 ? frequent : others;
  const choices=pool.filter(url=>url!==last);
  return choices[Math.floor(Math.random()*choices.length)];
}
