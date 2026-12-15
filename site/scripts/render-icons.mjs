// Run node site/scripts/render-icons.mjs after changing either SVG.
import { fileURLToPath } from 'node:url';
import sharp from 'sharp';

const path = name => fileURLToPath(new URL(name, import.meta.url));
const app = path('../../assets/elsewhere.svg');
const tab = path('../public/favicon.svg');

for (const [size, suffix] of [[256, ''], [1024, '@4x']]) {
  await sharp(app, { density: 576 })
    .resize(size)
    .png()
    .toFile(path(`../../assets/elsewhere${suffix}.png`));
}

await sharp(tab).resize(32).png().toFile(path('../public/favicon.png'));

// Give the home screen mask an opaque, full-bleed tile.
const background = '#161316';
await sharp(tab, { density: 144 })
  .resize(148)
  .flatten({ background })
  .extend({ top: 16, right: 16, bottom: 16, left: 16, background })
  .png()
  .toFile(path('../public/apple-touch-icon.png'));
