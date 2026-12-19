// Render the built wordmark and illustration without running a server or the page scripts.
import { fileURLToPath } from 'node:url';
import sharp from 'sharp';
import { withBuiltPage } from './built-page.mjs';

await withBuiltPage({
  origin: 'https://elsewhere.test/',
  viewport: { width: 1200, height: 630 },
  javaScriptEnabled: false,
  reducedMotion: 'reduce',
}, async page => {
  await page.evaluate(() => document.fonts.ready);

  // Keep the split through the w and the change of ink on the same axis.
  const card = await page.screenshot({
    style: `
      .wall { display: block; padding: 0; }
      .wall .hero { grid-template-rows: 0 251px 342px 1fr; min-height: 100vh; }
      .hero .hero__bar, .hero .room > *, .wall main, .wall footer { display: none; }
      .hero .hero__name { --name-width: 94cqi; margin-block: 0; align-self: end; }
      .hero .room { border-radius: 0; }
      .hero .folder__print { --width: 91cqi; block-size: calc(var(--width) * 5 / 18); }
    `,
  });
  const output = fileURLToPath(new URL('../public/elsewhere.png', import.meta.url));
  await sharp(card).resize(1200).png({ compressionLevel: 9 }).toFile(output);
});
