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
    await expect(page.locator('.transit kbd:visible').first()).toHaveText(modifier);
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
  const wallWidth = await page.locator('.wall').evaluate(el => el.clientWidth);
  const download = page.waitForEvent('download');
  await file.press('Enter');
  expect((await download).url()).toBe(url);
  const guide = page.getByRole('dialog', { name: 'Opening Elsewhere' });
  expect(await page.locator('.wall').evaluate(el => el.clientWidth)).toBe(wallWidth);
  const firstStep = { zip: 'Open the ZIP', dmg: 'Open the disk image' };
  await expect(guide).toContainText(firstStep[macInstaller.format]);
  await expect(guide).toContainText('Applications');
  await expect(guide).toContainText('Apple Developer ID');
  await expect(guide.getByText('Open Anyway', { exact: true })).toBeVisible();
  const settings = guide.getByRole('link', { name: 'Open Privacy & Security' });
  await expect(settings).toHaveAttribute('href', privacyPane);
  await expect(guide.locator('li')).toHaveCount(3);
  await expect(guide).toContainText('System Settings');
  await expect(guide).toContainText('Only proceed if you trust the download');
  await expect(guide).not.toContainText('damage or malware');
  const appIcon = guide.locator('.transfer image');
  await expect(appIcon).toHaveAttribute('href', /^data:image\/svg\+xml/);
  await appIcon.evaluate(async (el: SVGImageElement) => {
    const image = new Image();
    image.src = el.href.baseVal;
    await image.decode();
  });
  await page.evaluate(() => document.fonts.ready);
  const checks = guide.locator('summary');
  await expect(checks).toBeInViewport({ ratio: 1 });
  await page.screenshot({ path: testInfo.outputPath('mac-guide.png'), animations: 'disabled' });
  await page.setViewportSize({ width: 375, height: 667 });
  await expect(checks).toBeInViewport({ ratio: 1 });
  await page.setViewportSize({ width: 390, height: 844 });
  await expect(settings).toBeInViewport({ ratio: 1 });
  await page.screenshot({ path: testInfo.outputPath('mac-phone.png'), animations: 'disabled' });
  for (const [width, height] of [[390, 844], [280, 480], [844, 320], [1440, 900], [1280, 720]] as const) {
    await page.setViewportSize({ width, height });
    await checks.scrollIntoViewIfNeeded();
    const before = await guide.boundingBox();
    const close = guide.getByRole('button', { name: 'Close install guide' });
    const closeBefore = await close.boundingBox();
    await checks.click();
    await expect(guide.getByText(/Compare the result/)).toBeVisible();
    await expect(settings).toBeHidden();
    expect(await guide.boundingBox()).toEqual(before);
    expect(await close.boundingBox()).toEqual(closeBefore);
    await checks.click();
    await expect(settings).toBeVisible();
    await expect(guide.getByText('SHA256SUMS')).toBeHidden();
    expect(await guide.boundingBox()).toEqual(before);
  }
  await checks.click();
  await expect(guide.getByText(/Compare the result/)).toBeInViewport({ ratio: 1 });
  await page.screenshot({ path: testInfo.outputPath('mac-verify.png'), animations: 'disabled' });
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

test('all five connection examples work by keyboard without scripts', async ({ browser }) => {
  const page = await browser.newPage({ javaScriptEnabled: false, viewport: { width: 280, height: 653 } });
  await page.goto('/');
  const routes = page.getByRole('radiogroup', { name: 'Connection examples' });
  await routes.getByText('SFTP', { exact: true }).click();
  for (const [name, address, notes] of [
    ['SFTP', 'studio:~/sites/Atlas', ['SSH alias', 'Remote folder']],
    ['S3', 's3://key@atlas/art', ['Protocol', 'Access key ID', 'Bucket', 'Folder']],
    ['WebDAV', 'webdavs://studio/files', ['HTTPS', 'Server', 'Folder']],
    ['FTPS', 'ftps://sam@studio/art', ['Protocol', 'User', 'Server', 'Folder']],
    ['FTP', 'ftp://sam@studio/art', ['Protocol', 'User', 'Server', 'Folder']],
  ] as const) {
    await expect(routes.getByRole('radio', { name, exact: true })).toBeChecked();
    const example = routes.getByRole('img', { name: address });
    await expect(example).toBeVisible();
    await expect(example.locator('.note')).toHaveText([...notes]);
    await page.keyboard.press('ArrowRight');
  }
  await expect(routes.getByRole('radio', { name: 'SFTP' })).toBeChecked();
  await page.close();
});

