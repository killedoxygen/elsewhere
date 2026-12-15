import { expect, test } from '@playwright/test';

test('arrow keys keep focus on the active preview and wrap in both directions', async ({ page }) => {
  await page.goto('/');
  const panel = page.getByRole('region', { name: 'More than two panes' });
  const image = (name: string) => panel.getByRole('button', { name: `Enlarge ${name}` });
  await image('Three columns').focus();
  for (const [key, name] of [
    ['ArrowLeft', 'Four panes'],
    ['ArrowRight', 'Three columns'],
    ['ArrowRight', 'Stacked panes'],
  ] as const) {
    await page.keyboard.press(key);
    await expect(panel.getByRole('radio', { name })).toBeChecked();
    await expect(image(name)).toBeFocused();
  }
  await page.keyboard.press('Enter');
  const enlarged = panel.getByRole('region', { name: 'Stacked panes' });
  await expect(enlarged).toBeVisible();
  await enlarged.getByRole('group').press('ArrowRight');
  await expect(panel.getByRole('radio', { name: 'Stacked panes' })).toBeChecked();
  await page.keyboard.press('Escape');
  await expect(image('Stacked panes')).toBeFocused();
  await page.getByRole('button', { name: 'Enlarge Folder comparison' }).press('ArrowLeft');
  await expect(panel.getByRole('radio', { name: 'Stacked panes' })).toBeChecked();
});

test('horizontal gestures select a layout without stealing a tap, scroll or zoom', async ({ browser }) => {
  const page = await browser.newPage({ hasTouch: true, viewport: { width: 390, height: 844 }, reducedMotion: 'reduce' });
  await page.goto('/');
  const session = await page.context().newCDPSession(page);
  const panel = page.locator('.arrange');
  const image = panel.locator('.enlarge:visible');
  await image.scrollIntoViewIfNeeded();
  // Give each drag a realistic duration. A burst of near-simultaneous CDP
  // events is a fling in Chromium, which consumes the next tap to stop it.
  let time = Date.now() / 1000 - 4;
  const swipe = async (dx: number, dy: number) => {
    const box = (await image.boundingBox())!;
    const x = box.x + box.width / 2;
    const y = box.y + box.height / 2;
    time += 0.5;
    await session.send('Input.dispatchTouchEvent', { type: 'touchStart', timestamp: time, touchPoints: [{ x, y }] });
    for (let i = 1; i <= 5; i++) {
      time += 0.06;
      await session.send('Input.dispatchTouchEvent', {
        type: 'touchMove', timestamp: time,
        touchPoints: [{ x: x + dx * i / 5, y: y + dy * i / 5 }],
      });
    }
    await session.send('Input.dispatchTouchEvent', { type: 'touchEnd', timestamp: time + 0.08, touchPoints: [] });
  };
  await swipe(-120, 10);
  await expect(panel.getByRole('radio', { name: 'Stacked panes' })).toBeChecked();
  await swipe(125, 0);
  await expect(panel.getByRole('radio', { name: 'Three columns' })).toBeChecked();
  await expect(page.locator(':popover-open')).toHaveCount(0);
  await image.tap();
  const enlarged = panel.getByRole('region', { name: 'Three columns' });
  await expect(enlarged).toBeVisible();
  await swipe(-115, 0);
  await expect.poll(() => enlarged.getByRole('group').evaluate(el => el.scrollLeft)).toBeGreaterThan(0);
  await enlarged.getByRole('button', { name: 'Close preview' }).tap();
  const top = await page.evaluate(() => scrollY);
  await swipe(8, -90);
  await expect.poll(() => page.evaluate(() => scrollY)).toBeGreaterThan(top);
  await expect(panel.getByRole('radio', { name: 'Three columns' })).toBeChecked();
  await page.close();
});

test('a mouse drag and a trackpad gesture each move just one layout', async ({ page }) => {
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await page.goto('/');
  const panel = page.locator('.arrange');
  const image = panel.locator('.enlarge:visible');
  await image.scrollIntoViewIfNeeded();
  const { x, y } = (await image.boundingBox())!;
  await page.mouse.move(x + 220, y + 100);
  await page.mouse.down();
  await page.mouse.move(x + 80, y + 100, { steps: 5 });
  await page.mouse.up();
  await expect(panel.getByRole('radio', { name: 'Stacked panes' })).toBeChecked();
  await expect(page.locator(':popover-open')).toHaveCount(0);
  for (const delta of [30, 45, 70, 55, 10]) await page.mouse.wheel(delta, 0);
  await expect(panel.getByRole('radio', { name: 'Four panes' })).toBeChecked();
  await image.click();
  await expect(panel.getByRole('region', { name: 'Four panes' })).toBeVisible();
});
