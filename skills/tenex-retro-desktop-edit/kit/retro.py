"""retro.py: the Tenex retro desktop look.

The interface is drawn on a 640x360 "logical" screen with no smoothing, then scaled 3x with hard pixels to
1920x1080. The presenter's footage is never dithered, tinted or filtered: it shows through wherever the
interface is transparent, either full frame or inside a window.

Don't restyle this file per video. Films import it and only decide what appears when.
"""
import json
import math
import os
import re

import numpy as np
from PIL import Image, ImageDraw, ImageEnhance, ImageFont, ImageOps

HERE = os.path.dirname(os.path.abspath(__file__))
LW, LH, SCALE = 640, 360, 3            # logical screen and the hard-pixel scale
W, H = LW * SCALE, LH * SCALE          # 1920x1080
FPS = 30000 / 1001
TWO = 2 / FPS                          # one "drawing": interface motion steps every 2 frames

INK = (18, 17, 20)
PAPER = (250, 248, 240)
YELLOW = (255, 229, 0)                 # the single accent. selection highlight
DOT = (74, 74, 78)                     # desktop pattern dots
CLEAR = (0, 0, 0, 0)
MENU_H = 20
TITLE_H = 20

# ── type: three roles, never a fourth ────────────────────────────────────────────────────────────────
_FONT_FILES = {
    "sys": "PixelifySans[wght].ttf",   # menus, titles, labels (16) and headlines (32). Regular weight only:
                                       # the bold closes up C, G and e at these sizes
    "tag": "Silkscreen-Regular.ttf",   # small caps tags (16)
    "type": "VT323-Regular.ttf",       # typed lines, captions, counters. 20 or 40 ONLY: its pixel grid is 20,
                                       # and at 16 it turns m into n and fills in w
}
_fonts = {}


def font(role="sys", size=16, bold=False):
    key = (role, size, bold)
    if key not in _fonts:
        f = ImageFont.truetype(os.path.join(HERE, "assets", "fonts", _FONT_FILES[role]), size)
        if role == "sys":
            f.set_variation_by_axes([700 if bold else 400])
        _fonts[key] = f
    return _fonts[key]


# Letters are drawn 8x too big, then each logical pixel is switched on only if more than half of it is
# covered. That snaps every glyph to the pixel grid, which plain un-smoothed font rendering does not.
_SS = 8
_ASC = {"sys": 0.92, "tag": 1.0, "type": 0.80}
_glyphs, _lines = {}, {}


def _glyph(role, size, bold, ch):
    key = (role, size, bold, ch)
    if key not in _glyphs:
        big = font(role, size * _SS, bold)
        adv = max(1, int(round(big.getlength(ch) / _SS)))
        im = Image.new("L", ((adv + 4) * _SS, size * 2 * _SS), 0)
        ImageDraw.Draw(im).text((2 * _SS, int(round(_ASC[role] * size)) * _SS), ch, font=big, fill=255, anchor="ls")
        _glyphs[key] = (im.reduce(_SS).point(lambda v: 255 if v >= 128 else 0), adv)
    return _glyphs[key]


def _line(txt, role, size, bold):
    key = (txt, role, size, bold)
    if key not in _lines:
        parts = [_glyph(role, size, bold, ch) for ch in txt]
        w = sum(a for _, a in parts)
        im = Image.new("L", (w + 4, size * 2), 0)
        x = 0
        for g, a in parts:
            im.paste(255, (x, 0), g)
            x += a
        _lines[key] = (im, w)
    return _lines[key]


def text_w(txt, role="sys", size=16, bold=False):
    return _line(txt, role, size, bold)[1]


# ── the screen ───────────────────────────────────────────────────────────────────────────────────────
class Screen:
    """One frame of interface. Transparent pixels show the footage."""

    def __init__(self):
        self.im = Image.new("RGBA", (LW, LH), CLEAR)
        self.d = ImageDraw.Draw(self.im)
        self.d.fontmode = "1"          # no anti-aliasing, ever
        self.video = None              # (x0, y0, x1, y1) logical box when the footage sits in a window


