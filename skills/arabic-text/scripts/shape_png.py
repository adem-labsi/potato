#!/usr/bin/env python3
"""Render text, Arabic included, to a transparent PNG with correct shaping (Pillow + Raqm/HarfBuzz + FriBidi).

usage: shape_png.py "TEXT" OUT.png [--font 'Alexandria:weight=800'] [--size 120] [--color '#ffffff']
                    [--stroke 0] [--stroke-color '#000000'] [--pad 24] [--align right] [--line-spacing 1.25]

Use it for text on textures and image planes (Blender), overlays, thumbnails, posters. Lines are split on
"\\n". Arabic lines are laid out right to left; mixed Arabic/Latin keeps each run in its own direction.
Prints the image size. Fonts: any installed family (`fc-list :lang=ar family`) or a .ttf path.
"""
import argparse
import sys
from pathlib import Path

from PIL import Image, ImageColor, ImageDraw, features

sys.path.insert(0, str(Path(__file__).resolve().parent))
from fonts import is_arabic, load_font  # noqa: E402


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("text")
    ap.add_argument("out")
    ap.add_argument("--font", default="Alexandria:weight=700")
    ap.add_argument("--size", type=int, default=120)
    ap.add_argument("--color", default="#ffffff")
    ap.add_argument("--stroke", type=int, default=0)
    ap.add_argument("--stroke-color", default="#000000")
    ap.add_argument("--pad", type=int, default=24)
    ap.add_argument("--align", choices=["left", "center", "right"], help="default: right for Arabic, left otherwise")
    ap.add_argument("--line-spacing", type=float, default=1.25)
    a = ap.parse_args()
    if not features.check("raqm"):
        sys.exit("Pillow has no Raqm here: Arabic would come out unjoined (install libraqm0/libfribidi0)")
    font = load_font(a.font, a.size)
    lines = a.text.replace("\\n", "\n").split("\n")
    kw = lambda s: {"direction": "rtl", "language": "ar"} if is_arabic(s) else {"direction": "ltr"}
    boxes = [font.getbbox(s, stroke_width=a.stroke, **kw(s)) for s in lines]
    # baselines a line height apart, pushed further down when a line's ink (dots under ي, diacritics, descenders)
    # would touch the next line's
    lh, gap = round(a.size * a.line_spacing), round(a.size * 0.3)
    ys = [a.pad - boxes[0][1]]
    for prev, cur in zip(boxes, boxes[1:]):
        ys.append(ys[-1] + max(lh, prev[3] - cur[1] + gap))
    w = max(b[2] - b[0] for b in boxes) + 2 * a.pad
    h = ys[-1] + boxes[-1][3] + a.pad
    im = Image.new("RGBA", (w, max(h, 1)), (0, 0, 0, 0))
    d = ImageDraw.Draw(im)
    align = a.align or ("right" if is_arabic(a.text) else "left")
    for s, b, y in zip(lines, boxes, ys):
        lw = b[2] - b[0]
        x = {"left": a.pad, "center": (w - lw) // 2, "right": w - a.pad - lw}[align] - b[0]
        d.text((x, y), s, font=font, fill=ImageColor.getrgb(a.color), stroke_width=a.stroke,
               stroke_fill=ImageColor.getrgb(a.stroke_color), **kw(s))
    im.save(a.out)
    print(f"{a.out}: {im.width}x{im.height}")


if __name__ == "__main__":
    main()
