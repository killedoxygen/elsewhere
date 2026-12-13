
const { chromium } = require('playwright-core');
const fs = require('fs');
(async () => {
  const idx = JSON.parse(fs.readFileSync(__dirname + '/project/canvas.json'));
  const b = await chromium.launch({ executablePath: '/usr/bin/chromium', args: ['--allow-file-access-from-files'] });
  for (const name of idx.order) {
    const bd = idx.boards[name];
    const p = await (await b.newContext({ viewport: { width: bd.w, height: bd.h } })).newPage();
    await p.goto('file://' + __dirname + '/real/' + name); await p.evaluate(() => document.fonts.ready); await p.waitForTimeout(500);
    const out = await p.evaluate((H) => {
      const res = [];
      const txt = (e) => (e.innerText || '').replace(/\s+/g, ' ').slice(0, 40);
      // 1. text that is cut
      document.querySelectorAll('.nm,.lbl,.tab,.crumbs,.tally,.st,.sz,.dt,.ad,.meta,h1,h3,p,.cap,.it,.mi,.q,.btn,.tb,.k,.sec,.mcap,.tok,.field,.kl span,.nrow span').forEach((e) => {
        const cs = getComputedStyle(e); if (cs.display === 'none' || !e.offsetParent) return;
        if (e.classList.contains('crumbs')) return; // gives way by design, softly
        if (e.scrollWidth > e.clientWidth + 1 && cs.overflowX !== 'visible') res.push('CUT ' + e.className + ' | ' + txt(e));
      });
      // 2. a tab whose content runs past it, or tabs that are faded out by the group
      document.querySelectorAll('.tl').forEach((tl) => { if (tl.scrollWidth > tl.clientWidth + 1) res.push('TABS OVERFLOW | ' + txt(tl) + ' by ' + (tl.scrollWidth - tl.clientWidth)); });
      document.querySelectorAll('.tab.front').forEach((t) => { const r = t.getBoundingClientRect(); if (!r.width) return; [...t.children].forEach((c) => { const cr = c.getBoundingClientRect(); if (cr.width && cr.right > r.right + 0.5) res.push('SPILL front tab | ' + txt(c)); }); const cr = t.querySelector('.crumbs'); if (cr && cr.scrollWidth > cr.clientWidth + 1) res.push('PATH CUT | ' + txt(cr));
        const kids = [...t.children].filter((c) => c.getBoundingClientRect().width); const last = kids[kids.length - 1]; if (last) { const slack = r.right - last.getBoundingClientRect().right; if (Math.abs(slack - 6) > 1.5) res.push('SLACK in front tab ' + slack.toFixed(1) + ' | ' + txt(t)); }
        const gl = t.querySelector(':scope > .g'); const nx = gl && gl.nextElementSibling; if (gl && nx) { const gap = nx.getBoundingClientRect().left - gl.getBoundingClientRect().right; if (Math.abs(gap - 7) > 1.5) res.push('GLYPH GAP ' + gap.toFixed(1) + ' | ' + txt(t)); } });
      // 3. everything on a rail on one centre line
      document.querySelectorAll('.tabs').forEach((rail) => { const top = rail.getBoundingClientRect().top;
        rail.querySelectorAll('.ib > .g, .tab > .g, .tab > b, .tab .lbl, .tab .meta, .crumbs .b, .lights, .wb, .tk').forEach((e) => { const r = e.getBoundingClientRect(); if (!r.width) return; const c = (r.top + r.bottom) / 2 - top; if (Math.abs(c - 23) > 1.01) res.push('OFF LINE ' + c.toFixed(1) + ' | ' + e.className + ' ' + txt(e)); }); });
      // the rail must have air: the plus and the next button never touch, and nothing runs under the arrow
      document.querySelectorAll('.tabs').forEach((rail) => { const kids = [...rail.children].filter((c) => c.getBoundingClientRect().width && !c.classList.contains('sp')); for (let i = 1; i < kids.length; i++) { const a = kids[i - 1].getBoundingClientRect(), b2 = kids[i].getBoundingClientRect(); if (b2.left < a.right - 6.5) res.push('OVERLAP on rail | ' + kids[i - 1].className + ' / ' + kids[i].className); } const rr = rail.getBoundingClientRect(); const lastK = kids[kids.length - 1]; if (lastK && lastK.getBoundingClientRect().right > rr.right + 0.5) res.push('RAIL OVERFLOW | ' + lastK.className); });
      document.querySelectorAll('.tab.back').forEach((t) => { const l = t.querySelector('.lbl'); if (!l) return; const r = t.getBoundingClientRect(), kids = [...t.children].filter((c) => c.getBoundingClientRect().width); if (!kids.length) return; const first = kids[0].getBoundingClientRect(), last = kids[kids.length - 1].getBoundingClientRect(); const tucked = t.previousElementSibling && t.previousElementSibling.classList.contains('front'); const left = first.left - r.left - (tucked ? 4 : 0) - (kids[0].classList.contains('tk') ? -2 : 0), right = r.right - last.right; if (Math.abs(left - right) > 1.5) res.push('BACK TAB off centre ' + left.toFixed(1) + ' vs ' + right.toFixed(1) + ' | ' + txt(t)); });
      document.querySelectorAll('.send').forEach((e) => { const r = e.getBoundingClientRect(); const root = e.closest('.win, .el').getBoundingClientRect(); const c = (r.top + r.bottom) / 2 - root.top; if (Math.abs(c - 23) > 1.01) res.push('OFF LINE send ' + c.toFixed(1)); });
      // 4. anything running off its board
      const root = document.querySelector('.el'); const rr = root.getBoundingClientRect();
      root.querySelectorAll('.fig, .mfig, .nrow, .anat, .slines').forEach((e) => { const r = e.getBoundingClientRect(); if (r.bottom > rr.bottom - 8 || r.right > rr.right - 8) res.push('OFF BOARD ' + e.className + ' | ' + txt(e) + ' bottom ' + Math.round(r.bottom) + '/' + Math.round(rr.bottom) + ' right ' + Math.round(r.right) + '/' + Math.round(rr.right)); });
      return res;
    }, bd.h);
    console.log(name.replace('.dc.html', '') + ': ' + (out.length ? '\n  ' + [...new Set(out)].join('\n  ') : 'clean'));
    await p.close();
  }
  await b.close();
})();
