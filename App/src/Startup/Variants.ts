import { drawEffect } from './Effects.ts';
import type { Kind } from './Selection.ts';

export const beats = {
  jump:   { launch: 1040, land: 1670, accent: 1080 },
  wave:   { launch: 945,  land: 1760, accent: 1110 },
  vinyl:  { launch: 970,  land: 1710, accent: 1090 },
  bounce: { launch: 945,  land: 1720, accent: 1360 },
  dash:   { launch: 965,  land: 1520, accent: 1375 },
  portal: { launch: 960,  land: 1580, accent: 1160 },
  photo:  { launch: 960,  land: 1690, accent: 1000 },
  pixels: { launch: 970,  land: 1710, accent: 1140 },
  stamp:  { launch: 980,  land: 1570, accent: 1570 },
  ice:    { launch: 960,  land: 1690, accent: 1020 },
  drag:   { launch: 1190, land: 1670, accent: 990 },
  glitch: { launch: 1040, land: 1590, accent: 1320 },
  beat:   { launch: 940,  land: 1700, accent: 940 },
  coin:   { launch: 980,  land: 1720, accent: 1490 },
  cat:    { launch: 1220, land: 1770, accent: 1160 },
  encore: { launch: 1280, land: 1790, accent: 970 },
  dive:   { launch: 970,  land: 1720, accent: 1180 },
} satisfies Record<Kind, {launch:number; land:number; accent:number}>;

export function smooth(from:number, to:number, ms:number) {
  const t = Math.max(0, Math.min(1, (ms - from) / (to - from)));
  return t * t * (3 - 2 * t);
}

export function poseAt(kind:Kind, ms:number, dx:number, dy:number, width:number, target:number) {
  const { launch, land } = beats[kind];
  const step = (a:number, b:number) => smooth(a, b, ms);
  const pulse = (peak:number, before:number, after:number) => step(peak - before, peak) - step(peak, peak + after);
  const press = pulse(launch, 110, 110);
  const hit = pulse(land, 80, 120);
  let p = step(launch, land);
  let x = dx * (1 - p), y = dy * (1 - p);
  let angle = 0, squash = .065 * hit, scale = 1, disc = 0, cut = 0, hide = 0;
  let face = 1, roundness = 0;
  switch (kind) {
    case 'jump':
      x += 3 * press;
      y = y * (1 - .94 * p) + 5 * press + 2 * hit;
      squash += .08 * press;
      angle = 4 * press - 12 * Math.sin(Math.PI * p) + 3 * hit;
      break;
    case 'wave': {
      const cycle = p * Math.PI * 3;
      const amplitude = Math.min(width * .8, dy * .28) * Math.sin(Math.PI * p);
      y -= amplitude * Math.sin(cycle);
      angle = -23 * Math.cos(cycle) * Math.sin(Math.PI * p);
      squash = -.045 * Math.sin(cycle);
      break;
    }
    case 'vinyl':
      disc = step(855, 1080) - step(1500, 1710);
      p = step(1090, land);
      x = dx * (1 - p);
      y = dy * (1 - p * p);
      angle = -360 * step(960, land);
      scale = 1 - .16 * disc;
      break;
    case 'bounce': {
      const first = step(launch, 1360), second = step(1360, land);
      const contact = pulse(1360, 55, 65);
      p = .53 * first + .47 * second;
      x = dx * (1 - p);
      y = dy * (1 - p - .39 * Math.sin(Math.PI * first) - .14 * Math.sin(Math.PI * second));
      angle = 13 * Math.sin(Math.PI * first) - 15 * Math.sin(Math.PI * second);
      squash += .13 * press + .18 * contact;
      break;
    }
    case 'dash': {
      const pull = step(launch, 1230) - step(1230, 1380);
      p = step(1230, land);
      x = dx * (1 - p) + width * .45 * pull;
      y = dy * (1 - p) + width * .18 * pull;
      angle = 10 * pull - 13 * Math.sin(Math.PI * p);
      squash += .22 * Math.sin(Math.PI * p) - .1 * pull;
      break;
    }
    case 'portal': {
      // Pass through the lower rim, move while fully clipped, emerge in the header.
      const dive = step(1000, 1290), rise = step(1360, land);
      const lift = pulse(1030, 170, 130);
      p = step(1290, 1360);
      cut = dive - rise;
      x = dx * (1 - p);
      y = dy * (1 - p) + (width * (1 - p) + target * p) * cut - 14 * lift - 6 * pulse(1580, 70, 140);
      angle = -8 * lift;
      squash = -.1 * lift;
      break;
    }
    case 'photo': {
      p = step(1230, land);
      x = dx * (1 - p * p);
      y = dy * (1 - p) + 8 * pulse(1160, 150, 150);
      angle = 10 * step(1010, 1220) - 17 * step(1220, 1460) + 7 * step(1460, land);
      scale = 1 + .14 * pulse(1100, 90, 340);
      break;
    }
    case 'pixels':
      hide = step(960, 1070) - step(1610, land);
      break;
    case 'stamp': {
      const travel = step(960, 1430);
      const slam = step(1430, land);
      p = .77 * travel + .23 * slam;
      x = dx * (1 - travel);
      y = dy * (1 - travel) * (1 - travel) + 6 * hit;
      angle = -12 * Math.sin(Math.PI * travel);
      const lift = step(960, 1290) - slam;
      y += width * .24 * lift;
      scale = 1 + .36 * lift - .13 * hit;
      squash = .15 * hit;
      break;
    }
    case 'ice':
      x = dx * (1 - p * p);
      y *= 1 - .85 * p;
      angle = 13 * Math.sin(1.8 * Math.PI * p) * (1 - p);
      break;
    case 'drag':
      scale -= .12 * (pulse(990, 60, 75) + pulse(1170, 60, 75));
      x *= 1 - .55 * p;
      y *= 1 + .68 * p;
      angle = 7 * Math.sin(p * Math.PI * 2);
      break;
    case 'glitch':
      hide = step(1020, 1080) - step(1540, 1620);
      break;
    case 'beat': {
      const stops = [940, 1240, 1400, 1540, 1700];
      const hops = stops.slice(1).map((stop, i) => step(stops[i], stop));
      p = hops.reduce((sum, t) => sum + t, 0) / hops.length;
      x = dx * (1 - p);
      y = dy * (1 - p) - Math.min(dy * .19, width * .57) * Math.abs(Math.sin(p * Math.PI * 4)) * (1 - p);
      squash = .1 * Math.max(...stops.map(t => pulse(t, 40, 60)));
      break;
    }
    case 'coin':
      p = step(1010, 1500);
      x = dx * (1 - p);
      y = dy * (1 - p) * (1 - .9 * p);
      roundness = step(885, 1020) - step(1500, 1630);
      face = Math.cos(4 * Math.PI * p);
      hide = roundness;
      scale -= .72 * pulse(1510, 135, 210);
      break;
    case 'cat':
      angle = -16 * pulse(1110, 170, 210) + 8 * Math.sin(p * Math.PI * 2);
      y *= 1 - .95 * p;
      scale += .1 * pulse(1170, 115, 140);
      break;
    case 'encore':
      y = y * (1 - .74 * p) - Math.min(dy * .18, width * .5) * pulse(1090, 160, 180);
      angle = 15 * pulse(1250, 150, 170);
      scale += .16 * pulse(1090, 130, 170);
      break;
    case 'dive': {
      const dive = step(950, 1180);
      p = step(1180, land);
      x = dx * (1 - p);
      y = (dy + Math.min(width * .82, dy * .55) * dive) * (1 - p) * (1 - .92 * p);
      angle = 23 * Math.sin(Math.PI * dive) - 19 * Math.sin(Math.PI * p);
      squash = .15 * pulse(1180, 90, 125);
      break;
    }
  }
  return { p, x, y, angle, squash, scale, disc, cut, hide, face:Math.abs(face), roundness };
}

