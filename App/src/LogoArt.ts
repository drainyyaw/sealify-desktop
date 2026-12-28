import catalog from './Logos.json' with { type: 'json' };

const crown=`<path fill="#ffca60" stroke="none"
  d="M367 125Q362 99 384 113L447 154Q457 161 463 150L500 82Q512 60 524 82L561 150Q567 161 577 154L640 113Q662 99 657 125L635 222Q632 236 618 232Q512 204 406 232Q392 236 389 222Z"/>`;

const pirate=`
  <g stroke-linecap="round" stroke-linejoin="round">
    <path fill="#c82642" d="M769 364Q840 214 955 272Q909 343 799 379Q949 364 931 476Q841 468 769 364Z"/>
    <path fill="#ff4b52" d="M192 441C222 311 346 224 507 224C661 224 772 297 827 441Q514 361 192 441Z"/>
    <path fill="#b51a38" d="M182 419Q507 339 838 419L851 466Q517 397 170 466Z"/>
    <path fill="#ff7670" d="M254 360Q330 267 432 268Q322 320 297 357Z"/>
    <circle cx="827" cy="381" r="40" fill="#ff4b52"/>
    <g fill="#fff6da">
      <path stroke="#fff6da" stroke-width="22" d="M429 299L593 372M429 372L593 299"/>
      <path d="M445 315C445 236 577 236 577 315Q577 346 550 357V385H472V357Q445 346 445 315Z"/>
      <g fill="#302039"><circle cx="485" cy="317" r="17"/><circle cx="537" cy="317" r="17"/></g>
    </g>
    <path d="M202 725C143 722 143 839 206 839C262 839 271 770 241 739" fill="none" stroke="#f9b72e" stroke-width="34"/>
    <path d="M182 741Q161 773 180 803" stroke="#fff6a2" stroke-width="12" fill="none"/>
  </g>`;

function blossom(x:number,y:number,scale:number,angle:number,color:string) {
  const petal='M0 5C-58-25-79-123-22-126L0-107 22-126C79-123 58-25 0 5Z';
  return `<g transform="translate(${x} ${y}) rotate(${angle}) scale(${scale})" fill="${color}">
    ${[0,72,144,216,288].map(a=>`<path transform="rotate(${a})" d="${petal}"/>`).join('')}
    <circle r="44" fill="#e8316c"/><circle r="26" fill="#ffdc71"/>
  </g>`;
}

const sakura=`
  <path fill="#80dfbf" d="M709 301Q668 178 727 113Q800 193 709 301M771 344Q861 259 946 314Q908 395 771 344"/>
  ${blossom(832,363,.63,15,'#ffd1df')}
  ${blossom(717,299,1.1,-10,'#ff709f')}
  <path fill="#ff91b7" d="M186 182Q284 167 271 256Q180 267 186 182M783 864Q784 785 871 792Q877 882 783 864"/>
  <g fill="#ffafc2"><ellipse cx="299" cy="626" rx="53" ry="25"/><ellipse cx="722" cy="626" rx="53" ry="25"/></g>`;

const relaxedEye=`
  <path d="M-49 -7H49C49 65 -49 65 -49 -7Z"/>
  <path fill="none" stroke="#101010" stroke-width="25" stroke-linecap="round" d="M-61 -8H61"/>`;
const relaxedSmile='<path stroke-width="34" d="M412 642C431 683 495 679 512 638C524 671 565 679 595 641M512 615V638"/>';

const smoke='M898 779C965 737 883 702 938 663';
const rasta=`
  <g fill="none" opacity=".58" stroke-linecap="round">
    <path stroke="#101010" stroke-width="36" d="${smoke}"/><path stroke="#ece7da" stroke-width="20" d="${smoke}"/>
  </g>
  <g transform="translate(591 648) rotate(34)">
    <path fill="#fffaf0" stroke="#101010" stroke-width="26" stroke-linejoin="round"
      d="M0 -13L317 -36Q340 -36 340 0T317 36L0 13Z"/>
    <path fill="#c5bca9" d="M14 4L305 9V35L14 14Z"/>
    <path fill="#ff5839" d="M290 -34L318 -36Q340 -36 340 0T318 36L290 34Q272 0 290 -34Z"/>
    <ellipse cx="322" cy="0" rx="16" ry="29" fill="#ffad42"/>
  </g>`;

const closedEye='<path fill="none" stroke="#101010" stroke-width="33" stroke-linecap="round" d="M-54 0Q-10 11 51 0"/>';
const sleepySmile='<path stroke-width="33" d="M423 646Q467 682 512 637Q556 658 595 641M512 613V638"/>';
const sleepy=`
  <g fill="none" stroke="#ece7da" stroke-linecap="round" stroke-linejoin="round">
    <path stroke-width="20" d="M755 281H806L756 335H809"/>
    <path stroke-width="24" d="M823 143H897L825 221H900"/>
  </g>`;

const horn='<path d="M238 418C195 336 200 220 304 145Q323 132 319 154C306 230 360 282 419 293L317 433Z"/>';
const ivoryHorns=`${horn}<g transform="translate(1024 0) scale(-1 1)">${horn}</g>`;
const devilTufts='<path d="M411 188l-20 -40M512 165v-55M613 188l20 -40"/>';

const jester=`<g fill="#f5f5f5" stroke="none">
  <path d="M344 237C329 168 293 125 245 185C256 88 345 72 426 139C447 45 512 17 586 76C522 72 518 115 550 160C635 64 753 77 779 185C726 126 692 166 680 237Q677 252 659 246Q512 168 365 246Q347 252 344 237Z"/>
  <circle cx="245" cy="190" r="35"/>
  <circle cx="586" cy="76" r="35"/>
  <circle cx="779" cy="190" r="35"/>
</g>`;
const accessories={pirate,sakura,rasta};
type Logo=keyof typeof catalog;
export const logoKeys=Object.keys(catalog) as Logo[];

export function logoArt(original:string, variant:Logo) {
  if (variant==='classic') return original;
  const tufts=/<path d="m372 201[^>]*\/>/;
  if (variant==='crown') return original.replace(tufts,crown);
  if (variant==='jester') return original.replaceAll('#ece7da','#f5f5f5').replace(tufts,jester);
  const face=original.replace(/<path d="M697 484[^>]*\/>/,'');
  const eye=/<ellipse cx="356"[^>]*\/>/;
  const smile=/<path d="M435 645[^>]*\/>/;
  const pair=(art:string)=>[356,668].map(x=>`<g transform="translate(${x} 531)">${art}</g>`).join('');
  if (variant==='sleepy') {
    return face.replace('rotate(-7.4 512 583)','rotate(-16 512 583)')
      .replace(eye,pair(closedEye)).replace(smile,sleepySmile).replace('</svg>',`${sleepy}</svg>`);
  }
  const expression=variant==='rasta' ? face.replace(eye,pair(relaxedEye)).replace(smile,relaxedSmile)
    : face.replace(eye,left=>left+left.replace('cx="356"','cx="668"'));
  if (variant==='devil') {
    return expression.replace(tufts,devilTufts).replace('<path d="M174 578',`${ivoryHorns}$&`);
  }
  return expression.replace(/<\/g>\s*<\/svg>\s*$/,`${accessories[variant]}</g></svg>`);
}