def text(s, xy, txt, role="sys", size=16, fill=INK, bold=False, anchor="lt"):
    """anchor: "lt" left, "mt" centred, "rt" right. y is the top of the line."""
    im, w = _line(txt, role, size, bold)
    x = xy[0] - 2 - (w // 2 if anchor[0] == "m" else w if anchor[0] == "r" else 0)
    s.im.paste(fill + (255,), (int(x), int(xy[1])), im)


_desk = None


def desktop(s):
    """Black desktop with a sparse dot pattern. Call first; it covers the whole screen."""
    global _desk
    if _desk is None:
        _desk = Image.new("RGBA", (LW, LH), INK + (255,))
        px = _desk.load()
        for y in range(0, LH, 4):
            for x in range((y // 4 % 2) * 2, LW, 4):
                px[x, y] = DOT + (255,)
    s.im.paste(_desk)
    s.video = None


def menubar(s, items=("File", "Edit", "View", "Special"), clock="3:47 PM", name="Desktop"):
    d = s.d
    d.rectangle((0, 0, LW - 1, MENU_H - 1), fill=PAPER)
    d.line((0, MENU_H, LW - 1, MENU_H), fill=INK)
    x = 10
    text(s, (x, 2), name)
    x += text_w(name) + 18
    for it in items:
        text(s, (x, 2), it)
        x += text_w(it) + 16
    text(s, (LW - 10, 2), clock, anchor="rt")


def window(s, box, title="", active=True, shadow=True):
    """Paper window with a striped title bar. Returns the content box (inclusive)."""
    x0, y0, x1, y1 = box
    d = s.d
    if shadow:
        d.rectangle((x0 + 2, y0 + 2, x1 + 2, y1 + 2), fill=INK)
    d.rectangle(box, fill=PAPER, outline=INK)
    ty = y0 + TITLE_H
    d.line((x0, ty, x1, ty), fill=INK)
    cx = (x0 + x1) // 2
    if active:
        for ly in range(y0 + 4, ty - 3, 2):
            d.line((x0 + 3, ly, x1 - 3, ly), fill=INK)
        d.rectangle((x0 + 7, y0 + 3, x0 + 20, y0 + 16), fill=PAPER)
        d.rectangle((x0 + 9, y0 + 4, x0 + 19, y0 + 15), fill=PAPER, outline=INK)
    if title:
        tw = text_w(title)
        d.rectangle((cx - tw // 2 - 6, y0 + 1, cx + tw // 2 + 6, ty - 1), fill=PAPER)
        text(s, (cx, y0 + 2), title, anchor="mt")
    return (x0 + 1, ty + 1, x1 - 1, y1 - 1)


def video_window(s, vx, vy, vw, vh, title="", active=True):
    """A window whose content is the footage. vx, vy, vw, vh is the footage box; keep it 16:9."""
    window(s, (vx - 3, vy - 3 - TITLE_H, vx + vw + 2, vy + vh + 2), title, active)
    s.d.rectangle((vx, vy, vx + vw - 1, vy + vh - 1), fill=CLEAR)
    s.video = (vx, vy, vx + vw - 1, vy + vh - 1)


def mini_window(s, box, active=True, title_h=9):
    """Tiny window for screens-inside-screens: bars instead of text. Returns the content box."""
    x0, y0, x1, y1 = box
    d = s.d
    d.rectangle((x0 + 1, y0 + 1, x1 + 1, y1 + 1), fill=INK)
    d.rectangle(box, fill=PAPER, outline=INK)
    d.line((x0, y0 + title_h, x1, y0 + title_h), fill=INK)
    if active:
        for ly in range(y0 + 2, y0 + title_h - 1, 2):
            d.line((x0 + 2, ly, x1 - 2, ly), fill=INK)
        d.rectangle((x0 + 3, y0 + 1, x0 + 9, y0 + title_h - 1), fill=PAPER)
        d.rectangle((x0 + 4, y0 + 2, x0 + 8, y0 + title_h - 2), fill=PAPER, outline=INK)
    return (x0 + 1, y0 + title_h + 1, x1 - 1, y1 - 1)


def dialog(s, box, shadow=True):
    """Alert box: paper with a heavy inner rule. Returns the content box."""
    x0, y0, x1, y1 = box
    d = s.d
    if shadow:
        d.rectangle((x0 + 2, y0 + 2, x1 + 2, y1 + 2), fill=INK)
    d.rectangle(box, fill=PAPER, outline=INK)
    d.rectangle((x0 + 3, y0 + 3, x1 - 3, y1 - 3), outline=INK, width=2)
    return (x0 + 8, y0 + 8, x1 - 8, y1 - 8)


def button(s, box, label, pressed=False):
    x0, y0, x1, y1 = box
    s.d.rounded_rectangle(box, radius=4, fill=INK if pressed else PAPER, outline=INK, width=2)
    text(s, ((x0 + x1) // 2 + 1, (y0 + y1) // 2 - 8), label, fill=PAPER if pressed else INK, anchor="mt")


def progress(s, box, frac, chunks=12):
    """Bar that fills in whole chunks, in the accent colour."""
    x0, y0, x1, y1 = box
    s.d.rectangle(box, fill=PAPER, outline=INK)
    n = int(max(0.0, min(1.0, frac)) * chunks + 1e-6)
    if n:
        s.d.rectangle((x0 + 2, y0 + 2, x0 + 2 + (x1 - x0 - 4) * n // chunks, y1 - 2), fill=YELLOW)


def highlight(s, xy, txt, size=16, bold=False, role="sys"):
    """Text with a selection highlight behind it: the look's way of stressing one word."""
    x, y = xy
    w = text_w(txt, role, size, bold)
    s.d.rectangle((x - 3, y, x + w + 2, y + size + 1), fill=YELLOW)
    text(s, (x, y), txt, role, size, INK, bold)
    return w


def zoom_rect(s, a, b, f):
    """One step of the classic opening animation: an outline between box a and box b (f from 0 to 1)."""
    r = [int(round(a[k] + (b[k] - a[k]) * f)) for k in range(4)]
    s.d.rectangle(r, outline=PAPER)
    s.d.rectangle((r[0] + 1, r[1] + 1, r[2] - 1, r[3] - 1), outline=INK)


# ── icons: 16x16 maps. X = ink, o = paper (turns yellow when selected), . = see-through ──────────────
ICONS = {
    "bot": [
        "......XXXX......", "......XooX......", "......XXXX......", ".......XX.......",
        "..XXXXXXXXXXXX..", ".XooooooooooooX.", ".XooooooooooooX.", ".XooXXooooXXooX.",
        ".XooXXooooXXooX.", ".XooooooooooooX.", ".XooooooooooooX.", ".XooXXXXXXXXooX.",
        ".XooooooooooooX.", ".XooooooooooooX.", "..XXXXXXXXXXXX..", "................",
    ],
    "chat": [
        "................", "..XXXXXXXXXXXX..", ".XooooooooooooX.", ".XooooooooooooX.",
        ".XooXXXXXXXXooX.", ".XooooooooooooX.", ".XooXXXXXXooooX.", ".XooooooooooooX.",
        ".XooXXXXXXXXooX.", ".XooooooooooooX.", ".XooooooooooooX.", "..XXXoooXXXXXX..",
        "....XooX........", "....XoX.........", "....XX..........", "................",
    ],
    "computer": [
        "..XXXXXXXXXXXX..", ".XooooooooooooX.", ".XoXXXXXXXXXXoX.", ".XoXooooooooXoX.",
        ".XoXooooooooXoX.", ".XoXooooooooXoX.", ".XoXooooooooXoX.", ".XoXXXXXXXXXXoX.",
        ".XooooooooooooX.", ".XoooooooXXXXoX.", ".XooooooooooooX.", ".XXXXXXXXXXXXXX.",
        "..XooooooooooX..", "..XXXXXXXXXXXX..", "................", "................",
    ],
    "doc": [
        "...XXXXXXXX.....", "...XooooooXX....", "...XooooooXoX...", "...XooooooXXXX..",
        "...XoooooooooX..", "...XoXXXXXXooX..", "...XoooooooooX..", "...XoXXXXXXXoX..",
        "...XoooooooooX..", "...XoXXXXXoooX..", "...XoooooooooX..", "...XoXXXXXXXoX..",
        "...XoooooooooX..", "...XoooooooooX..", "...XXXXXXXXXXX..", "................",
    ],
    "mail": [
        "................", "................", ".XXXXXXXXXXXXXX.", ".XXooooooooooXX.",
        ".XoXooooooooXoX.", ".XooXooooooXooX.", ".XoooXooooXoooX.", ".XooooXXXXooooX.",
        ".XooooooooooooX.", ".XooooooooooooX.", ".XooooooooooooX.", ".XooooooooooooX.",
        ".XXXXXXXXXXXXXX.", "................", "................", "................",
    ],
    "table": [
        "................", ".XXXXXXXXXXXXXX.", ".XXXXXXXXXXXXXX.", ".XooooXooooXooX.",
        ".XooooXooooXooX.", ".XXXXXXXXXXXXXX.", ".XooooXooooXooX.", ".XooooXooooXooX.",
        ".XXXXXXXXXXXXXX.", ".XooooXooooXooX.", ".XooooXooooXooX.", ".XXXXXXXXXXXXXX.",
        ".XooooXooooXooX.", ".XooooXooooXooX.", ".XXXXXXXXXXXXXX.", "................",
    ],
    "globe": [
        ".....XXXXXX.....", "...XXooXXooXX...", "..XooXooooXooX..", ".XooXooooooXooX.",
        ".XoXooooooooXoX.", "XXXXXXXXXXXXXXXX", "XooXooooooooXooX", "XooXooooooooXooX",
        "XooXooooooooXooX", "XXXXXXXXXXXXXXXX", ".XoXooooooooXoX.", ".XooXooooooXooX.",
        "..XooXooooXooX..", "...XXooXXooXX...", ".....XXXXXX.....", "................",
    ],
    "app": [
        "................", "XXXXXXXXXXXXXXXX", "XoXoXoXXXXXXXXXX", "XXXXXXXXXXXXXXXX",
        "XooooooooooooooX", "XoXXXXooXXXXXXoX", "XoXXXXooooooooXX", "XoXXXXooXXXXXXoX",
        "XoXXXXooooooooXX", "XooooooooXXXXXoX", "XoXXXXXooooooooX", "XooooooooXXXXXoX",
        "XoXXXXXooooooooX", "XooooooooooooooX", "XXXXXXXXXXXXXXXX", "................",
    ],
    "folder": [
        "................", "..XXXXX.........", ".XoooooX........", ".XooooooXXXXXXX.",
        ".XooooooooooooX.", ".XXXXXXXXXXXXXX.", ".XooooooooooooX.", ".XooooooooooooX.",
        ".XooooooooooooX.", ".XooooooooooooX.", ".XooooooooooooX.", ".XooooooooooooX.",
        ".XooooooooooooX.", ".XXXXXXXXXXXXXX.", "................", "................",
    ],
}
for _n, _rows in ICONS.items():
    assert len(_rows) == 16 and all(len(r) == 16 for r in _rows), f"icon {_n} must be 16x16"

CURSOR = [
    "X...........", "XX..........", "XoX.........", "XooX........", "XoooX.......", "XooooX......",
    "XoooooX.....", "XooooooX....", "XoooooooX...", "XooooooooX..", "XoooooXXXXX.", "XooXooX.....",
    "XoX.XooX....", "XX..XooX....", "X....XooX...", ".....XooX...", "......XX....",
]

_sprites = {}


def _sprite(rows, edge, fill, halo, scale):
    key = (id(rows), edge, fill, halo, scale)
    if key not in _sprites:
        h, w = len(rows), len(rows[0])
        im = Image.new("RGBA", (w + 2, h + 2), CLEAR)
        px = im.load()
        for y, row in enumerate(rows):
            for x, ch in enumerate(row):
                if ch == "X":
                    px[x + 1, y + 1] = edge + (255,)
                elif ch == "o":
                    px[x + 1, y + 1] = fill + (255,)
        if halo is not None:
            solid = [[px[x, y][3] > 0 for x in range(w + 2)] for y in range(h + 2)]
            for y in range(h + 2):
                for x in range(w + 2):
                    if not solid[y][x] and any(
                        0 <= x + dx < w + 2 and 0 <= y + dy < h + 2 and solid[y + dy][x + dx]
                        for dx, dy in ((1, 0), (-1, 0), (0, 1), (0, -1))
                    ):
                        px[x, y] = halo + (255,)
        _sprites[key] = im.resize(((w + 2) * scale, (h + 2) * scale), Image.NEAREST)
    return _sprites[key]


def icon(s, name, x, y, label=None, selected=False, scale=2):
    """Icon with its top-left at x, y (36x36 at scale 2). The label sits under it in a box."""
    sp = _sprite(ICONS[name], INK, YELLOW if selected else PAPER, PAPER, scale)
    s.im.paste(sp, (x, y), sp)
    if label:
        tw = text_w(label)
        cx = x + sp.width // 2
        ly = y + sp.height + 2
        s.d.rectangle((cx - tw // 2 - 4, ly, cx + tw // 2 + 4, ly + 17), fill=YELLOW if selected else INK)
        text(s, (cx, ly), label, fill=INK if selected else PAPER, anchor="mt")
    return (x, y, x + sp.width - 1, y + sp.height - 1)


def cursor(s, x, y, who="you", tag=None, side="right"):
    """Arrow with its tip at x, y. "you" is ink with a paper edge; "bot" is the accent colour.
    The tag hangs below the arrow on the side you choose, so two cursors can sit close together."""
    sp = _sprite(CURSOR, PAPER, INK, None, 1) if who == "you" else _sprite(CURSOR, INK, YELLOW, PAPER, 1)
    s.im.paste(sp, (x - 1, y - 1), sp)
    if tag:
        tw = text_w(tag, "tag")
        bx, by = (x + 12, y + 14) if side == "right" else (x - tw - 12, y + 14)
        s.d.rectangle((bx, by, bx + tw + 7, by + 17), fill=PAPER if who == "you" else YELLOW, outline=INK)
        text(s, (bx + 4, by - 2), tag, "tag", fill=INK)      # caps sit centred in the 18-pixel box


# ── pictures: only inserts are dithered, never the presenter ─────────────────────────────────────────
_dithers = {}


def dither(path_or_img, size, gamma=0.7, contrast=1.2, key=None, centering=(0.5, 0.5)):
    """Photo -> one-bit paper/ink picture (Atkinson). Cached; pass key for an in-memory image."""
    key = key or (str(path_or_img), size, gamma, contrast)
    if key not in _dithers:
        im = Image.open(path_or_img) if isinstance(path_or_img, str) else path_or_img
        g = ImageOps.fit(im.convert("L"), size, Image.LANCZOS, centering=centering)
        g = ImageOps.autocontrast(g, cutoff=1)
        g = g.point([int(255 * (v / 255) ** gamma) for v in range(256)])
        g = ImageEnhance.Contrast(g).enhance(contrast)
        w, h = size
        px = [float(v) for v in g.getdata()]
        for y in range(h):
            for x in range(w):
                i = y * w + x
                new = 255.0 if px[i] > 127 else 0.0
                e = (px[i] - new) / 8.0
                px[i] = new
                for dx, dy in ((1, 0), (2, 0), (-1, 1), (0, 1), (1, 1), (0, 2)):
                    nx, ny = x + dx, y + dy
                    if 0 <= nx < w and ny < h:
                        px[ny * w + nx] += e
        out = Image.new("RGB", size)
        out.putdata([PAPER if v > 127 else INK for v in px])
        _dithers[key] = out
    return _dithers[key]


def reveal(s, img, xy, k, rows=4):
    """Paste a picture that draws in from the top in `rows` steps (k = drawings since it started)."""
    if k < 0:
        return
    h = img.height * min(rows, k + 1) // rows
    s.im.paste(img.crop((0, 0, img.width, h)), xy)


# ── timing: everything hangs off the presenter's words ──────────────────────────────────────────────
WORDS = []


def load_words(path):
    global WORDS
    WORDS = json.load(open(path))
    return WORDS


def _norm(w):
    return re.sub(r"[^a-z0-9]", "", w.lower())


def word_t(word, nth=1, after=0.0, end=False):
    """Start time (or end time) of the nth time the presenter says `word`, counted from `after` seconds."""
    n = 0
    for w in WORDS:
        if w["s"] >= after and _norm(w["w"]) == _norm(word):
            n += 1
            if n == nth:
                return w["e"] if end else w["s"]
    raise KeyError(f"word {word!r} #{nth} not found after {after}s")


def steps(t, t0):
    """How many drawings (2-frame steps) have passed since t0. Negative before t0."""
    return int(math.floor((t - t0) / TWO + 1e-6))


def glide(a, b, t, t0, t1):
    """Cursor travel from a to b between t0 and t1, moving on twos with an ease-out. Returns whole pixels."""
    n = max(1, steps(t1, t0))
    k = min(n, max(0, steps(t, t0)))
    f = 1 - (1 - k / n) ** 3
    return (int(round(a[0] + (b[0] - a[0]) * f)), int(round(a[1] + (b[1] - a[1]) * f)))


def typed(txt, t, t0, cps=20):
    """Text typed on twos from t0. Returns (visible text, caret_on)."""
    k = steps(t, t0)
    if k < 0:
        return "", False
    n = int(k * TWO * cps) + 1
    return txt[:n], n < len(txt) or (k // 4) % 2 == 0


# ── putting it on the footage ───────────────────────────────────────────────────────────────────────
def compose(src, s, crop=(0.0, 0.0, 1.0, 1.0)):
    """src: HxWx3 uint8 source frame. Returns the finished frame.
    Where the interface is transparent the output IS the source pixel (full-frame mode), or the cropped,
    smoothly scaled footage (window mode). Nothing else is done to the footage."""
    ui = np.asarray(s.im.resize((W, H), Image.NEAREST))
    solid = ui[..., 3:4] > 0
    if s.video is None:
        under = src
    else:
        x0, y0, x1, y1 = s.video
        bw, bh = (x1 - x0 + 1) * SCALE, (y1 - y0 + 1) * SCALE
        im = Image.fromarray(src)
        sw, sh = im.size
        c = im.crop((int(crop[0] * sw), int(crop[1] * sh), int(crop[2] * sw), int(crop[3] * sh)))
        under = np.zeros((H, W, 3), np.uint8)
        under[y0 * SCALE:y0 * SCALE + bh, x0 * SCALE:x0 * SCALE + bw] = np.asarray(c.resize((bw, bh), Image.LANCZOS))
    return np.where(solid, ui[..., :3], under)


def follow(t, start, moves):
    """Cursor position at t. moves = [(t0, t1, (x, y)), ...] in time order; it rests between moves."""
    prev = start
    for t0, t1, b in moves:
        if t < t0:
            return prev
        if t < t1:
            return glide(prev, b, t, t0, t1)
        prev = b
    return prev