export type Pose = ReturnType<typeof poseAt>;
export type Center = { x:number; y:number; width:number; height:number };

function sampleLogo(img:HTMLImageElement) {
  const grid = document.createElement('canvas');
  const n = 16;
  grid.width = grid.height = n;
  const context = grid.getContext('2d')!;
  const cells: {col:number;row:number;seed:number;color:string}[] = [];
  if (img.naturalWidth) {
    context.drawImage(img, 0, 0, n, n);
    const rgba = context.getImageData(0, 0, n, n).data;
    for (let i = 0; i < n * n; i++) {
      if (rgba[4 * i + 3] < 128) continue;
      cells.push({ col: (i % n + .5) / n - .5, row: (Math.floor(i / n) + .5) / n - .5,
        seed: i * 37 % 97 / 97, color: rgba[4 * i] > 112 ? '#ece7da' : '#101010' });
    }
  }
  return { n, cells };
}

export function createEffects(canvas:HTMLCanvasElement, logo:HTMLImageElement) {
  const ctx = canvas.getContext('2d')!;
  let pixels:ReturnType<typeof sampleLogo> | undefined;
  let left = 0, top = 0, dirty = false;
  function resize() {
    const rect = canvas.getBoundingClientRect();
    const density = Math.min(2, devicePixelRatio);
    canvas.width = Math.round(rect.width * density);
    canvas.height = Math.round(rect.height * density);
    left = rect.left;
    top = rect.top;
    ctx.setTransform(density, 0, 0, density, 0, 0);
  }

  function ring(x:number, y:number, w:number, h:number, opacity:number, thickness = 2) {
    if (opacity <= 0) return;
    ctx.globalAlpha = opacity;
    ctx.lineWidth = thickness;
    ctx.beginPath();
    ctx.ellipse(x, y, w, h, 0, 0, Math.PI * 2);
    ctx.stroke();
  }

  function box(x:number, y:number, w:number, h:number, radius:number, color:string) {
    ctx.fillStyle = color;
    ctx.beginPath();
    ctx.roundRect(x, y, w, h, radius);
    ctx.fill();
  }

  function render(kind:Kind, pose:Pose, time:number, start:Center, end:Center) {
    const ease = (a:number,b:number) => smooth(a,b,time);
    if (dirty) ctx.clearRect(0, 0, canvas.width, canvas.height);
    dirty = kind !== 'jump' && time >= 800 && time < 1950;
    if (!dirty) return;
    const w = start.width;
    const dx = start.x - end.x, dy = start.y - end.y;
    const ex = end.x - left, ey = end.y - top;
    const x = ex + pose.x, y = ey + pose.y;
    const dark = document.documentElement.dataset.tone === 'dark';
    ctx.strokeStyle = ctx.fillStyle = dark ? '#ffae86' : '#dd603d';
    ctx.lineCap = 'round';
    ctx.save();
    if (kind === 'wave') {
      ctx.strokeStyle = dark ? '#9ce6ff' : '#3699b6';
      for (let i = 0; i < 11; i++) {
        const birth = 985 + i * 61;
        const age = ease(birth, birth + 340);
        if (age === 0 || age === 1) continue;
        const trail = poseAt(kind, birth, dx, dy, w, end.width);
        const radius = (3 + (i * 7 % 5)) * (1 + age * .6);
        ring(ex + trail.x + w * (.38 + age * .4), ey + trail.y - age * w * .6 + (i % 3 - 1) * 14,
          radius, radius, .8 * Math.sin(Math.PI * age), 1.8);
      }
    } else if (kind === 'vinyl') {
      ctx.font = `bold ${Math.round(w * .34)}px Segoe UI Symbol, sans-serif`;
      for (let i = 0; i < 4; i++) {
        const age = ease(910 + 130 * i, 1310 + 130 * i);
        if (age === 0 || age === 1) continue;
        const at = poseAt(kind, 965 + 130 * i, dx, dy, w, end.width);
        ctx.globalAlpha = Math.sin(Math.PI * age);
        ctx.fillText(i % 2 ? '♫' : '♪', ex + at.x + w * (i % 2 ? .65 : -.94), ey + at.y - w * (.2 + age));
      }
    } else if (kind === 'bounce') {
      const impact = ease(1310, 1580);
      const ground = poseAt(kind, 1360, dx, dy, w, end.width);
      const r = (.47 * w + .53 * end.width) / 2;
      ring(ex + ground.x, ey + ground.y + r * .84, r * (1 + 1.5 * impact), 5 + impact * 7, ease(1310, 1360) - impact);
    } else if (kind === 'dash') {
      for (let i = -1; i <= 1; i++) {
        const tail = poseAt(kind, time - (i ? 84 : 130), dx, dy, w, end.width);
        ctx.globalAlpha = .8 * (ease(1230, 1370) - ease(1510, 1650));
        ctx.lineWidth = i ? 3 : 5;
        ctx.beginPath();
        ctx.moveTo(ex + tail.x, ey + tail.y + i * 14);
        ctx.lineTo(x, y + i * 14);
        ctx.stroke();
      }
    } else if (kind === 'portal') {
      for (const [point, open, close] of [[start, 880, 1290], [end, 1220, 1580]] as const) {
        const amount = ease(open, open + 140) - ease(close, close + 140);
        const radius = point.width * .76 * amount;
        const rim = point.y - top + point.width / 2;
        ring(point.x - left, rim, radius, radius * .16, amount, 3);
        ring(point.x - left, rim, radius * 1.18, radius * .26, amount * .45, 1.4);
      }
    } else if (kind === 'pixels') {
      pixels ??= sampleLogo(logo);
      ctx.globalAlpha = pose.hide;
      for (const cell of pixels.cells) {
        const t = ease(1020 + 205 * cell.seed, 1430 + 205 * cell.seed);
        const spread = Math.sin(t * Math.PI);
        const size = w + (end.width - w) * t;
        const px = ex + dx * (1 - t) + cell.col * (size + spread * w * 1.55);
        const py = ey + dy * (1 - t) + cell.row * (size + spread * w * 1.65) - spread * dy * .21;
        const unit = Math.round(size / pixels.n * (1 + spread * .33));
        ctx.fillStyle = cell.color;
        ctx.fillRect(Math.round(px - unit / 2), Math.round(py - unit / 2), unit + 1, unit + 1);
      }
    } else if (kind === 'stamp') {
      const impact = ease(1550, 1820);
      const size = end.width;
      ctx.translate(ex, ey);
      ctx.globalAlpha = ease(1500, 1570) - impact;
      ctx.lineWidth = 2;
      for (let i = 0; i < 8; i++) {
        ctx.rotate(Math.PI / 4);
        ctx.beginPath();ctx.moveTo(size * (.61 + .36 * impact), 0);ctx.lineTo(size * (.79 + .42 * impact), 0);ctx.stroke();
      }
      const mark = ease(1100, 1350) - ease(1550, 1750);
      ctx.globalAlpha = mark;
      ctx.setLineDash([3, 4]);
      ctx.rotate(-.12);
      ctx.beginPath();ctx.roundRect(-size * .62, -size * .62, size * 1.24, size * 1.24, size * .32);ctx.stroke();
    } else {
      drawEffect(kind, { ctx, pose, x, y, ex, ey, dx, dy, w, dark, box, ring, logo, time, end, ease });
    }
    ctx.restore();
  }
  return { resize, render };
}
