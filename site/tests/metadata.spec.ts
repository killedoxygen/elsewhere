import { expect, test } from '@playwright/test';
import sharp from 'sharp';

const origin = 'https://files.serevant.dev';
test.use({ javaScriptEnabled: false });

test('links have page-specific previews without JavaScript', async ({ page }) => {
  const meta = (selector: string) => page.locator(`head meta[${selector}]`).getAttribute('content');
  for (const path of ['/', '/install/macos/']) {
    await page.goto(path);
    const url = new URL(path, origin).href;
    await expect(page.locator('link[rel="canonical"]')).toHaveAttribute('href', url);
    expect(await meta('property="og:url"')).toBe(url);

    const title = await page.title();
    const description = await meta('name="description"');
    expect(title).toContain('Elsewhere');
    expect(description).toBeTruthy();
    for (const text of [title, description]) {
      expect(text).not.toMatch(/\u2014|\.$/);
    }
    if (path === '/install/macos/') expect(title).toContain('macOS');
    expect(await meta('property="og:title"')).toBe(title);
    expect(await meta('property="og:description"')).toBe(description);
    expect(await meta('name="twitter:title"')).toBe(title);
    expect(await meta('name="twitter:description"')).toBe(description);
    expect(await meta('name="twitter:card"')).toBe('summary_large_image');
    expect(await meta('property="og:image:alt"')).toBeTruthy();
    expect(await meta('name="twitter:image:alt"')).toBe(await meta('property="og:image:alt"'));
    expect(await meta('name="twitter:image"')).toBe(await meta('property="og:image"'));
  }
});

test('the published card matches its declared dimensions and format', async ({ page, request }) => {
  await page.goto('/');
  const image = (property: string) => page.locator(`meta[property="og:image${property}"]`).getAttribute('content');
  const url = new URL((await image(''))!);
  expect(url.origin).toBe(origin);
  const response = await request.get(url.pathname);
  expect(response.ok()).toBe(true);
  expect(response.headers()['content-type']).toBe(await image(':type'));
  const { width, height, format } = await sharp(await response.body()).metadata();
  expect({ width, height, format }).toEqual({ width: 1200, height: 630, format: 'png' });
  expect(Number(await image(':width'))).toBe(width);
  expect(Number(await image(':height'))).toBe(height);
});
