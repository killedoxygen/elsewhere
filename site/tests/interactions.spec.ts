import { expect, test } from '@playwright/test';
import { macInstaller, release } from '../src/data/release';

const privacyPane = 'x-apple.systempreferences:com.apple.settings.PrivacySecurity.extension';

for (const [platform, userAgent, asset, modifier] of [
  ['macOS', 'Macintosh; Intel Mac OS X 10_15_7', `macos-arm64.${macInstaller.format}`, 'Command'],
  ['Windows', 'Windows NT 10.0; Win64; x64', 'windows-x86_64.zip', 'Ctrl'],
  ['Linux', 'X11; Linux x86_64', 'linux-x86_64.AppImage', 'Ctrl'],
] as const) {
  test(`the ${platform} button downloads directly and keeps system shortcuts`, async ({ browser }, testInfo) => {
    const page = await browser.newPage({ userAgent: `Mozilla/5.0 (${userAgent})`, reducedMotion: 'reduce' });
    await page.goto('/');
    const link = page.locator('.get__link:visible');
    await expect(link).toHaveCount(1);
    const button = link.getByText(`Download for ${platform}`);
    await expect(button).toBeVisible();
    await expect(page.locator('.builds__systems [aria-current]')).toHaveText(platform);

    // Intercept the request to avoid fetching a binary during tests.
    const url = await link.evaluate((a: HTMLAnchorElement) => a.href);
    expect(url).toContain(`/releases/download/v${release.version}/elsewhere-${release.version}-${asset}`);
    await page.route(url, (route) => route.fulfill({ status: 204 }));
    const request = page.waitForRequest(url);
    await button.click();
    await request;
    const guide = page.getByRole('dialog');
    if (platform === 'macOS') {
      await expect(guide).toBeVisible();
      await expect(guide.getByRole('heading', { name: 'Opening Elsewhere' })).toBeFocused();
      await page.keyboard.press('Tab');
      await expect(guide.getByRole('link', { name: 'Open Privacy & Security' })).toBeFocused();
      await page.screenshot({ path: testInfo.outputPath('mac-keyboard.png') });
      await page.keyboard.press('Escape');
      await expect(link).toBeFocused();
    }
    await expect(guide).toBeHidden();
    await page.getByRole('link', { name: 'Ubuntu downloads' }).click();
    await expect(page.locator('.panes kbd:visible').first()).toHaveText(modifier);
    await expect(link).toHaveAttribute('href', url);
    await page.close();
  });
}

test('platform shortcuts take visitors to the matching package choices', async ({ page }) => {
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await page.goto('/');
  const nav = page.getByRole('navigation', { name: 'Downloads by platform' });
  const choices = [
    { names: ['macOS'], suffix: /macos-arm64\.(zip|dmg)$/, count: 1 },
    { names: ['Windows'], suffix: /windows-.*\.zip$/, count: 2 },
    { names: ['Ubuntu', 'Debian', 'Linux Mint', 'Pop!_OS', 'Kali Linux'], suffix: /linux-.*\.deb$/, count: 2 },
    { names: ['Fedora', 'Red Hat'], suffix: /linux-.*\.rpm$/, count: 2 },
    { names: ['Arch Linux', 'Manjaro', 'openSUSE'], suffix: /linux-.*\.AppImage$/, count: 2 },
  ];
  for (const { names, suffix, count } of choices) {
    for (const name of names) {
      const shortcut = nav.getByRole('link', { name: `${name} downloads`, exact: true });
      await shortcut.hover();
      await expect(shortcut.locator('span')).toHaveCSS('opacity', '1');
      await shortcut.click();
      const links = page.locator(':target .builds__file');
      await expect(links).toHaveCount(count);
      for (const link of await links.all()) {
        await expect(link).toBeInViewport();
        await expect(link).toHaveAttribute('href', suffix);
      }
    }
  }
});

