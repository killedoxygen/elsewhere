// Render the built wordmark and illustration without running a server or the page scripts.
import { fileURLToPath } from 'node:url';
import { chromium } from '@playwright/test';
import sharp from 'sharp';

const path = name => fileURLToPath(new URL(name, import.meta.url));
const browser = await chromium.launch({ executablePath: process.env.CHROMIUM });
try {
  const page = await browser.newPage({
    viewport: { width: 1200, height: 630 },
    deviceScaleFactor: 2,
    javaScriptEnabled: false,
    reducedMotion: 'reduce',
  });
  await page.route('**/*', route => {
    const { pathname } = new URL(route.request().url());
    return route.fulfill({ path: path(`../dist${pathname === '/' ? '/index.html' : pathname}`) });
  });
  await page.goto('https://elsewhere.test/');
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
  await sharp(card).resize(1200).png({ compressionLevel: 9 }).toFile(path('../public/elsewhere.png'));
} finally {
  await browser.close();
}
