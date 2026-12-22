"""Shared helpers: find and load a font by family name (variable weights included), and detect Arabic text.

Font names: a .ttf/.otf path, or a family as fontconfig knows it, with options:
  'Tajawal:style=Black'        a static font's style
  'Alexandria:weight=800'      a CSS-style weight (100–900) on a variable font's weight axis
"""
import re
import subprocess
from pathlib import Path

ARABIC = re.compile(r"[؀-ۿݐ-ݿࢠ-ࣿﭐ-﷿ﹰ-﻿]")


def is_arabic(s):
    return bool(ARABIC.search(s))


def font_file(name):
    """A path as is, otherwise fontconfig's best match for the family. Raises if fontconfig would fall back
    to another family (that is how text silently ends up in the wrong font)."""
    p = Path(name)
    if p.suffix.lower() in (".ttf", ".otf", ".ttc") and p.exists():
        return str(p)
    query = re.sub(r":weight=\d+", "", name)
    out = subprocess.run(["fc-match", "-f", "%{file}\n%{family}", query], capture_output=True, text=True).stdout.split("\n")
    fam = query.split(":")[0].strip().lower()
    if len(out) < 2 or not out[0] or fam not in out[1].lower():
        raise SystemExit(f"font {name!r} is not installed (fontconfig offered {out[1] if len(out) > 1 else 'nothing'}); "
                         "see `fc-list :lang=ar family` or pass a .ttf path")
    return out[0]


def load_font(name, size):
    """Pillow font with Raqm layout (shapes Arabic), at the requested variable weight if any."""
    from PIL import ImageFont

    f = ImageFont.truetype(font_file(name), size, layout_engine=ImageFont.Layout.RAQM)
    m = re.search(r"weight=(\d+)", name)
    if m:
        try:
            axes = f.get_variation_axes()
        except Exception:  # not a variable font: the weight comes from the file
            axes = []
        if axes:
            vals = []
            for ax in axes:
                n = ax.get("name")
                n = n.decode() if isinstance(n, bytes) else str(n)
                if n.lower().startswith("weight") or n == "wght":
                    vals.append(max(ax["minimum"], min(ax["maximum"], int(m.group(1)))))
                else:
                    vals.append(ax["default"])
            f.set_variation_by_axes(vals)
    return f