test('switching packages in place keeps the controls steady and the choice shareable', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await page.goto('/#builds-linux-deb');
  const systems = page.getByRole('navigation', { name: 'Operating system' });
  const formats = page.getByRole('navigation', { name: 'Linux package' });
  const files = page.locator('.builds__file:visible');
  await expect(formats.locator('[aria-current]')).toHaveText('.deb');
  await expect(files).toHaveText(['x64', 'ARM64']);
  await page.evaluate(() => document.fonts.ready);
  const before = await systems.boundingBox();
  await formats.getByText('.tar.gz').click();
  await expect(files.first()).toHaveAttribute('href', /linux-x86_64\.tar\.gz$/);
  await expect(files.last()).toHaveAttribute('href', /linux-arm64\.tar\.gz$/);
  await systems.getByText('Windows').click();
  await expect(formats).toBeHidden();
  await expect(files.first()).toHaveAttribute('href', /windows-x86_64\.zip$/);
  await systems.getByText('macOS').click();
  await expect(files).toHaveText(['Apple silicon']);
  await expect(files).toHaveAttribute('href', /macos-arm64\.(zip|dmg)$/);
  await systems.getByText('Linux').click();
  await formats.getByText('.rpm').click();
  expect(await systems.boundingBox()).toEqual(before);
  await page.reload();
  await expect(systems.locator('[aria-current]')).toHaveText('Linux');
  await expect(formats.locator('[aria-current]')).toHaveText('.rpm');
  await expect(files.first()).toHaveAttribute('href', /linux-x86_64\.rpm$/);
});

test('keyboard navigation continues at the first matching download on mobile', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await page.goto('/');
  await page.getByRole('link', { name: 'Fedora downloads' }).press('Enter');
  await page.keyboard.press('Tab');
  await expect(page.locator(':focus')).toHaveAttribute('href', /linux-x86_64\.rpm$/);
  await page.keyboard.press('Tab');
  await expect(page.locator(':focus')).toHaveAttribute('href', /linux-arm64\.rpm$/);
});

test('all builds remain reachable without scripts', async ({ browser }) => {
  const page = await browser.newPage({ javaScriptEnabled: false });
  await page.goto('/');
  await expect(page.locator('.get__link:visible')).toHaveAttribute('href', /linux-x86_64\.AppImage$/);
  await page.getByRole('link', { name: 'All downloads' }).click();
  await expect(page.locator('#builds')).toBeInViewport();
  await expect(page.locator('.builds__file:visible')).toHaveCount(2);
  const files = await page.locator('.builds__file').evaluateAll((links) =>
    links.map((link) => link.getAttribute('href')),
  );
  expect(new Set(files).size).toBe(release.builds.length);
  for (const file of files) expect(file).toContain('/releases/download/v');
  const reached = new Set<string>();
  for (const option of await page.locator('.builds__head nav a').all()) {
    await option.click();
    const visible = page.locator('.builds__file:visible');
    await expect(visible).toHaveCount(await page.locator(':target .builds__file').count());
    for (const link of await visible.all()) {
      await expect(link).toBeInViewport();
      reached.add(await link.evaluate((a: HTMLAnchorElement) => a.href));
    }
  }
  expect(reached).toEqual(new Set(files));
  await expect(page.getByRole('link', { name: 'Checksums' })).toHaveAttribute('href', /\/SHA256SUMS$/);
  await page.getByRole('link', { name: 'Mac install guide' }).click();
  await expect(page.getByText('Opening Elsewhere')).toBeVisible();
  await expect(page.getByText('Open Anyway', { exact: true })).toBeVisible();
  await expect(page.getByRole('link', { name: 'Open Privacy & Security' })).toHaveAttribute('href', privacyPane);
});

