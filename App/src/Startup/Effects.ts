import type { Center, Pose } from './Variants.ts';
import type { Kind } from './Selection.ts';

type Frame = {
  ctx: CanvasRenderingContext2D; pose: Pose; end: Center;
  x:number; y:number; ex:number; ey:number; dx:number; dy:number; w:number; time:number;
  dark:boolean; logo:HTMLImageElement;
  ease:(a:number,b:number)=>number;
  box:(x:number,y:number,w:number,h:number,radius:number,color:string)=>void;
  ring:(x:number,y:number,w:number,h:number,opacity:number,thickness?:number)=>void;
};

// All geometry is derived from the playhead so that pausing, resizing and seeking agree.
export function drawEffect(kind:Kind, { ctx, pose, x, y, ex, ey, dx, dy, w, dark, box, ring, logo, time, end, ease }:Frame) {
  const { p, scale, angle } = pose;
  const sx = ex + dx, sy = ey + dy;
  const side = ((1 - p) * w + p * end.width) * scale;
  const accent = dark ? '#ffb190' : '#e7613d';
  const blue = dark ? '#86dcff' : '#3195c6';
  const ink = dark ? '#fff2e6' : '#31282e';
  const fade = (a:number, b:number, c:number, d:number) => ease(a, b) - ease(c, d);
  const pi = Math.PI;
  const path = (points:number[][], color:string, width = 0) => {
    ctx.beginPath();
    for (const [px, py] of points) ctx.lineTo(px, py);
    if (width) {
      ctx.strokeStyle = color;
      ctx.lineWidth = width;
      ctx.stroke();
    } else {
      ctx.fillStyle = color;
      ctx.fill();
    }
  };
  const ellipse = (px:number, py:number, rx:number, ry:number, color:string) => {
    ctx.fillStyle = color;
    ctx.beginPath();
    ctx.ellipse(px, py, rx, ry, 0, 0, pi * 2);
    ctx.fill();
  };
  ctx.lineJoin = 'round';

  switch (kind) {
    case 'ice': {
      for (let i = 0; i < 32; i++) {
        const t = p * i / 32;
        const px = ex + dx * (1 - t * t);
        const py = ey + dy * (1 - t) * (1 - .85 * t);
        const length = w * (1 - t) + end.width * t;
        ctx.globalAlpha = .52 * i / 32 * (1 - ease(1550, 1770));
        ellipse(px, py + length * .46, length * .6, length * .1, '#9cdfff');
        if (i % 4 === 0) {
          const r = 2 + i % 5;
          path([[px, py], [px + r, py - 2 * r], [px + 2 * r, py], [px + r, py + 2 * r]], blue);
        }
      }
      break;
    }
    case 'photo': {
      ctx.translate(x, y);
      ctx.rotate(angle * pi / 180);
      ctx.globalAlpha = fade(975, 1090, 1460, 1640);
      ctx.shadowBlur = 12;
      ctx.shadowColor = '#36231250';
      ctx.shadowOffsetY = 4;
      box(-side * .59, -side * .59, side * 1.18, side * 1.4, 4, '#fffffa');
      ctx.shadowBlur = ctx.shadowOffsetY = 0;
      box(-side * .28, side * .64, side * .56, side * .035, 2, '#d3b89f');
      ctx.globalAlpha = fade(835, 965, 1020, 1140);
      for (let i = 0; i < 4; i++) {
        ctx.rotate(pi / 2);
        path([[side * .47, side * .68], [side * .68, side * .68], [side * .68, side * .47]], accent, 2.5);
      }
      const flash = fade(960, 1000, 1000, 1150) * side * .49;
      ctx.translate(.64 * side, -.64 * side);
      ctx.fillStyle = '#ffbd59';
      ctx.beginPath();
      ctx.moveTo(0, -flash);
      ctx.quadraticCurveTo(0, 0, flash * .78, 0);
      ctx.quadraticCurveTo(0, 0, 0, flash);
      ctx.quadraticCurveTo(0, 0, -flash * .78, 0);
      ctx.quadraticCurveTo(0, 0, 0, -flash);
      ctx.fill();
      break;
    }
    case 'drag': {
      const approach = 1 - ease(805, 990) + ease(1650, 1840);
      const px = x + side * .42 + w * .77 * approach;
      const py = y + side * .42 + w * .42 * approach;
      for (const click of [990, 1170]) {
        const t = ease(click, click + 185);
        ctx.strokeStyle = accent;
        ring(px, py, 28 * t, 28 * t, Math.sin(pi * t));
      }
      ctx.globalAlpha = fade(805, 940, 1670, 1820);
      ctx.translate(px, py);
      const cursor = [[0, 0], [8, 32], [14, 23], [22, 35], [28, 31], [20, 19], [31, 17], [0, 0]];
      path(cursor, '#fff', 4);path(cursor, '#272733');
      break;
    }
    case 'glitch': {
      if (!pose.hide || !logo.naturalWidth) break;
      ctx.globalAlpha = pose.hide;
      for (let i = 0; i < 10; i++) {
        const delay = i * 17 % 113;
        const t = ease(1080 + delay, 1450 + delay);
        const s = w + (end.width - w) * t;
        const px = sx - dx * t - s / 2 + Math.sin(i * 19 + Math.floor(time / 68)) * 18 * Math.sin(pi * t);
        const py = sy - dy * t + s * (i / 10 - .5);
        const sh = logo.naturalHeight / 10;
        box(px - 5, py, s + 10, s / 10, 0, i % 2 ? '#ff547f' : '#4bd9dd');
        ctx.drawImage(logo, 0, i * sh, logo.naturalWidth, sh, px, py, s, s / 10 + 1);
      }
      break;
    }
    case 'beat': {
      ctx.globalAlpha = fade(880, 1000, 1610, 1820);
      const gap = dx / 24;
      for (let i = 0; i <= 24; i++) {
        const t = i / 24;
        const h = 9 + (16 + 30 * Math.abs(Math.sin(i * 3.72 + time / 92))) * (1 - t * .64);
        const base = sy - t * dy + (w * (1 - t) + end.width * t) / 2;
        box(sx - i * gap - gap * .31, base, gap * .62, h, 5, t <= p ? accent : dark ? '#694e83' : '#d8b5f6');
      }
      break;
    }
    case 'coin': {
      ctx.globalAlpha = fade(1200, 1390, 1520, 1730);
      box(ex - 5, ey - end.width * .63, 10, end.width * 1.26, 5, ink);
      if (!pose.roundness) break;
      ctx.globalAlpha = pose.roundness;
      ctx.translate(x, y);
      ctx.scale(Math.max(.09, pose.face), 1);
      ellipse(0, 3, side * .56, side * .56, '#b76415');
      ellipse(0, 0, side * .56, side * .56, '#ffd760');
      ctx.strokeStyle = '#b97724';
      ring(0, 0, side * .46, side * .46, pose.roundness, 2);
      ctx.beginPath();ctx.arc(0, 0, side * .38, 0, 2 * pi);ctx.clip();
      ctx.drawImage(logo, -side * .42, -side * .42, side * .84, side * .84);
      break;
    }
    case 'cat': {
      const ears = fade(840, 1050, 1410, 1670);
      ctx.globalAlpha = ears;
      ctx.translate(x, y);
      ctx.rotate(angle * pi / 180);
      ctx.scale(side, side);
      for (const sign of [-1, 1]) {
        ctx.save();ctx.scale(sign, 1);
        const tip = -.41 - .39 * ears;
        path([[.04, -.41], [.43, tip], [.49, -.24]], '#101010');
        path([[.18, -.48], [.38, tip + .12], [.43, -.4]], '#ff97a5');
        for (const k of [-1, 0, 1]) path([[.42, .14], [.76, .14 + k * .13]], ink, .028);
        ctx.restore();
      }
      break;
    }
    case 'encore': {
      const show = fade(870, 1020, 1450, 1780);
      ctx.globalAlpha = show;
      for (const k of [-1, 1]) {
        path([[sx + k * dx * .84, 0], [x - side, y + side * .6], [x + side, y + side * .6]], '#ffc15544');
      }
      for (let i = 0; i < 46; i++) {
        const t = ease(910 + i % 7 * 41, 1490 + i % 7 * 54);
        const px = sx + Math.sin(i * 13) * dx * .9 * t;
        const py = sy + w * .5 - (dy + w * .45) * Math.sin(t * pi) * (.45 + i % 8 * .08);
        box(px, py, 5, 9, 1, ['#e86051','#f9b027','#539ac7','#ae6dda'][i % 4]);
      }
      ctx.translate(x, y);ctx.rotate(angle * pi / 180);ctx.scale(side, side);
      path([[-.33,-.76],[-.14,-.62],[0,-.88],[.15,-.62],[.33,-.76],[.26,-.46],[-.26,-.46]], '#ffbd2f');
      ellipse(0,-.59,.044,.044,'#c03a53');
      break;
    }
    case 'dive': {
      const level = sy + Math.min(w * .82, dy * .55) + w * .36;
      ctx.strokeStyle = blue;
      const ripple = ease(1160, 1700);
      const opacity = fade(860, 1030, 1390, 1720);
      ring(sx, level, w * (.98 + ripple * .65), w * .125, opacity, 3);
      ring(sx, level, w * (.62 + ripple * .65), w * .067, opacity * .6, 2);
      for (let i = 0; i < 18; i++) {
        const age = ease(1140 + i % 5 * 11, 1480 + i % 6 * 45);
        ctx.globalAlpha = Math.sin(pi * age);
        const sign = i % 2 ? 1 : -1;
        const h = (i % 7 + 4) * .16 * w;
        ellipse(sx + sign * w * (.25 + age * (1 + i % 4 * .3)), level - Math.sin(pi * age) * h,
          2 + i % 4, 5 + i % 5, i % 3 ? blue : '#6bcceb');
      }
      break;
    }
  }
}
