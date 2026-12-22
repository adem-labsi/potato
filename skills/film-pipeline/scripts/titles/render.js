// Frame-accurate title renderer: drives an HTML page's clock in headless Chromium, one PNG per frame, with
// transparent background and real motion blur (several sub-frame samples averaged in premultiplied alpha).
// Chromium shapes text with HarfBuzz, so Arabic joins, ligatures (لا), shadda and tanwin come out right,
// which Blender's text engine can't do.
//
// usage: node render.js PAGE.html OUTDIR [--name t_main] [--frames N] [--samples 8] [--only 0,12,40]
//                       [--width 1920] [--height 1080] [--hash key]
//
// The page provides:
//   window.META = { frames: 96, moving: [[0, 30], [88, 96]] }   // frame count; ranges that need motion blur
//   window.setTime(frame)                                       // fractional frames allowed (sub-samples)
//   window.ready                                                // a Promise or true once fonts/images loaded
// See example.html. Output: OUTDIR/<name>_0000.png … (RGBA) + meta.json. Then, for compositing:
//   encode.sh 'OUTDIR/<name>_%04d.png' title.mov --prores --fps 25
const puppeteer = require('puppeteer-core');
const { PNG } = require('pngjs');
const fs = require('fs');
const path = require('path');

const argv = process.argv.slice(2);
const opt = (k, d) => { const i = argv.indexOf('--' + k); return i >= 0 ? argv[i + 1] : d; };
const [page, outdir] = argv.filter((a, i) => !a.startsWith('--') && !(i > 0 && argv[i - 1].startsWith('--')));
if (!page || !outdir) { console.error('usage: node render.js PAGE.html OUTDIR [--name N] [--frames N] [--samples 8] [--only 0,12]'); process.exit(2); }
const W = +opt('width', 1920), H = +opt('height', 1080), SAMPLES = +opt('samples', 8);
const name = opt('name', path.basename(page, '.html'));

(async () => {
  const browser = await puppeteer.launch({
    executablePath: process.env.CHROME_PATH || '/usr/bin/chromium',
    headless: true,
    args: ['--no-sandbox', '--disable-gpu', '--font-render-hinting=none', '--force-color-profile=srgb',
           '--hide-scrollbars', '--disable-lcd-text', '--allow-file-access-from-files'],
  });
  const tab = await browser.newPage();
  await tab.setViewport({ width: W, height: H, deviceScaleFactor: 1 });
  const hash = opt('hash', '');
  await tab.goto('file://' + path.resolve(page) + (hash ? '#' + hash : ''), { waitUntil: 'load' });
  await tab.evaluate('Promise.resolve(window.ready).then(() => document.fonts.ready)');
  const meta = Object.assign({ frames: 0, moving: null }, await tab.evaluate('window.META || {}'));
  if (opt('frames')) meta.frames = +opt('frames');
  if (!meta.frames) throw new Error('no frame count: set window.META.frames in the page or pass --frames');
  fs.mkdirSync(outdir, { recursive: true });
  const N = W * H * 4;
  const frames = opt('only') ? opt('only').split(',').map(Number) : [...Array(meta.frames).keys()];
  const t0 = Date.now();
  for (const [k, f] of frames.entries()) {
    const moving = !meta.moving || meta.moving.some(([a, b]) => f >= a - 1 && f <= b + 1);
    const S = moving ? SAMPLES : 1;
    const acc = new Float64Array(N);
    for (let s = 0; s < S; s++) {
      await tab.evaluate(t => window.setTime(t), f + (S > 1 ? (s / S) * 0.5 : 0)); // 180° shutter
      const d = PNG.sync.read(Buffer.from(await tab.screenshot({ omitBackground: true, type: 'png' }))).data;
      for (let i = 0; i < N; i += 4) {
        const a = d[i + 3];
        if (!a) continue;
        acc[i] += d[i] * a; acc[i + 1] += d[i + 1] * a; acc[i + 2] += d[i + 2] * a; acc[i + 3] += a;
      }
    }
    const out = new PNG({ width: W, height: H });
    const o = out.data;
    for (let i = 0; i < N; i += 4) {
      const A = acc[i + 3];
      if (A <= 0) continue;
      o[i] = Math.round(acc[i] / A); o[i + 1] = Math.round(acc[i + 1] / A); o[i + 2] = Math.round(acc[i + 2] / A);
      o[i + 3] = Math.round(A / S);
    }
    fs.writeFileSync(path.join(outdir, `${name}_${String(f).padStart(4, '0')}.png`), PNG.sync.write(out, { colorType: 6 }));
    if (k % 10 === 0 || k === frames.length - 1) console.log(`frame ${f} ${k + 1}/${frames.length} ${((Date.now() - t0) / 1000).toFixed(1)}s`);
  }
  fs.writeFileSync(path.join(outdir, 'meta.json'), JSON.stringify(meta));
  await browser.close();
})().catch(e => { console.error(e); process.exit(1); });