test('the Mac guide accompanies the download and works independently', async ({ page }, testInfo) => {
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await page.goto('/#builds-macos');
  const file = page.locator('#builds-macos .builds__file');
  const url = await file.evaluate((link: HTMLAnchorElement) => link.href);
  await page.route(url, route => route.fulfill({
    headers: { 'Content-Disposition': 'attachment; filename="elsewhere-test"' },
    body: 'test',
  }));
  const download = page.waitForEvent('download');
  await file.press('Enter');
  expect((await download).url()).toBe(url);
  const guide = page.getByRole('dialog', { name: 'Opening Elsewhere' });
  const firstStep = { zip: 'Open the ZIP', dmg: 'Open the disk image' };
  await expect(guide).toContainText(firstStep[macInstaller.format]);
  await expect(guide).toContainText('Applications');
  await expect(guide).toContainText('Apple Developer ID');
  await expect(guide.getByText('Open Anyway', { exact: true })).toBeVisible();
  const settings = guide.getByRole('link', { name: 'Open Privacy & Security' });
  await expect(settings).toHaveAttribute('href', privacyPane);
  await expect(guide.locator('li')).toHaveCount(3);
  await expect(guide).toContainText('System Settings');
  await expect(guide).toContainText('damage or malware');
  await page.evaluate(() => document.fonts.ready);
  const checks = guide.getByText('Check your download');
  await expect(checks).toBeInViewport({ ratio: 1 });
  await page.screenshot({ path: testInfo.outputPath('mac-guide.png'), animations: 'disabled' });
  await page.setViewportSize({ width: 375, height: 667 });
  await expect(checks).toBeInViewport({ ratio: 1 });
  await page.setViewportSize({ width: 390, height: 844 });
  await expect(settings).toBeInViewport({ ratio: 1 });
  await page.screenshot({ path: testInfo.outputPath('mac-phone.png'), animations: 'disabled' });
  await page.setViewportSize({ width: 1280, height: 720 });
  await checks.click();
  await expect(guide.getByText(/Compare the result/)).toBeInViewport({ ratio: 1 });
  expect(await guide.evaluate(el => el.scrollHeight <= el.clientHeight)).toBe(true);
  await expect(guide.getByText('SHA256SUMS')).toHaveAttribute('href', `https://github.com/killedoxygen/elsewhere/releases/download/v${release.version}/SHA256SUMS`);
  const close = guide.getByRole('button', { name: 'Close install guide' });
  for (const [width, height] of [[390, 844], [280, 480], [844, 320]] as const) {
    await page.setViewportSize({ width, height });
    await expect(guide).toBeInViewport({ ratio: 1 });
    expect(await guide.evaluate(el => el.scrollWidth <= el.clientWidth)).toBe(true);
    await guide.getByText('SHA256SUMS').scrollIntoViewIfNeeded();
    await expect(guide.getByText('SHA256SUMS')).toBeInViewport();
    await expect(close).toBeInViewport({ ratio: 1 });
  }
  await close.click();
  await expect(file).toBeFocused();
  await file.press('Enter');
  await expect(guide.getByText('SHA256SUMS')).toBeHidden();
  await expect(guide.getByRole('heading', { name: 'Opening Elsewhere' })).toBeInViewport({ ratio: 1 });
  await page.keyboard.press('Escape');
  await page.getByRole('link', { name: 'Install guide' }).click();
  await expect(page).toHaveURL(/\/install\/macos\/?$/);
  await expect(page.getByRole('link', { name: /^Download / })).toHaveAttribute('href', url);
});

test('the wordmark leaves both main navigation links clickable', async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 850 });
  const nav = page.getByRole('navigation', { name: 'Main' });
  for (const [name, target] of [['downloads', '#builds'], ['shortcuts', '#shortcuts']] as const) {
    await page.goto('/');
    await page.evaluate(() => document.fonts.ready);
    const link = nav.getByRole('link', { name });
    await link.hover();
    await link.click();
    await expect(page.locator(target + ':target')).toBeInViewport();
  }
});

