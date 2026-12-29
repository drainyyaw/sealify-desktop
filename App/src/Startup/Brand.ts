import type { Kind } from './Selection.ts';
import { beats, createEffects, poseAt, smooth, type Center } from './Variants.ts';

export function center(element: Element): Center {
  const { x, y, width, height } = element.getBoundingClientRect();
  return { x: x + width / 2, y: y + height / 2, width, height };
}

export type Layout = { start:Center; end:Center; label:Center; title:Center; labelScale:number };

// Both views render relative to the header. The player uses the loader as the moving element.
export function createBrand(seal:HTMLElement, word:HTMLElement, canvas:HTMLCanvasElement,
  logo:HTMLImageElement, fromLoader = false) {
  const effects = createEffects(canvas, logo);
  const eye = seal.querySelector('ellipse');
  function render(kind:Kind, time:number, {start, end, label, title, labelScale}:Layout) {
    const pose = poseAt(kind, time, start.x - end.x, start.y - end.y, start.width, end.width);
    const { p, x, y, angle, squash, disc, cut } = pose;
    const base = fromLoader ? start : end;
    const size = (start.width * (1 - p) + end.width * p) / base.width * pose.scale;
    seal.style.transform = `translate(${x + end.x - base.x}px,${y + end.y - base.y}px) rotate(${angle}deg) scale(${size * (1 + squash) * pose.face},${size * (1 - squash)})`;
    seal.style.setProperty('--shadow', String(1 - p));
    seal.style.setProperty('--disc', String(disc));
    seal.style.setProperty('--roundness', String(pose.roundness));
    seal.style.opacity = String(1 - pose.hide);
    seal.style.clipPath = cut ? `inset(0 0 ${cut * 100}% 0 round 24% 24% 0 0)` : '';
    if (eye) eye.style.transform = `scaleY(${1 - .87 * (smooth(936,1000,time) - smooth(1020,1100,time))})`;
    effects.render(kind, pose, time, start, end);

    const turn = p * Math.PI / 2;
    let tx = x + (title.x - end.x) * (Math.sin(turn) - 1) + start.width * .25 * Math.sin(p * Math.PI);
    let ty = y + (label.y - start.y) * Math.cos(turn) + (title.y - end.y) * (Math.sin(turn) - 1);
    let scale = 1 + (labelScale - 1) * (1 - p);
    if (!['jump', 'wave', 'bounce'].includes(kind)) {
      const { land } = beats[kind];
      const exit = smooth(830, 1020, time), enter = smooth(land - 40, land + 190, time);
      word.style.opacity = String(1 - exit + enter);
      if (time < 1200) {
        tx = label.x - title.x;
        ty = label.y - title.y + 10 * exit;
      } else {
        tx = -9 * (1 - enter);
        ty = 0;
        scale = 1;
      }
    } else word.style.opacity = '1';
    if (fromLoader) {
      tx += title.x - label.x;
      ty += title.y - label.y;
      scale /= labelScale;
    }
    word.style.transform = `translate(${tx}px,${ty}px) scale(${scale})`;
    if (!fromLoader && time >= beats[kind].land + 190) seal.style.transform = word.style.transform = 'none';
  }
  return { render, resize:effects.resize };
}
