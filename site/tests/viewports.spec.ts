import { expect, test } from '@playwright/test';

const viewports = [
  [280, 653], [320, 480], [320, 568], [360, 640], [360, 740], [375, 667], [390, 711], [390, 844], [430, 932],
  [480, 320], [568, 320], [844, 390], [600, 960], [768, 1024], [820, 1180],
  [1024, 768], [1180, 820], [1280, 720], [1366, 768], [1440, 850], [1440, 900],
  [1728, 1117], [1920, 1080], [2560, 1440], [3440, 1440],
] as const;

for (const [width, height] of viewports) {
  test(`layout at ${width}x${height}`, async ({ page }, testInfo) => {
    const errors: string[] = [];
    page.on('pageerror', (error) => errors.push(error.message));
    await page.setViewportSize({ width, height });
    await page.goto('/');
    const overflow = await page.evaluate(async () => {
      await document.fonts.ready;
      await Promise.all([...document.images].map((image) => {
        image.loading = 'eager';
        return image.decode();
      }));

      const { scrollWidth, clientWidth } = document.documentElement;
      const wide = scrollWidth > clientWidth ? ['document'] : [];
      for (const el of document.querySelectorAll('body *')) {
        // The illustration, screenshots and footer lettering are cropped intentionally.
        if (el.closest('.folder, .depth, .panes__shot, .footer__name')) continue;
        const { left, right, width } = el.getBoundingClientRect();
        if (width && (left < -1 || right > clientWidth + 1)) {
          wide.push(`${el.tagName}.${el.getAttribute('class')} ${left}..${right}`);
        }
      }
      return wide;
    });

    expect(errors).toEqual([]);
    expect(overflow).toEqual([]);

    // Check what the browser actually picked for the inline and enlarged views.
    const workspace = await page.locator('.panes__shot img').evaluateAll(images =>
      images.map(image => new URL((image as HTMLImageElement).currentSrc).pathname)
    );
    const capture = expect.stringContaining(width <= 768 ? '/panes-two-compact.' : '/panes-two.');
    expect(workspace).toEqual([capture, capture]);

    // Measure the entire first screen, including the space below the cards.
    // The download button can fit even when the last row is cut off.
    const frame = await page.locator('.wall').evaluate(wall => {
      const { bottom } = wall.querySelector('.hero')!.getBoundingClientRect();
      const padding = parseFloat(getComputedStyle(wall).paddingBottom);
      const next = wall.querySelector('main')!.getBoundingClientRect().top;
      return { bottom: bottom + padding, next };
    });
    expect(frame.bottom).toBeCloseTo(height, 0);
    expect(frame.next).toBeCloseTo(height, 0);
    await expect(page.getByRole('link', { name: 'All downloads' })).toBeInViewport({ ratio: 1 });
    await expect(page.getByRole('navigation', { name: 'Downloads by platform' })).toBeInViewport({ ratio: 1 });

    if (width <= 820 && height > width) {
      const { panel, art, name, summary, download } = await page.locator('.hero').evaluate(hero => {
        const bounds = (selector: string) => {
          const { top, bottom } = hero.querySelector(selector)!.getBoundingClientRect();
          return { top, bottom };
        };
        return {
          panel: bounds('.hero__local'), art: bounds('.folder'), name: bounds('h1'),
          summary: bounds('.tagline'), download: bounds('.get'),
        };
      });
      expect(art.top).toBeGreaterThan(panel.top);
      expect(art.bottom).toBeLessThanOrEqual(name.top);
      expect(name.bottom).toBeLessThanOrEqual(summary.top);
      expect(summary.bottom).toBeLessThan(panel.bottom);
      expect(download.top).toBeGreaterThan(panel.bottom);
      await expect(page.locator('.get__button:visible')).toBeInViewport({ ratio: 1 });
    }

    if ([280, 320, 390, 568, 768, 844, 1024, 1440, 1920, 2560].includes(width)) {
      // Scroll the frame, since the angled transfer image extends past the viewport.
      for (const [frame, image] of [
        ['.transit__view', '.depth__near'],
        ['.arrange__view', '.enlarge img'],
        ['#compare', '.enlarge img'],
        ['#edit', '.enlarge img'],
      ] as const) {
        const view = page.locator(frame);
        await view.scrollIntoViewIfNeeded();
        const shot = view.locator(image).first();
        await expect.poll(() => shot.evaluate(el => el.checkVisibility({ contentVisibilityAuto: true }))).toBe(true);
      }
      // Chromium skips offscreen artwork even in a full-page screenshot.
      await page.screenshot({
        path: testInfo.outputPath('page.png'), fullPage: true, animations: 'disabled',
        style: '.depth { content-visibility: visible !important; }',
      });
    }
  });
}
