// Title-safe check: the bounding box of all visible text of an HTML title page at given frames, against the
// title-safe area (10 % margins: x 192–1728, y 108–972 at 1920×1080).
//
// usage: node safe.js PAGE.html [--frames 30,60,90] [--width 1920] [--height 1080] [--margin 0.1] [--hash key]
// Default frames: window.META.hold (a frame or a list) if the page sets it, else 40 %, 60 % and 80 % of the
// title (after the entrance, before the exit). Prints SAFE or OUTSIDE per frame; exits 1 when any is outside.
const puppeteer = require('puppeteer-core');
const path = require('path');

const argv = process.argv.slice(2);
const opt = (k, d) => { const i = argv.indexOf('--' + k); return i >= 0 ? argv[i + 1] : d; };
const page = argv.find((a, i) => !a.startsWith('--') && !(i > 0 && argv[i - 1].startsWith('--')));
const W = +opt('width', 1920), H = +opt('height', 1080), M = +opt('margin', 0.1);

(async () => {
  const browser = await puppeteer.launch({ executablePath: process.env.CHROME_PATH || '/usr/bin/chromium', headless: true,
    args: ['--no-sandbox', '--disable-gpu', '--allow-file-access-from-files'] });
  const tab = await browser.newPage();
  await tab.setViewport({ width: W, height: H });
  const hash = opt('hash', '');
  await tab.goto('file://' + path.resolve(page) + (hash ? '#' + hash : ''), { waitUntil: 'load' });
  await tab.evaluate('Promise.resolve(window.ready).then(() => document.fonts.ready)');
  const meta = await tab.evaluate('window.META || {}');
  const n = meta.frames || 1;
  const frames = opt('frames') ? opt('frames').split(',').map(Number)
    : meta.hold !== undefined ? [].concat(meta.hold) : [0.4, 0.6, 0.8].map(p => Math.round((n - 1) * p));
  const [x0s, y0s, x1s, y1s] = [W * M, H * M, W * (1 - M), H * (1 - M)];
  let bad = 0;
  for (const f of frames) {
    const r = await tab.evaluate(t => {
      window.setTime(t);
      const walk = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
      const rg = document.createRange();
      let n, x0 = 1e9, y0 = 1e9, x1 = -1e9, y1 = -1e9;
      while ((n = walk.nextNode())) {
        if (!n.textContent.trim()) continue;
        const el = n.parentElement, cs = getComputedStyle(el);
        if (cs.visibility === 'hidden' || cs.display === 'none' || +cs.opacity === 0) continue;
        rg.selectNodeContents(n);
        for (const q of rg.getClientRects()) {
          if (!q.width || !q.height) continue;
          x0 = Math.min(x0, q.left); y0 = Math.min(y0, q.top); x1 = Math.max(x1, q.right); y1 = Math.max(y1, q.bottom);
        }
      }
      return [x0, y0, x1, y1].map(Math.round);
    }, f);
    const ok = r[0] >= x0s && r[1] >= y0s && r[2] <= x1s && r[3] <= y1s;
    if (!ok) bad++;
    console.log(`frame ${f}: text box x ${r[0]}–${r[2]}, y ${r[1]}–${r[3]} → ${ok ? 'SAFE' : 'OUTSIDE'} (safe x ${x0s}–${x1s}, y ${y0s}–${y1s})`);
  }
  await browser.close();
  process.exit(bad ? 1 : 0);
})().catch(e => { console.error(e); process.exit(1); });