test('the main workflows are readable without interaction or scripts', async ({ browser }) => {
  const page = await browser.newPage({ javaScriptEnabled: false });
  await page.goto('/');
  for (const [heading, preview, detail, key, alt] of [
    ['Compare folders', 'Folder comparison', /copy from each side/, 'S', /opposite directions/],
    ['Use your editor', 'Remote editing', /upload it right away/, 'E', /saved in your editor/],
  ] as const) {
    const section = page.getByRole('region', { name: heading, exact: true });
    await expect(section.getByRole('heading', { name: heading })).toBeVisible();
    await expect(section.getByText(detail)).toBeVisible();
    await expect(section.locator('kbd:visible').last()).toHaveText(key);
    await expect(section.getByRole('img')).toHaveAttribute('alt', alt);
    await expect(section.getByRole('button', { name: `Enlarge ${preview}` })).toBeVisible();
  }
  await expect(page.getByRole('heading', { name: 'Drag files between servers' })).toBeVisible();
  await expect(page.getByText(/run in parallel/)).toBeVisible();
  await page.close();
});

test('the first workspace has two panes and the layout examples work without scripts', async ({ browser }) => {
  const page = await browser.newPage({ javaScriptEnabled: false, reducedMotion: 'reduce' });
  await page.goto('/');
  await expect(page.getByRole('button', { name: 'Enlarge Two-pane workspace' })).toBeVisible();
  const panel = page.getByRole('region', { name: 'More than two panes' });
  await expect(panel.getByText(/Drag a tab/)).toBeVisible();
  await expect(panel.getByText(/arrow keys/)).toBeVisible();
  await panel.getByRole('radio').first().focus();
  // Measure while the desktop pictures are still in memory, then let the
  // compact files arrive. Neither the download nor switching panes may shift the panel.
  const compact = Promise.withResolvers<void>();
  await page.route('**/_astro/panes-*-compact.*', async route => {
    await compact.promise;
    await route.continue();
  });
  for (const width of [1440, 390]) {
    await page.setViewportSize({ width, height: 850 });
    const size = await panel.evaluate(el => [el.clientWidth, el.clientHeight]);
    if (width === 390) {
      compact.resolve();
      await expect.poll(() => panel.locator('.enlarge img').evaluateAll(images =>
        images.every(image => image instanceof HTMLImageElement && image.complete && image.currentSrc.includes('-compact.')),
      )).toBe(true);
    }
    for (const name of ['Three columns', 'Stacked panes', 'Four panes']) {
      const radio = panel.getByRole('radio', { name });
      await expect(radio).toBeChecked();
      const shot = panel.getByRole('button', { name: `Enlarge ${name}` });
      await expect(shot).toBeVisible();
      await expect(panel.locator('.enlarge:visible')).toHaveCount(1);
      expect(await panel.evaluate(el => [el.clientWidth, el.clientHeight])).toEqual(size);
      await page.keyboard.press('ArrowRight');
    }
  }
  await page.close();
});

test('phone screenshots enlarge without scripts and pan without moving the page', async ({ browser }) => {
  const page = await browser.newPage({ javaScriptEnabled: false, hasTouch: true, viewport: { width: 390, height: 710 } });
  await page.goto('/');
  for (const title of ['Two-pane workspace', 'Three columns', 'Folder comparison', 'Remote editing']) {
    const opener = page.getByRole('button', { name: `Enlarge ${title}` });
    await opener.tap();
    const preview = page.getByRole('region', { name: title, exact: true });
    const close = preview.getByRole('button', { name: 'Close preview' });
    await expect(close).toBeInViewport({ ratio: 1 });
    const pan = preview.getByRole('group');
    await pan.locator('img').evaluate((image: HTMLImageElement) => image.decode());
    const offset = await pan.evaluate(el => {
      el.scrollLeft = el.scrollWidth;
      return el.scrollLeft;
    });
    expect(offset).toBeGreaterThan(0);
    expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBe(390);
    if (title === 'Folder comparison') await page.keyboard.press('Escape');
    else await close.tap();
    await expect(preview).toBeHidden();
  }
  await page.close();
});

test('the keyboard previews a chord, restores the selection and responds to arrow keys', async ({ page }) => {
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await page.goto('/#shortcuts');
  const down = () => page.locator('[data-down]').evaluateAll((keys) => keys.map((key) => key.getAttribute('data-cap')));
  const modifier = (await page.locator('html').getAttribute('data-os')) === 'macos' ? 'cmd' : 'ctrl';
  await expect.poll(down).toEqual(['enter', modifier]);
  await page.locator('#shortcuts').getByText('Compare folders', { exact: true }).hover();
  await expect.poll(down).toEqual(['S', 'shift', modifier]);
  await page.mouse.move(1, 1);
  await expect.poll(down).toEqual(['enter', modifier]);
  await page.getByText('Switch panes', { exact: true }).click();
  await expect.poll(down).toEqual(['tab']);
  await page.keyboard.press('ArrowDown');
  await expect.poll(down).toEqual(['L', modifier]);
  await page.getByText('Save the folder pair').click();
  await expect.poll(down).toEqual(['D', 'shift', modifier]);
});