test('the hero keeps the name whole and both actions in view on a laptop', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 720 });
  await page.goto('/');
  await page.evaluate(() => document.fonts.ready);
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Elsewhere');
  await expect(page.locator('.get__button:visible')).toBeInViewport({ ratio: 1 });
  await expect(page.getByRole('link', { name: 'All downloads' })).toBeInViewport({ ratio: 1 });
});

test('the address examples label each part and work without scripts', async ({ browser }) => {
  const page = await browser.newPage({ javaScriptEnabled: false, viewport: { width: 320, height: 568 } });
  await page.goto('/');
  const labels = page.locator('.address:visible .address__note');
  await expect(labels).toHaveText(['SSH alias', 'Remote folder']);
  await page.getByText('Alias', { exact: true }).click();
  await expect(labels).toHaveText(['SSH alias']);
  await page.getByText('Host & port').click();
  await expect(labels).toHaveText(['User', 'Host', 'Port']);
  await page.keyboard.press('ArrowRight');
  await expect(labels).toHaveText(['Protocol', 'Login', 'Port', 'Folder']);
  await page.close();
});

test('the keyboard previews a chord, restores the selection and responds to arrow keys', async ({ page }) => {
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await page.goto('/#shortcuts');
  const down = () => page.locator('[data-down]').evaluateAll((keys) => keys.map((key) => key.getAttribute('data-cap')));
  const modifier = (await page.locator('html').getAttribute('data-os')) === 'macos' ? 'cmd' : 'ctrl';
  await expect.poll(down).toEqual(['enter', modifier]);
  await page.getByText('Compare folders', { exact: true }).hover();
  await expect.poll(down).toEqual(['S', 'shift', modifier]);
  await page.mouse.move(1, 1);
  await expect.poll(down).toEqual(['enter', modifier]);
  await page.getByText('Switch panes', { exact: true }).click();
  await expect.poll(down).toEqual(['tab']);
  await page.keyboard.press('ArrowDown');
  await expect.poll(down).toEqual(['L', modifier]);
});

test('a pointer sets the product shot perspective and hovering the download lowers its arrow', async ({ page }) => {
  await page.goto('/');
  await page.mouse.move(100, 100);
  await expect(page.locator('html')).toHaveCSS('--nx', /^-/);
  const link = page.locator('.get__link:visible');
  await link.hover();
  await expect(link.locator('.get__arrow')).not.toHaveCSS('transform', 'none');
});

test('the folder pair and strands render together without scripts or a second image request', async ({ browser }) => {
  const page = await browser.newPage({ javaScriptEnabled: false });
  await page.route('**/*.svg', route => route.abort());
  await page.goto('/');
  const art = page.locator('.folder__print > .art');
  await expect(art).toBeVisible();
  await expect(art.locator('[data-folder]')).toHaveCount(2);
  await expect(art.locator('[data-fold] path[stroke]').first()).toBeVisible();
  await page.close();
});

test('the paper highlights travel along the strands', async ({ page }) => {
  await page.emulateMedia({ reducedMotion: 'no-preference' });
  await page.goto('/');
  const strands = new Set(await page.locator('.art [data-fold] path[stroke]').evaluateAll(
    nodes => nodes.map(node => `${node.parentElement!.dataset.fold}:${node.getAttribute('d')}`),
  ));
  const highlights = await page.locator('.flow .strip').evaluateAll(
    nodes => nodes.map(node => `${node.getAttribute('data-fold')}:${node.getAttribute('d')}`),
  );
  expect(highlights.length).toBeGreaterThan(0);
  expect(highlights.every(path => strands.has(path))).toBe(true);
  const highlight = page.locator('.strip').first();
  const offset = () => highlight.evaluate((path) => getComputedStyle(path).strokeDashoffset);
  await expect.poll(offset).not.toBe(await offset());
});

