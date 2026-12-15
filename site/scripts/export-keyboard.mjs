// From site, run npm run build && node scripts/export-keyboard.mjs.
// The native app uses the resulting assets offline.
// The only change to its appearance is removing the perspective and rotation.
import { chromium } from '@playwright/test';
import { mkdir, writeFile } from 'node:fs/promises';
import { fileURLToPath } from 'node:url';
import sharp from 'sharp';

const dest = new URL('../../assets/keyboard/', import.meta.url);
await mkdir(dest, {recursive: true});
const browser = await chromium.launch({executablePath: process.env.CHROMIUM});
try {
  const page = await browser.newPage({viewport: {width: 960, height: 440}, deviceScaleFactor: 2});
  const dist = new URL('../dist/', import.meta.url);
  await page.route('**/*', route => {
    const path = new URL(route.request().url()).pathname;
    if (path === '/') return route.fulfill({ path: fileURLToPath(new URL('index.html', dist)) });
    if (/^\/_astro\/[^/]+\.(css|woff2)$/.test(path))
      return route.fulfill({path: fileURLToPath(new URL('.' + path, dist))});
    return route.abort();
  });
  await page.goto('http://elsewhere.test/');
  await page.evaluate(() => {
    const keyboard = document.querySelector('.keyboard');
    document.body.replaceChildren(keyboard);
    document.documentElement.dataset.os = 'linux';
    for (const key of keyboard.querySelectorAll('[data-cap]')) key.removeAttribute('data-down');
  });
  await page.addStyleTag({ content: `
    html, body { background: transparent !important }
    .keyboard { width: 800px; margin: 0 !important; position: absolute; left: 80px; top: 56px; perspective: none !important }
    .keyboard__deck { transform: none !important }
    *, *::before { transition: none !important }
  `});
  await page.evaluate(() => document.fonts.ready);
  // Hit regions extend to the midpoint of the gap between adjacent caps.
  const layout = await page.evaluate(() => {
    const deck = document.querySelector('.keyboard__deck').getBoundingClientRect();
    const keys = [...document.querySelectorAll('[data-cap]')].map(cap => {
      const r = cap.getBoundingClientRect();
      const css = getComputedStyle(cap);
      const left = Math.round(2 * (r.left - parseFloat(css.marginLeft)));
      const top = Math.round(2 * (r.top - parseFloat(css.marginTop)));
      const width = Math.round(2 * (r.right + parseFloat(css.marginRight))) - left;
      const height = Math.round(2 * (r.bottom + parseFloat(css.marginBottom))) - top;
      return { key: cap.dataset.cap, left, top, width, height };
    });
    return { x: 2 * deck.x, y: 2 * deck.y, width: 2 * deck.width, height: 2 * deck.height, keys };
  });
  const capture = () => page.screenshot({omitBackground:true});
  if (layout.width !== 1600 || layout.keys[0].top !== layout.keys[1].top)
    throw new Error('Expected the straight, 800px-wide landing keyboard');
  const layers = [];
  for (const alternate of [false, true]) {
    // The alternate layer supplies the macOS Command caps and Fn legends.
    if (alternate) await page.evaluate(() => {
      document.documentElement.dataset.os = 'macos';
      const numbers = document.querySelector('.keyboard__row').children;
      for (let i = 1; i <= 12; ++i) numbers[i].textContent = 'F' + i;
      numbers[13].textContent = 'del';
      for (const key of document.querySelectorAll('[data-cap]')) key.removeAttribute('data-down');
    });
    const idle = await capture();
    const tiles = [];
    // Four checkerboard passes keep adjacent keys from lighting one another.
    for (let pass = 0; pass < 4; ++pass) {
      const indices = await page.evaluate(pass => {
        let i = 0;
        const selected = [];
        document.querySelectorAll('.keyboard__row').forEach((row, y) => {
          [...row.children].forEach((key, x) => {
            const down = 2 * (y % 2) + x % 2 === pass;
            key.toggleAttribute('data-down', down);
            if (down) selected.push(i);
            i++;
          });
        });
        return selected;
      }, pass);
      const frame = await capture();
      for (const i of indices) {
        const {key, ...box} = layout.keys[i];
        if (alternate && key !== 'cmd' && i > 13) continue;
        const crop = async (input, y) => ({
          left: box.left, top: box.top + y, input: await sharp(input).extract(box).png().toBuffer(),
        });
        if (alternate) tiles.push(await crop(idle, 0));
        tiles.push(await crop(frame, 880));
      }
    }
    const sheet = sharp({create: {width: 1920, height: 1760, channels: 4, background: '#0000'}});
    if (!alternate) tiles.unshift({input: idle, left: 0, top: 0});
    layers.push(await sheet.composite(tiles).png().toBuffer());
  }
  await writeFile(new URL('layout.json', dest), JSON.stringify(layout) + '\n');
  await sharp({create: {width: 1920, height: 3520, channels: 4, background: '#0000'}})
    .composite(layers.map((input, i) => ({input, left: 0, top: i * 1760})))
    .png({compressionLevel: 9}).toFile(fileURLToPath(new URL('keys.png', dest)));
} finally {
  await browser.close();
}