test('hovering the download lowers its arrow', async ({ page }) => {
  await page.goto('/');
  const link = page.locator('.get__link:visible');
  await link.hover();
  await expect(link.locator('.get__arrow')).not.toHaveCSS('transform', 'none');
});

test('motion only runs for visible artwork and pointer updates stay on the shot', async ({ page }) => {
  await page.emulateMedia({ reducedMotion: 'no-preference' });
  await page.goto('/');
  const plane = page.locator('.depth__plane');
  const light = page.locator('canvas.flow');
  await expect(light).not.toHaveAttribute('data-paused');
  await page.mouse.move(100, 100);
  await expect(plane).toHaveCSS('--nx', '0');
  await expect(page.locator('html')).toHaveCSS('--nx', '');

  const guide = page.locator('#mac-install');
  await guide.evaluate((dialog: HTMLDialogElement) => dialog.showModal());
  await expect(light).toHaveAttribute('data-paused');
  await guide.evaluate((dialog: HTMLDialogElement) => dialog.close());
  await expect(light).not.toHaveAttribute('data-paused');

  await page.locator('.depth').scrollIntoViewIfNeeded();
  await expect(light).toHaveAttribute('data-paused');
  await page.mouse.move(120, 120);
  await expect(plane).toHaveCSS('--nx', /^-/);
  await expect(page.locator('html')).toHaveCSS('--nx', '');

  await page.evaluate(() => window.scrollTo({ top: 0, behavior: 'instant' }));
  await expect(light).not.toHaveAttribute('data-paused');
  await expect(plane).toHaveCSS('--nx', '0');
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

test('the paper highlights travel directly on the printed strands', async ({ page }) => {
  await page.emulateMedia({ reducedMotion: 'no-preference' });
  await page.goto('/');
  const print = page.locator('.folder__print');
  await expect(print.locator('.art [data-fold] path[stroke][data-glint]')).toHaveCount(41);
  const light = print.locator('canvas.flow');
  await expect(light).toBeVisible();
  const first = await light.screenshot();
  await expect.poll(async () => (await light.screenshot()).equals(first)).toBe(false);

  // The phone frames only one folder. Keep the same origin on the print
  // while dropping the part of the drawing surface beyond the visible crop.
  await page.setViewportSize({ width: 390, height: 844 });
  const crop = await light.evaluate(canvas => {
    const art = canvas.closest('.folder__print')!.getBoundingClientRect();
    const frame = canvas.closest('.folder')!.getBoundingClientRect();
    const surface = canvas.getBoundingClientRect();
    return { start: (surface.left - art.left) / art.width, end: surface.right - frame.right };
  });
  expect(crop.start).toBeCloseTo(.25, 3);
  expect(crop.end).toBeCloseTo(0, 0);
});

test('motion still works if canvas transfer is unavailable', async ({ page }) => {
  await page.addInitScript(() => {
    Object.defineProperty(HTMLCanvasElement.prototype, 'transferControlToOffscreen', { value: undefined });
  });
  await page.goto('/');
  const canvas = page.locator('canvas.flow');
  const pixels = () => canvas.evaluate((el: HTMLCanvasElement) => el.toDataURL());
  await expect.poll(pixels).not.toBe(await pixels());
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await expect(canvas).toHaveAttribute('data-paused');
  const paused = await pixels();
  await page.mouse.move(80, 80);
  expect(await pixels()).toBe(paused);
});

test('only the hovered folder opens and the flow reverses gently', async ({ page }) => {
  await page.emulateMedia({ reducedMotion: 'no-preference' });
  const started = page.waitForEvent('worker');
  await page.goto('/');
  const worker = await started;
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

  // Sample the first painted strand on each frame without adding a test API to the page.
  const speed = () => worker.evaluate(() => new Promise<number>(resolve => {
    const proto = OffscreenCanvasRenderingContext2D.prototype;
    const original = proto.stroke;
    const samples: { time: number; offset: number }[] = [];
    let first = true;
    proto.stroke = function (this: OffscreenCanvasRenderingContext2D, ...args: Parameters<typeof original>) {
      original.apply(this, args);
      if (!first) return;
      first = false;
      queueMicrotask(() => { first = true; });
      const time = performance.now();
      samples.push({ time, offset: this.lineDashOffset });
      const start = samples[0]!;
      if (time - start.time < 120) return;
      proto.stroke = original;
      const moved = (start.offset - this.lineDashOffset + 540) % 360 - 180;
      resolve(moved * 1000 / (time - start.time));
    } as typeof original;
  }));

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
  await expect(highlights).toHaveAttribute('data-paused');
  await expect(image).toBeVisible();
  await page.locator('.depth').scrollIntoViewIfNeeded();
  await page.mouse.move(100, 100);
  await expect(page.locator('.depth__plane')).toHaveCSS('--nx', '0');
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