test('only the hovered folder opens and the flow reverses gently', async ({ page }) => {
  await page.emulateMedia({ reducedMotion: 'no-preference' });
  await page.goto('/');
  await page.evaluate(() => document.fonts.ready);
  const print = page.locator('.folder__print');
  const initial = await print.boundingBox();
  const local = print.locator('[data-folder="local"]');
  const remote = print.locator('[data-folder="remote"]');
  const closed = await local.locator('.contour').getAttribute('points');
  const ribbon = print.locator('.art g[data-fold]').first();
  const expectOpen = async (side: typeof local) => {
    await expect(side.locator('.flap')).toHaveAttribute('transform', /matrix/);
    await expect(side.locator('.face')).toHaveAttribute('transform', /matrix/);
    await expect(side.locator('.contour')).not.toHaveAttribute('points', closed!);
    await expect(side.locator('[data-cut]').first()).toHaveAttribute('transform', /translate/);
  };
  const expectClosed = async (side: typeof local) => {
    await expect(side.locator('.flap[transform], .paper[transform], .face[transform], [data-cut][transform]')).toHaveCount(0);
    await expect(side.locator('.contour')).toHaveAttribute('points', closed!);
  };

  // Measure actual motion, accounting for the dash wrapping every 360 units.
  const speed = () => print.locator('.strip').first().evaluate(async (strip) => {
    const frame = () => new Promise<number>(resolve => requestAnimationFrame(resolve));
    const offset = () => parseFloat(getComputedStyle(strip).strokeDashoffset);
    const start = await frame();
    const before = offset();
    let end = await frame();
    while (end - start < 50) end = await frame();
    const moved = (before - offset() + 540) % 360 - 180;
    return moved * 1000 / (end - start);
  });

  await local.locator('.hit').hover();
  await expectOpen(local);
  await expect(ribbon).toHaveAttribute('transform', /matrix/);
  await expect.poll(speed).toBeGreaterThan(90);
  expect(await speed()).toBeLessThan(150);
  await expectClosed(remote);
  await remote.locator('.hit').hover();
  await expectOpen(remote);
  await expectClosed(local);
  await expect.poll(speed).toBeLessThan(-80);
  expect(await speed()).toBeGreaterThan(-150);
  expect(await print.boundingBox()).toEqual(initial);

  await page.mouse.move(1, 1);
  await expectClosed(local);
  await expectClosed(remote);
  await expect(ribbon).not.toHaveAttribute('transform');
  await expect.poll(speed).toBeGreaterThan(30);
  expect(await speed()).toBeLessThan(80);
});

test('switching to reduced motion stops the strands and pointer movement', async ({ page }) => {
  await page.emulateMedia({ reducedMotion: 'no-preference' });
  await page.goto('/');
  const folder = page.locator('.folder__print');
  const image = folder.locator('.art');
  const highlights = folder.locator('.flow');
  await expect(highlights).toBeVisible();
  await folder.locator('.hit').first().hover();
  const cover = folder.locator('.flap').first();
  await expect(cover).not.toHaveCSS('transform', 'none');

  await page.emulateMedia({ reducedMotion: 'reduce' });
  await expect(highlights).toBeHidden();
  await expect(cover).toHaveCSS('transform', 'none');
  await expect.poll(() => highlights.evaluate(el => el.getAnimations({ subtree: true }).length)).toBe(0);
  await expect(image).toBeVisible();
  await page.mouse.move(100, 100);
  await expect(page.locator('html')).toHaveCSS('--nx', '0');
});

test('Cloudflare caches fingerprinted assets and serves the current HTML', async ({ page, request }) => {
  const response = await page.goto('/');
  expect(response?.status()).toBe(200);
  expect(response?.headers()['cache-control'] ?? '').not.toContain('immutable');
  const url = await page.locator('link[rel="stylesheet"]').first().evaluate((el: HTMLLinkElement) => el.href);
  expect(new URL(url).pathname).toMatch(/^\/_astro\//);
  const css = await request.get(url);
  expect(css.status()).toBe(200);
  expect(css.headers()['cache-control']).toContain('immutable');
  expect((await request.get('/missing-page')).status()).toBe(404);
});
