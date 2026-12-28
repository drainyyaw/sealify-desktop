import { chromium } from 'playwright-core';
import { mkdir, readFile, writeFile } from 'node:fs/promises';

const output = new URL('../../target/setup/', import.meta.url);
await mkdir(output, { recursive: true });
const data = async (file, type) => `data:${type};base64,${(await readFile(new URL(file, import.meta.url))).toString('base64')}`;
const assets = {
  sky: await data('../../Installer/Art/Backdrop.jpg', 'image/jpeg'),
  seal: await data('../src/Seal.svg', 'image/svg+xml'),
  font: await data('../src/Assets/Manrope-Latin.woff2', 'font/woff2'),
};

const browser = await chromium.launch({ channel: 'msedge', headless: true });
try {
  const page = await browser.newPage();
  const { artwork, vinyl } = await page.evaluate(async ({ sky, seal, font }) => {
    const image = async src => {
      const img = new Image();
      img.src = src;
      await img.decode();
      return img;
    };
    const [scene, logo] = await Promise.all([sky, seal].map(image));
    const face = new FontFace('Manrope', `url(${font})`, { weight: '400 800' });
    document.fonts.add(await face.load());
    const canvas = document.createElement('canvas');
    const scale = 2, width = 600, height = 488;
    canvas.width = width * scale;
    canvas.height = height * scale;
    const c = canvas.getContext('2d');
    c.scale(scale, scale);
    c.imageSmoothingQuality = 'high';
    const water = 620;
    c.drawImage(scene, 0, 0, scene.width, water, -10, -4, 570, 295);
    c.drawImage(scene, 0, water, scene.width, scene.height - water, -10, 291, 570, height - 291);
    function wash(gradient, colors) {
      for (const [stop, color] of colors) gradient.addColorStop(stop, color);
      c.fillStyle = gradient;
      c.fillRect(0, 0, width, height);
    }
    wash(c.createLinearGradient(0, 0, 0, height), [[0, '#fffaf233'], [.56, '#fff9f20a'], [1, '#ffebd62a']]);
    wash(c.createLinearGradient(0, 0, width, 0), [[.43, '#fff9f200'], [.57, '#fff9f228'], [.74, '#fff9f2ee'], [.92, '#fff9f2']]);
    wash(c.createRadialGradient(68, 38, 0, 68, 38, 155), [[0, '#fff9f2ef'], [.45, '#fff9f2a8'], [1, '#fff9f200']]);
    c.drawImage(logo, 30, 27, 36, 36);
    c.fillStyle = '#2d2621';
    c.font = '800 26px Manrope';
    c.letterSpacing = '-1.7px';
    c.fillText('sealify', 75, 53);
    const artwork = canvas.toDataURL().split(',')[1];

    canvas.width = canvas.height = 200 * scale;
    c.scale(scale, scale);
    c.translate(100, 100);
    c.scale(1.07, 1.07);
    const circle = (radius, fill) => {
      c.beginPath();
      c.arc(0, 0, radius, 0, 2 * Math.PI);
      c.fillStyle = fill;
      c.fill();
    };
    circle(92, '#130f0f');
    const reflection = c.createConicGradient(-.54, 0, 0);
    ['#121012','#272426','#131112','#242124','#575251','#252223','#111012','#302b2a',
      '#171516','#292523','#555053','#282425','#121012'].forEach((col, i) => reflection.addColorStop(i / 12, col));
    circle(91, reflection);
    for (let r = 38; r < 90; r += 1.2) {
      c.beginPath();
      c.arc(0, 0, r, 0, 2 * Math.PI);
      c.strokeStyle = '#ffffff2b';
      c.lineWidth = .46;
      c.stroke();
      if (Math.floor(r) % 14 === 0) r += 1.8;
    }
    circle(35, '#171313');
    circle(32, '#fa874b');
    circle(30.8, '#f2a35e');
    circle(22, '#dd5b32');
    circle(5, '#ffdd98');
    circle(3, '#60241c');
    c.beginPath();
    c.arc(0, 0, 27, -.9, .18);
    c.lineCap = 'round';
    c.lineWidth = 2;
    c.strokeStyle = '#fff1c4cf';
    c.stroke();
    return { artwork, vinyl: canvas.toDataURL().split(',')[1] };
  }, assets);
  await writeFile(new URL('Artwork.png', output), Buffer.from(artwork, 'base64'));
  await writeFile(new URL('Vinyl.png', output), Buffer.from(vinyl, 'base64'));
} finally {
  await browser.close();
}
