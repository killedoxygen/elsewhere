// usage: node shot.cjs Board [w] [h] [waitMs] [clicks 'sel1|sel2'] [out]
const { chromium } = require('playwright-core');
(async () => {
  const [, , board, w, h, wait, clicks, out] = process.argv;
  const b = await chromium.launch({ executablePath: '/usr/bin/chromium', args: ['--allow-file-access-from-files'] });
  const p = await (await b.newContext({ viewport: { width: +w || 1240, height: +h || 768 }, deviceScaleFactor: +(process.env.DSF || 1) })).newPage();
  p.on('pageerror', (e) => console.error('PAGEERROR', e.message));
  p.on('console', (m) => { if (m.type() === 'error' && !/CORS|ERR_FAILED/.test(m.text())) console.error('CONSOLE', m.text()); });
  await p.goto('file://' + __dirname + '/real/' + board + '.dc.html');
  await p.evaluate(() => document.fonts.ready);
  await p.waitForTimeout(+wait || 900);
  for (const step of (clicks || '').split('|').filter(Boolean)) {
    if (/^wait:/.test(step)) { await p.waitForTimeout(+step.slice(5)); continue; }
    if (/^type:/.test(step)) { await p.keyboard.type(step.slice(5)); continue; }
    if (/^key:/.test(step)) { await p.keyboard.press(step.slice(4)); await p.waitForTimeout(80); continue; }
    await p.click(step, { timeout: 4000 }); await p.waitForTimeout(160);
  }
  await p.screenshot({ path: out || (__dirname + '/shots/' + board + '.png') });
  await b.close();
})();
