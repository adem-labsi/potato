#!/usr/bin/env python3
"""Shaped text → polygon outlines for Blender (3D or flat Arabic and Latin text that Blender can't shape itself).

usage:
  text_outline.py "TEXT" OUT.json [--font 'Tajawal:style=Black'] [--glitch SEED]
  text_outline.py --todo todo.json --out-dir text/          todo.json = [[key, text, font], …]

Text is shaped with Pillow + Raqm (right to left for Arabic), rasterised at 2x, traced with OpenCV, smoothed
and simplified. Output JSON: {"w": width, "h": height, "c": [[[x, y], …], …]} in units where the cap height is
about 0.7, centred on 0,0, y up. Inner contours (holes, dots) are separate polygons: a 2D curve with fill mode
"BOTH" makes holes by itself. Load it in Blender with blender_outline.py.
--glitch SEED slices the glyphs into horizontal bands with random shifts (a glitch variant of the same text).
This is the method of the Posta film's on-screen text; its cache named each file by md5(text|font)[:12]:
use --todo with such keys to keep a cache keyed the same way.
"""
import argparse
import hashlib
import json
import sys
from pathlib import Path

import cv2
import numpy as np
from PIL import Image, ImageDraw, features

sys.path.insert(0, str(Path(__file__).resolve().parent))
from fonts import is_arabic, load_font  # noqa: E402


def outline(text, font, glitch=None):
    px = 420 if len(text) < 14 else 260
    f = load_font(font, px)
    kw = dict(direction="rtl", language="ar") if is_arabic(text) else {}
    b = f.getbbox(text, **kw)
    pad = 20
    im = Image.new("L", (int(b[2] - b[0] + 2 * pad), int(b[3] - b[1] + 2 * pad)), 0)
    ImageDraw.Draw(im).text((pad - b[0], pad - b[1]), text, font=f, fill=255, **kw)
    a = cv2.threshold(cv2.resize(np.array(im), None, fx=2, fy=2, interpolation=cv2.INTER_CUBIC), 127, 255, cv2.THRESH_BINARY)[1]
    if glitch is not None:
        g = np.random.default_rng(int(glitch))
        y, pd = 0, int(px * 0.5)
        a = np.pad(a, ((0, 0), (pd, pd)))
        while y < a.shape[0]:
            h = int(g.integers(int(px * 0.05), int(px * 0.34)))
            d = int(g.normal(0, px * 0.11)) if g.random() < 0.42 else 0
            a[y:y + h] = np.roll(a[y:y + h], d, 1)
            y += h
    cs, _ = cv2.findContours(a, cv2.RETR_CCOMP, cv2.CHAIN_APPROX_NONE)
    cap = px * 2 * 0.7
    W, H = a.shape[1], a.shape[0]
    polys = []
    for c in cs:
        if len(c) < 12:
            continue
        p = c[:, 0, :].astype(float)
        k = np.ones(5) / 5
        p = np.stack([np.convolve(np.r_[p[-2:, i], p[:, i], p[:2, i]], k, "valid") for i in (0, 1)], 1)
        q = cv2.approxPolyDP(p.astype("f4")[:, None], 0.55, True)[:, 0]
        polys.append([[round(float((x - W / 2) / cap), 4), round(float((H / 2 - y) / cap), 4)] for x, y in q])
    return {"text": text, "font": font, "w": round((W - 4 * pad) / cap, 4), "h": round((H - 4 * pad) / cap, 4), "c": polys}


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("text", nargs="?")
    ap.add_argument("out", nargs="?")
    ap.add_argument("--font", default="Tajawal:style=Black")
    ap.add_argument("--glitch", type=int)
    ap.add_argument("--todo", type=Path, help='JSON list of [key, text, font] (font may end in "|SEED" for glitch)')
    ap.add_argument("--out-dir", type=Path, default=Path("."))
    a = ap.parse_args()
    if not features.check("raqm"):
        sys.exit("Pillow has no Raqm here: Arabic would come out unjoined")
    if a.todo:
        a.out_dir.mkdir(parents=True, exist_ok=True)
        for key, text, font in json.loads(a.todo.read_text(encoding="utf-8")):
            font, _, seed = font.partition("|")
            key = key or hashlib.md5(f"{text}|{font}".encode()).hexdigest()[:12]
            (a.out_dir / f"{key}.json").write_text(json.dumps(outline(text, font, seed or None), ensure_ascii=False))
            print(a.out_dir / f"{key}.json")
    elif a.text and a.out:
        r = outline(a.text, a.font, a.glitch)
        Path(a.out).write_text(json.dumps(r, ensure_ascii=False))
        print(f"{a.out}: {len(r['c'])} contours, {r['w']:.2f} x {r['h']:.2f}")
    else:
        ap.error('give "TEXT" OUT.json, or --todo FILE')


if __name__ == "__main__":
    main()
