import { chromium } from '@playwright/test';
import { fileURLToPath } from 'node:url';

const dist = new URL('../dist/', import.meta.url);

// Serve the build from disk. Each export controls which assets its page can load.
export async function withBuiltPage({ origin, allowAsset, ...options }, render) {
  const browser = await chromium.launch({ executablePath: process.env.CHROMIUM });
  try {
    const page = await browser.newPage({ deviceScaleFactor: 2, ...options });
    await page.route('**/*', route => {
      const { pathname } = new URL(route.request().url());
      if (pathname !== '/' && allowAsset && !allowAsset(pathname)) return route.abort();
      const file = pathname === '/' ? 'index.html' : '.' + pathname;
      return route.fulfill({ path: fileURLToPath(new URL(file, dist)) });
    });
    await page.goto(origin);
    await render(page);
  } finally {
    await browser.close();
  }
}
