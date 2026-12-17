"""Ready-made glass devices built on glass.py. A film builds a list of these and calls .draw(frame, t, ...) per frame.

Every device has: a Life (t_in / t_out in film seconds), a place, and content drawn with Inter.
Layer is "behind" (drawn on the clean plate, then the presenter is put back on top with the matte) or "over".

Devices
  Stage        where the footage sits: "full", pull-outs ("left"/"right": a glass window over a moving backdrop)
               and full takeovers ("off_left"/"off_right": he slides out, the backdrop owns the screen)
  Captions     glass pill at the bottom, 2-4 words at a time, the spoken word sits in an ink capsule that slides
  Card         any rounded glass card; content is an image or a function of time (animated)
  TileGrid     separate glass tiles (icon + label), one per word; can fall away on a word
  Dock         a capsule of icons that pop in one per word
Content builders for Card
  stat_card, counter_card (counts up), title_card, wordmark_plate (a logo alone), label_pill (optional 3D icon),
  headline_card, checklist_card (ticks on words), chart_card (a line draws on), button_pill
"""
import math
import os
import subprocess

import numpy as np
from PIL import Image, ImageDraw, ImageFilter

import glass as G
from glass import u


# ---------------------------------------------------------------- helpers

def spec_pos(t, t_in):
    """Specular highlight x (0..1): one sweep as the panel lands, then a slow drift."""
    a = t - t_in
    sweep = G.ease_out(a / 0.7)
    return -0.25 + 0.6 * sweep + 0.08 * math.sin(0.9 * t + t_in)


# ---------------------------------------------------------------- world camera
# A film can lay a full takeover out on one big canvas and move a camera across it (pan / zoom / dive), so the
# board reads as one continuous diagram world. Devices with world=True are placed through the camera.
CAM = {"c": None, "z": 1.0}


def set_camera(cx=None, cy=None, z=1.0):
    """Camera centre (1080p canvas px) and zoom for the devices drawn next. set_camera() = no camera."""
    CAM["c"] = None if cx is None else (u(cx), u(cy))
    CAM["z"] = z


def cam_xy(x, y):
    """Canvas px -> screen px, plus the zoom factor."""
    if CAM["c"] is None:
        return x, y, 1.0
    W, H = u(1920), u(1080)
    z = CAM["z"]
    return (x - CAM["c"][0]) * z + W / 2, (y - CAM["c"][1]) * z + H / 2, z


def load_icon(path, size):
    """An icon image, fitted into size x size. If the file is missing (assets not made yet) returns a soft
    placeholder disc and warns, so tools that import the film (facebox, matte, stills) still run."""
    try:
        im = Image.open(path).convert("RGBA")
    except (FileNotFoundError, OSError):
        print(f"WARNING: icon missing, placeholder used: {path}")
        im = Image.new("RGBA", (256, 256), (0, 0, 0, 0))
        ImageDraw.Draw(im).ellipse([28, 28, 228, 228], fill=(255, 255, 255, 170), outline=(150, 156, 170, 200), width=6)
    im.thumbnail((int(size), int(size)), Image.LANCZOS)
    return im


def plate(frame, matte):
    """Background with the presenter filled in from his surroundings. Glass placed BEHIND him refracts this,
    so his colours never smear into a panel he is standing in front of. Not shown on its own."""
    m = matte[..., 0] if matte.ndim == 3 else matte
    keep = (1 - np.clip(m * 1.6, 0, 1))[..., None].astype(np.float32)
    f = frame.astype(np.float32) / 255.0
    num = G._blur(f * keep, u(60))
    den = G._blur(np.repeat(keep, 3, axis=2), u(60))[..., :1]
    fill = num / np.maximum(den, 1e-3)
    out = f * keep + fill * (1 - keep)
    return np.clip(out * 255, 0, 255).astype(np.uint8)


def put_back(frame, clean, matte):
    """Presenter back on top (untouched source pixels) after drawing behind-layer glass."""
    m = matte if matte.ndim == 3 else matte[..., None]
    return (frame * (1 - m) + clean * m + 0.5).astype(np.uint8)


# ---------------------------------------------------------------- content builders (return RGBA images)

def stat_card(th, big, label, w=500, h=300, pad_left=84, label_above=False, big_size=150):
    """Big text + small label. label_above=True puts the label first (e.g. "leave with" / "an edge").
    pad_left: inner left margin; raise it when the card's left edge tucks behind the presenter's head."""
    w, h, pad_left = int(u(w)), int(u(h)), int(u(pad_left))
    im = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    dr = ImageDraw.Draw(im)
    fb, fl = G.font("Bold", u(big_size)), G.font("Medium", u(40))
    col = th["accent"] if th.get("accent_text") else th["ink"]
    if label_above:
        G.draw_text(dr, (pad_left + u(6), u(34)), label, fl, th["sub"] + (255,))
        G.draw_text(dr, (pad_left, u(80)), big, fb, col + (255,), tracking=-0.04)
    else:
        G.draw_text(dr, (pad_left, u(40)), big, fb, col + (255,), tracking=-0.04)
        G.draw_text(dr, (pad_left + u(6), u(212)), label, fl, th["sub"] + (255,))
    return im


def wordmark_plate(logo_path, h=200, pad=70, logo_h=96):
    """A plate that is just a logo (a brand reveal: "welcome to Tenex")."""
    lg = G.logo(logo_path, u(logo_h))
    w, h = int(lg.width + 2 * u(pad)), int(u(h))
    im = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    im.alpha_composite(lg, ((w - lg.width) // 2, (h - lg.height) // 2))
    return im


def title_card(th, title, logo_path=None, w=600, h=230, pad=48, size=100):
    """Small logo line + a big title. size: title font size at 1080p."""
    w, h, pad = int(u(w)), int(u(h)), int(u(pad))
    S = 2
    im = Image.new("RGBA", (w * S, h * S), (0, 0, 0, 0))
    dr = ImageDraw.Draw(im)
    lh = u(30) * size / 100
    y = (h - (lh + u(22) + size * 0.86)) / 2 if logo_path else (h - size * 0.86) / 2
    if logo_path:
        lg = G.logo(logo_path, lh * S)
        im.alpha_composite(lg, (int(pad * S), int(y * S)))
        y += lh + u(22)
    G.draw_text(dr, ((pad - u(4) * size / 100) * S, (y - size * 0.2) * S), title, G.font("Bold", u(size) * S),
                th["ink"] + (255,), tracking=-0.035)
    return im.resize((w, h), Image.LANCZOS)


def label_pill(th, word, icon_path=None, h=150, pad=36):
    h, pad = int(u(h)), int(u(pad))
    f = G.font("SemiBold", u(70))
    tw = G.measure(word, f, -0.02)
    ic = None
    if icon_path:
        ic = load_icon(icon_path, h * 0.92)
    w = int(pad + (ic.width + u(14) if ic else u(18)) + tw + pad + u(10))
    im = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    x = pad - (u(12) if ic else 0)
    if ic:
        im.alpha_composite(ic, (int(x), (h - ic.height) // 2))
        x += ic.width + u(14)
    G.draw_text(ImageDraw.Draw(im), (x, (h - u(70)) / 2 - u(12)), word, f, th["ink"] + (255,), tracking=-0.02)
    return im


def headline_card(th, lines, w=470, h=200, pad=40):
    w, h, pad = int(u(w)), int(u(h)), int(u(pad))
    im = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    dr = ImageDraw.Draw(im)
    f = G.font("Bold", u(54))
    for k, s in enumerate(lines):
        G.draw_text(dr, (pad, pad - u(8) + k * u(62)), s, f, th["ink"] + (255,), tracking=-0.025)
    return im


# ---------------------------------------------------------------- devices

class Card:
    """A glass card that springs in: scales up from 0.88 (with a small overshoot) and rises a little while
    blur, tint, lens and rim materialise. Exit: shrinks 6%, drops 10 px, de-materialises. No opacity fades.
    content: an RGBA image, or a function f(t_local) -> RGBA image (same size every call) for animated content
    (counters, checklists, charts). press_at: film time of a 'button press' (quick squash and spring back)."""

    def __init__(self, life, cx, cy, content, th, layer="over", r=40, rise=26, scale_from=0.88, exit_drop=10,
                 press_at=None, slide_x=0):
        self.life, self.cx, self.cy, self.content, self.th = life, u(cx), u(cy), content, th
        self.layer, self.r, self.rise, self.scale_from, self.exit_drop = layer, (u(r) if r is not None else None), u(rise), scale_from, u(exit_drop)
        self.press_at, self.slide_x = press_at, u(slide_x)
        self.moves = []

    def move(self, t, cx=None, cy=None, scale=None, dur=0.55, bounce=0.14):
        """Spring to a new centre and/or scale at time t (a morph: the card glides and resizes in place)."""
        self.moves.append((t, None if cx is None else u(cx), None if cy is None else u(cy), scale, dur, bounce))
        self.moves.sort(key=lambda m: m[0])
        return self

    def _placed(self, t):
        cx, cy, sc = self.cx, self.cy, 1.0
        for (mt, mx, my, ms, d, b) in self.moves:
            if t < mt:
                break
            k = G.spring(t - mt, d, b)
            cx = cx if mx is None else G.lerp(cx, mx, k)
            cy = cy if my is None else G.lerp(cy, my, k)
            sc = sc if ms is None else G.lerp(sc, ms, k)
        return cx, cy, sc

    def draw(self, frame, t, backdrop=None):
        st = self.life.state(t)
        if not st:
            return
        pos, mat, out = st
        base_cx, base_cy, msc = self._placed(t)
        s = (self.scale_from + (1 - self.scale_from) * pos) * (1 - 0.06 * out) * msc
        if self.press_at is not None and t >= self.press_at:
            a = t - self.press_at
            s *= 1 - 0.07 * math.exp(-a * 9) * math.cos(min(a * 14, math.pi / 2) * 0) * (1 if a < 0.6 else 0)
        cy = base_cy + self.rise * (1 - pos) + self.exit_drop * out
        cx = base_cx + self.slide_x * (1 - pos)
        if getattr(self, "world", False):
            cx, cy, z = cam_xy(cx, cy)
            s *= z
        content = self.content(t - self.life.t_in) if callable(self.content) else self.content
        w, h = content.width * s, content.height * s
        c = content.resize((max(1, int(w)), max(1, int(h))), Image.BILINEAR) if abs(s - 1) > 1e-3 else content
        G.glass(frame, cx, cy, w, h, self.th, r=(self.r * s if self.r is not None else None), mat=mat, content=c,
                content_alpha=G.ease_out(mat * 1.4 - 0.25), spec_x=spec_pos(t, self.life.t_in), backdrop=backdrop)


class Captions:
    """Glass caption pill, low centre. words: [{"w","s","e"}] in film seconds. end: film duration (the last
    pill exits before the cut ends).
    The pill morphs its width between chunks (spring); when the next chunk is wider the pill starts growing a
    moment early, and it is never narrower than the text it shows, so words are never clipped. The spoken word
    sits in an ink capsule that slides from word to word; text colour follows what the text overlaps."""

    def __init__(self, words, th, cy=960, size=46, max_words=4, max_chars=24, gap_break=0.45, linger=0.35, end=None):
        self.th, self.cy, self.size = th, u(cy), u(size)
        self.cx_fn = None          # optional f(t) -> caption centre x (set to stage.free_cx to follow pull-outs)
        self.f = G.font("SemiBold", self.size)
        self.chunks = self._chunk(words, max_words, max_chars, gap_break)
        self.padx, self.h, self.gap, self.cap_pad = u(34), u(88), u(24), u(13)
        for c in self.chunks:
            c["ws"] = [G.measure(w["w"], self.f) for w in c["words"]]
            c["width"] = sum(c["ws"]) + self.gap * (len(c["ws"]) - 1) + 2 * self.padx
        for k, c in enumerate(self.chunks):
            c["on"] = c["words"][0]["s"] - 0.06
            nxt = self.chunks[k + 1]["words"][0]["s"] - 0.06 if k + 1 < len(self.chunks) else 1e9
            c["off"] = min(nxt, c["words"][-1]["e"] + linger) if nxt - c["words"][-1]["e"] > 0.6 else nxt
            if end is not None:
                c["off"] = min(c["off"], end - 0.02)
        self.runs, run = [], []
        for c in self.chunks:
            if run and c["on"] - run[-1]["off"] > 0.01:
                self.runs.append(run)
                run = []
            run.append(c)
        if run:
            self.runs.append(run)

    @staticmethod
    def _chunk(words, max_words, max_chars, gap_break):
        """2-4 words per chunk, broken at punctuation and pauses. A one-word tail is folded into the chunk
        before it, so a chunk can reach 5 words."""
        chunks, cur = [], []
        for k, w in enumerate(words):
            cur.append(dict(w))
            end_punct = w["w"][-1:] in ".,!?;:"
            nxt_gap = words[k + 1]["s"] - w["e"] if k + 1 < len(words) else 9
            chars = sum(len(x["w"]) + 1 for x in cur)
            if end_punct or len(cur) >= max_words or chars >= max_chars or nxt_gap > gap_break:
                chunks.append({"words": cur})
                cur = []
        if cur:
            chunks.append({"words": cur})
        merged = []
        for c in chunks:
            if merged and len(c["words"]) == 1 and c["words"][0]["s"] - merged[-1]["words"][-1]["e"] < gap_break:
                merged[-1]["words"] += c["words"]
            else:
                merged.append(c)
        for c in merged:
            for w in c["words"]:
                w["w"] = w["w"].rstrip(".,!?;:")
        return merged

    def draw(self, frame, t, backdrop=None):
        SS = 2  # supersample the pill content so the capsule edge is smooth
        for run in self.runs:
            t_on, t_off = run[0]["on"], run[-1]["off"]
            if not (t_on - 0.2 <= t < t_off):
                continue
            k = max([i for i, c in enumerate(run) if c["on"] <= t] or [0])
            if t < run[0]["on"]:
                continue
            c = run[k]
            life = G.Life(t_on, t_off, dur=0.45, bounce=0.18, exit_dur=0.18)
            pos, mat, out = life.state(t)
            # width: morph toward the next chunk a little early if it is wider; never narrower than the text
            wv = c["width"]
            if k > 0:
                wv = G.lerp(run[k - 1]["width"], c["width"], min(G.spring(t - c["on"], 0.3, 0.12), 1.08))
            if k + 1 < len(run) and run[k + 1]["width"] > c["width"] and t > run[k + 1]["on"] - 0.16:
                wv = G.lerp(c["width"], run[k + 1]["width"], min(G.spring(t - (run[k + 1]["on"] - 0.16), 0.3, 0.1), 1.05))
            wv = max(wv, c["width"])
            s = (0.9 + 0.1 * pos) * (1 - 0.05 * out)
            w, h = wv * s, self.h * s
            W2, H2 = int(w * SS), int(h * SS)
            im = Image.new("RGBA", (W2, H2), (0, 0, 0, 0))
            ss = s * SS
            total = c["width"] - 2 * self.padx
            x0 = (W2 - total * ss) / 2
            xs, x = [], x0
            for ww in c["ws"]:
                xs.append(x)
                x += (ww + self.gap) * ss
            act = None
            for i, wd in enumerate(c["words"]):
                if wd["s"] - 0.04 <= t:
                    act = i
            cap = Image.new("L", im.size, 0)
            if act is not None:
                pad = self.cap_pad * ss
                a_rect = (xs[act] - pad, xs[act] + c["ws"][act] * ss + pad)
                if act > 0:
                    p_rect = (xs[act - 1] - pad, xs[act - 1] + c["ws"][act - 1] * ss + pad)
                    kk = min(G.spring(t - c["words"][act]["s"] + 0.04, 0.26, 0.1), 1.05)
                    a_rect = (G.lerp(p_rect[0], a_rect[0], kk), G.lerp(p_rect[1], a_rect[1], kk))
                ImageDraw.Draw(cap).rounded_rectangle([a_rect[0], u(14) * ss, a_rect[1], H2 - u(14) * ss],
                                                      radius=(H2 - u(28) * ss) / 2, fill=255)
                im.paste(Image.new("RGBA", im.size, self.th["accent"] + (255,)), (0, 0), cap)
            # new words rise into place inside the pill (no opacity fade)
            rise = u(16) * ss * (1 - min(1.0, G.spring(t - c["on"], 0.28, 0.0)))
            fs = G.font("SemiBold", self.size * ss)
            ink = Image.new("RGBA", im.size, (0, 0, 0, 0))
            lit = Image.new("RGBA", im.size, (0, 0, 0, 0))
            di, dl = ImageDraw.Draw(ink), ImageDraw.Draw(lit)
            for i, wd in enumerate(c["words"]):
                xy = (xs[i], (H2 - self.size * ss) / 2 - u(7) * ss + rise)
                G.draw_text(di, xy, wd["w"], fs, self.th["ink"] + (255,))
                G.draw_text(dl, xy, wd["w"], fs, self.th["accent_ink"] + (255,))
            im.alpha_composite(Image.composite(lit, ink, cap))
            im = im.resize((int(w), int(h)), Image.LANCZOS)
            cx = self.cx_fn(t) if self.cx_fn else frame.shape[1] / 2
            G.glass(frame, cx, self.cy + u(10) * out, w, h, self.th,
                    mat=mat, content=im, spec_x=spec_pos(t, t_on), backdrop=backdrop)


class Dock:
    """Capsule of icons. The dock springs in, then each icon pops in on its own word.
    fall_at: optional time when the whole dock drops away (e.g. on 'falling behind'). Without it the dock exits
    like a card (quick shrink and de-materialise) ending at t_out."""

    def __init__(self, t_in, t_out, cx, cy, icons, pops, th, icon=92, gap=18, padx=22, fall_at=None, layer="over"):
        self.t_in, self.t_out, self.cx, self.cy, self.th = t_in, t_out, u(cx), u(cy), th
        self.life = G.Life(t_in, t_out)
        self.icons = [load_icon(p, 512) for p in icons]
        self.pops, self.icon, self.gap, self.padx, self.fall_at, self.layer = pops, u(icon), u(gap), u(padx), fall_at, layer
        self.w = len(icons) * self.icon + (len(icons) - 1) * self.gap + 2 * self.padx
        self.h = self.icon + 2 * u(22)
        for im in self.icons:
            im.thumbnail((int(self.icon), int(self.icon)), Image.LANCZOS)

    def draw(self, frame, t, backdrop=None):
        if not (self.t_in <= t < self.t_out):
            return
        pos = G.spring(t - self.t_in, 0.5, 0.2)
        mat = G.ease_out((t - self.t_in) / 0.28)
        dy, ex, sx = 0.0, 0.0, 1.0
        if self.fall_at is not None and t >= self.fall_at:
            k = (t - self.fall_at) / (self.t_out - self.fall_at)
            ex = G.ease_in(k)
            dy = u(140) * ex
            mat *= 1 - G.ease_in(min(1, k * 1.2))
        elif self.fall_at is None:
            k = G.ease_in((t - (self.t_out - 0.22)) / 0.22)
            mat *= 1 - k
            sx = 1 - 0.06 * k
        s = (0.88 + 0.12 * pos) * sx
        w, h = self.w * s, self.h * s
        im = Image.new("RGBA", (int(w), int(h)), (0, 0, 0, 0))
        for k, ic in enumerate(self.icons):
            if t < self.pops[k] - 0.05:
                continue
            p = G.spring(t - self.pops[k] + 0.05, 0.42, 0.28)
            sc = max(0.01, (0.4 + 0.6 * p) * s)
            r = ic.resize((max(1, int(ic.width * sc)), max(1, int(ic.height * sc))), Image.BILINEAR)
            cxk = (self.padx + k * (self.icon + self.gap) + self.icon / 2) * s
            oy = u(60) * ex * (1 + 0.25 * k)
            im.alpha_composite(r, (int(cxk - r.width / 2), int(h / 2 - r.height / 2 + oy)))
        G.glass(frame, self.cx, self.cy + u(24) * (1 - pos) + dy, w, h, self.th, mat=mat, content=im,
                content_alpha=min(1.0, mat * 1.5), spec_x=spec_pos(t, self.t_in), backdrop=backdrop)


class TileGrid:
    """A grid of separate glass tiles (icon + label), each springing in on its own word.
    items: [(icon_path, label)], pops: one film time per tile. fall_at: tiles drop away one after another."""

    def __init__(self, t_out, cx, cy, items, pops, th, cols=3, tile=(190, 178), gap=22, fall_at=None, layer="over"):
        self.t_out, self.cx, self.cy, self.th, self.layer = t_out, u(cx), u(cy), th, layer
        self.pops, self.fall_at, self.cols = pops, fall_at, cols
        self.tw, self.th_, self.gap = u(tile[0]), u(tile[1]), u(gap)
        rows = (len(items) + cols - 1) // cols
        self.cells = []
        f = G.font("SemiBold", u(30))
        for k, (icon, label) in enumerate(items):
            r, c = divmod(k, cols)
            n_in_row = min(cols, len(items) - r * cols)
            x = self.cx + (c - (n_in_row - 1) / 2) * (self.tw + self.gap)
            y = self.cy + (r - (rows - 1) / 2) * (self.th_ + self.gap)
            im = Image.new("RGBA", (int(self.tw), int(self.th_)), (0, 0, 0, 0))
            ic = load_icon(icon, self.th_ * 0.55)
            im.alpha_composite(ic, ((im.width - ic.width) // 2, int(u(16))))
            lw = G.measure(label, f)
            G.draw_text(ImageDraw.Draw(im), ((im.width - lw) / 2, im.height - u(56)), label, f, th["ink"] + (255,))
            self.cells.append((x, y, im))

    def alive(self, t):
        return self.pops[0] - 0.1 <= t < self.t_out

    def draw(self, frame, t, backdrop=None):
        for k, (x, y, im) in enumerate(self.cells):
            t_in = self.pops[k] - 0.08
            if not (t_in <= t < self.t_out):
                continue
            pos = G.spring(t - t_in, 0.5, 0.22)
            mat = G.ease_out((t - t_in) / 0.28)
            dy, s = 0.0, 0.8 + 0.2 * pos
            if self.fall_at is not None:
                tf = self.fall_at + 0.05 * k
                if t >= tf:
                    e = G.ease_in((t - tf) / max(0.05, self.t_out - tf))
                    dy, mat = u(220) * e, mat * (1 - e)
            else:
                e = G.ease_in((t - (self.t_out - 0.22)) / 0.22)
                mat, s = mat * (1 - e), s * (1 - 0.06 * e)
            w, h = im.width * s, im.height * s
            G.glass(frame, x, y + u(30) * (1 - pos) + dy, w, h, self.th, r=u(34) * s, mat=mat,
                    content=im.resize((max(1, int(w)), max(1, int(h))), Image.BILINEAR),
                    content_alpha=G.ease_out(mat * 1.4 - 0.25), spec_x=spec_pos(t, t_in), backdrop=backdrop)


# ---------------------------------------------------------------- animated content builders (f(t_local) -> RGBA)

def counter_card(th, to, label, start, dur=0.55, suffix="×", w=500, h=300, pad_left=84, frm=1):
    """Stat card whose number counts up from `frm` to `to` (ease-out) starting `start` s after the card lands."""
    def f(tl):
        n = int(round(frm + (to - frm) * G.ease_out((tl - start) / dur)))
        return stat_card(th, f"{max(frm, n)}{suffix}", label, w, h, pad_left)
    return f


def checklist_card(th, title, sub, rows, ticks, t_in, w=640, h=640):
    """Title + subtitle + rows (icon_path, label); each row's tick springs in at its film time in `ticks`.
    t_in: the card's life start (to convert film times to card time)."""
    W_, H_ = int(u(w)), int(u(h))
    ft, fs, fr = G.font("Bold", u(52)), G.font("Medium", u(30)), G.font("SemiBold", u(36))
    icons = []
    for p, _ in rows:
        icons.append(load_icon(p, u(64)))

    def f(tl):
        im = Image.new("RGBA", (W_ * 2, H_ * 2), (0, 0, 0, 0))
        dr = ImageDraw.Draw(im)
        S = 2
        G.draw_text(dr, (u(44) * S, u(36) * S), title, G.font("Bold", u(52) * S), th["ink"] + (255,), tracking=-0.025)
        G.draw_text(dr, (u(46) * S, u(104) * S), sub, G.font("Medium", u(30) * S), th["sub"] + (255,))
        y0 = u(170)
        for k, ((_, label), ic) in enumerate(zip(rows, icons)):
            y = y0 + k * u(92)
            dr.rounded_rectangle([u(36) * S, (y - 6) * S, (W_ - u(36)) * S, (y + u(78)) * S], radius=u(24) * S,
                                 fill=(255, 255, 255, 70))
            big = ic.resize((ic.width * S, ic.height * S), Image.LANCZOS)
            im.alpha_composite(big, (int(u(52) * S), int((y + u(7)) * S)))
            G.draw_text(dr, (u(136) * S, (y + u(16)) * S), label, G.font("SemiBold", u(36) * S), th["ink"] + (255,))
            a = tl - (ticks[k] - t_in)
            rcx, rcy, rr = (W_ - u(84)) * S, (y + u(39)) * S, u(24) * S
            dr.ellipse([rcx - rr, rcy - rr, rcx + rr, rcy + rr], outline=th["sub"] + (140,), width=int(u(3) * S))
            if a >= -0.03:
                p = min(1.08, G.spring(a + 0.03, 0.36, 0.3))
                cx, cy, r = (W_ - u(84)) * S, (y + u(39)) * S, u(24) * S * p
                dr.ellipse([cx - r, cy - r, cx + r, cy + r], fill=th["accent"] + (255,))
                if p > 0.35:
                    k2 = min(1, (p - 0.35) / 0.6)
                    pts = [(cx - r * 0.45, cy + r * 0.02), (cx - r * 0.1, cy + r * 0.38), (cx + r * 0.5, cy - r * 0.34)]
                    if k2 < 0.5:
                        e = (pts[0][0] + (pts[1][0] - pts[0][0]) * k2 * 2, pts[0][1] + (pts[1][1] - pts[0][1]) * k2 * 2)
                        dr.line([pts[0], e], fill=th["accent_ink"] + (255,), width=int(u(5) * S))
                    else:
                        e = (pts[1][0] + (pts[2][0] - pts[1][0]) * (k2 - 0.5) * 2, pts[1][1] + (pts[2][1] - pts[1][1]) * (k2 - 0.5) * 2)
                        dr.line([pts[0], pts[1], e], fill=th["accent_ink"] + (255,), width=int(u(5) * S), joint="curve")
        return im.resize((W_, H_), Image.LANCZOS)
    return f


def chart_card(th, title, start, w=700, h=460, dur=0.6):
    """'Falling behind' chart: a soft rising reference line and an ink line that drops, drawn on over `dur`
    seconds starting `start` s after the card lands. Title is the speaker's words."""
    W_, H_ = int(u(w)), int(u(h))

    def f(tl):
        S = 2
        im = Image.new("RGBA", (W_ * S, H_ * S), (0, 0, 0, 0))
        dr = ImageDraw.Draw(im)
        G.draw_text(dr, (u(44) * S, u(30) * S), title, G.font("Bold", u(56) * S), th["ink"] + (255,), tracking=-0.025)
        x0, x1, y0, y1 = u(50), W_ - u(50), u(150), H_ - u(50)
        for k in range(4):
            yy = y0 + (y1 - y0) * k / 3
            dr.line([(x0 * S, yy * S), (x1 * S, yy * S)], fill=th["sub"] + (50,), width=S)
        p = G.ease_in_out((tl - start) / dur)
        n = 48
        up = [(x0 + (x1 - x0) * i / n, y1 - (y1 - y0) * (0.15 + 0.8 * (i / n) ** 1.6)) for i in range(n + 1)]
        dn = [(x0 + (x1 - x0) * i / n, y1 - (y1 - y0) * (0.35 + 0.25 * math.sin(i / n * 2.2) - 0.55 * (i / n) ** 2.2)) for i in range(n + 1)]
        m = max(2, int(n * p) + 1)
        dr.line([(x * S, y * S) for x, y in up[:m]], fill=th["sub"] + (150,), width=int(u(7) * S), joint="curve")
        dr.line([(x * S, y * S) for x, y in dn[:m]], fill=th["ink"] + (255,), width=int(u(10) * S), joint="curve")
        ex, ey = dn[m - 1]
        r = u(11) * S
        dr.ellipse([ex * S - r, ey * S - r, ex * S + r, ey * S + r], fill=th["ink"] + (255,))
        return im.resize((W_, H_), Image.LANCZOS)
    return f


def button_pill(th, text, h=120, pad=48, arrow="→"):
    """An ink 'button' inside a glass pill, e.g. "Let's hop into it  →" (arrow="" for none, "✓" for done)."""
    h, pad = int(u(h)), int(u(pad))
    f = G.font("SemiBold", u(50))
    text = text + ("  " + arrow if arrow else "")
    tw = G.measure(text, f)
    w = int(tw + 2 * pad + u(24))
    S = 2
    im = Image.new("RGBA", (w * S, h * S), (0, 0, 0, 0))
    dr = ImageDraw.Draw(im)
    dr.rounded_rectangle([u(12) * S, u(12) * S, (w - u(12)) * S, (h - u(12)) * S], radius=(h - u(24)) * S / 2,
                         fill=th["accent"] + (255,))
    G.draw_text(dr, ((w - tw) / 2 * S, (h / 2 - u(32)) * S), text, G.font("SemiBold", u(50) * S),
                th["accent_ink"] + (255,))
    return im.resize((w, h), Image.LANCZOS)


# ---------------------------------------------------------------- the stage: pull-outs and full takeovers

class Stage:
    """Where the presenter's footage sits. Keyframe it with key(t, state):
         "full"        the untouched frame (default)
         "left"/"right" pull-out: the footage (only scaled and cropped, never altered) springs into a rounded
                       glass window on that side, over the moving backdrop; the other side is free for boards
         "off_left"/"off_right"  the window slides off that edge: a FULL takeover, backdrop only
    Moves are springs (0.6 s, small bounce); moves back to "full" don't overshoot and land exactly.
    backdrop: a video (looped) or an image (slow drift). focus: (x, y) in source px of the presenter's face,
    so pull-out crops keep him centred horizontally (use the 'face centre' from tools/facebox.py). In a 16:9 frame the
    900 px window at zoom 0.9 already spans the full height, so focus y only matters for a low-framed face.
    size: (W, H) of the source; pass size=(cut.W, cut.H)."""

    def __init__(self, backdrop, th, focus=(960, 400), win=(780, 900), margin=70, zoom=0.9, radius=44,
                 logo_path=None, backdrops=None, size=None):
        self.size = size or (int(round(G._H[0] * 16 / 9)), G._H[0])     # pass size=(cut.W, cut.H)
        self.th, self.focus, self.win, self.margin, self.zoom, self.radius = th, focus, win, margin, zoom, radius
        self.keys = [(-1e9, "full")]
        self.backdrop, self.backdrops = backdrop, backdrops or {}
        self.logo_path = logo_path
        self._cache = {}

    def key(self, t, state, backdrop=None):
        self.keys.append((t, state))
        self.keys.sort()
        if backdrop:
            self.backdrops[t] = backdrop
        return self

    # geometry for a state: (cx, cy, w, h, zoom, fx, fy, radius) in pixels
    def _geom(self, state, W, H):
        if state == "full":
            return (W / 2, H / 2, W, H, 1.0, W / 2, H / 2, 0.0)
        ww, wh = u(self.win[0]), u(self.win[1])
        m = u(self.margin)
        cy = H / 2 + u(-10)
        fx, fy = self.focus[0] * H / 1080, self.focus[1] * H / 1080
        fy = max(fy, wh / (2 * self.zoom))   # the crop can't start above the frame: focus y only matters when the face is low
        if state == "left":
            return (m + ww / 2, cy, ww, wh, self.zoom, fx, fy, u(self.radius))
        if state == "right":
            return (W - m - ww / 2, cy, ww, wh, self.zoom, fx, fy, u(self.radius))
        if state == "off_left":
            return (-ww / 2 - u(80), cy, ww, wh, self.zoom, fx, fy, u(self.radius))
        if state == "off_right":
            return (W + ww / 2 + u(80), cy, ww, wh, self.zoom, fx, fy, u(self.radius))
        raise ValueError(state)

    def _state(self, t, W, H):
        prev, cur = self.keys[0], self.keys[0]
        for k in self.keys:
            if k[0] <= t:
                prev, cur = cur, k
        a = self._geom(prev[1], W, H)
        b = self._geom(cur[1], W, H)
        if cur[1] == "full":
            p = min(1.0, 1.03 * G.spring(t - cur[0], 0.5, 0.0))
        else:
            p = G.spring(t - cur[0], 0.6, 0.12)
        return tuple(G.lerp(x, y, p) for x, y in zip(a, b)), (cur[1] == "full" and p >= 1.0)

    def active(self, t):
        return not self._state(t, *self.size)[1]

    def free_cx(self, t):
        """Centre x of the free side (where captions and boards belong) at time t."""
        W, H = self.size
        (cx, cy, w, h, z, fx, fy, r), _ = self._state(t, W, H)
        if w >= W * 0.99 or cx + w / 2 <= 0 or cx - w / 2 >= W:
            return W / 2
        left_free, right_free = max(0.0, cx - w / 2), max(0.0, W - (cx + w / 2))
        k = min(1.0, max(0.0, (W - w) / max(1.0, W - u(self.win[0]))))
        target = left_free / 2 if left_free > right_free else (cx + w / 2) + right_free / 2
        return G.lerp(W / 2, target, k)

    def _bd_frame(self, t, W, H, logo=False):
        path = self.backdrop
        for kt in sorted(self.backdrops):
            if kt <= t:
                path = self.backdrops[kt]
        if path not in self._cache:
            self._cache[path] = Backdrop(path, W, H, self.logo_path)
        return self._cache[path].frame(t, logo)

    def draw(self, frame, t):
        """Returns the composed frame (a new array when the stage is active, else the input)."""
        H, W = frame.shape[:2]
        (cx, cy, w, h, z, fx, fy, r), full = self._state(t, W, H)
        if full:
            return frame
        offscreen = cx + w / 2 < u(40) or cx - w / 2 > W - u(40)
        out = self._bd_frame(t, W, H, logo=offscreen).copy()
        if cx + w / 2 < 0 or cx - w / 2 > W:
            return out
        k = min(1.0, max(0.0, (W - w) / max(1.0, W - u(self.win[0]))))      # 0 at full, 1 in a window
        bez = u(16) * k
        if bez > 1:
            G.glass(out, cx, cy, w + 2 * bez, h + 2 * bez, self.th, r=r + bez, mat=k, spec_x=spec_pos(t, 0))
        # crop of the source around the focus point at zoom z, scaled to the window (no other change)
        cw, ch = w / z, h / z
        x0 = min(max(fx - cw / 2, 0), W - cw) if cw <= W else (W - cw) / 2
        y0 = min(max(fy - ch / 2, 0), H - ch) if ch <= H else (H - ch) / 2
        src = Image.fromarray(frame)
        win = src.resize((int(round(w)), int(round(h))), Image.LANCZOS, box=(x0, y0, x0 + cw, y0 + ch))
        ww, wh = win.size
        mask = Image.new("L", (ww * 2, wh * 2), 0)
        ImageDraw.Draw(mask).rounded_rectangle([0, 0, ww * 2 - 1, wh * 2 - 1], radius=r * 2, fill=255)
        mask = mask.resize((ww, wh), Image.LANCZOS)
        base = Image.fromarray(out)
        base.paste(win, (int(round(cx - ww / 2)), int(round(cy - wh / 2))), mask)
        return np.asarray(base).copy()


class Backdrop:
    """Full-frame backdrop for the stage: a looping video (frames decoded once to work/backdrop_<name>/ as JPEG)
    or a still image with a slow drift. A logo can sit in the bottom-right corner."""

    def __init__(self, path, W, H, logo_path=None):
        self.W, self.H, self.path = W, H, path
        self.logo = G.logo(logo_path, u(34)) if logo_path else None
        self.video = os.path.splitext(path)[1].lower() in (".mp4", ".mov", ".m4v", ".webm")
        if self.video:
            import media
            name = os.path.splitext(os.path.basename(path))[0]
            self.dir = os.path.join(media.KIT, "work", f"backdrop_{name}_{W}x{H}")
            if not os.path.exists(os.path.join(self.dir, "done")):
                os.makedirs(self.dir, exist_ok=True)
                subprocess.run(["ffmpeg", "-v", "error", "-y", "-i", path, "-vf",
                                f"scale={W}:{H}:force_original_aspect_ratio=increase,crop={W}:{H}",
                                "-q:v", "2", os.path.join(self.dir, "%05d.jpg")], check=True)
                open(os.path.join(self.dir, "done"), "w").write("ok")
            self.n = len([f for f in os.listdir(self.dir) if f.endswith(".jpg")])
            self.fps = media.probe(path)["fps"]
            self.fps = float(self.fps)
        else:
            im = Image.open(path).convert("RGB")
            k = max(W / im.width, H / im.height) * 1.08
            self.img = im.resize((int(im.width * k) + 2, int(im.height * k) + 2), Image.LANCZOS)

    def _logo(self, im):
        if self.logo:
            im = im.convert("RGBA")
            im.alpha_composite(self.logo, (int(self.W - u(60) - self.logo.width), int(self.H - u(56) - self.logo.height)))
            im = im.convert("RGB")
        return im

    def frame(self, t, logo=True):
        if self.video:
            i = int(t * self.fps)
            period = 2 * (self.n - 1)
            j = i % period
            j = j if j < self.n else period - j          # ping-pong: no seam even if the loop isn't perfect
            im = Image.open(os.path.join(self.dir, f"{j + 1:05d}.jpg")).convert("RGB")
        else:
            ox = (self.img.width - self.W) / 2 + math.sin(t * 0.25) * u(20)
            oy = (self.img.height - self.H) / 2 + math.cos(t * 0.2) * u(12)
            im = self.img.crop((int(ox), int(oy), int(ox) + self.W, int(oy) + self.H))
        return np.asarray(self._logo(im) if logo else im)


# ---------------------------------------------------------------- real footage inside glass

class ScreenClip:
    """Frames from a screen recording (or any video), mapped onto film time.
    segments: [(film_t0, film_t1, src_t0, src_t1)] - film time t in [t0, t1) shows the source at a linear map
    (src_t0 == src_t1 holds a still). width: decode width in px (decoded once into work/, then cached).
    crop: optional (x0, y0, x1, y1) in 0-1 fractions of the source, applied before scaling."""

    def __init__(self, path, segments, width=1400, fps=30.0, crop=None):
        import hashlib
        import media
        self.path, self.segments, self.width, self.fps, self.crop = path, segments, int(width), fps, crop
        key = hashlib.md5(repr((os.path.realpath(path), segments, width, fps, crop)).encode()).hexdigest()[:10]
        self.dir = os.path.join(media.KIT, "work", f"clip_{key}")
        self._last = (None, None)

    def _extract(self):
        if os.path.exists(os.path.join(self.dir, "done")):
            return
        os.makedirs(self.dir, exist_ok=True)
        cropf = ""
        if self.crop:
            x0, y0, x1, y1 = self.crop
            cropf = f"crop=iw*{x1 - x0}:ih*{y1 - y0}:iw*{x0}:ih*{y0},"
        for k, (t0, t1, s0, s1) in enumerate(self.segments):
            n = max(1, int(round((t1 - t0) * self.fps)))
            if s1 <= s0:
                subprocess.run(["ffmpeg", "-v", "error", "-y", "-ss", f"{s0:.3f}", "-i", self.path, "-frames:v", "1",
                                "-vf", f"{cropf}scale={self.width}:-2:flags=lanczos", os.path.join(self.dir, f"s{k}_00000.jpg")], check=True)
            else:
                subprocess.run(["ffmpeg", "-v", "error", "-y", "-ss", f"{s0:.3f}", "-t", f"{s1 - s0:.3f}", "-i", self.path,
                                "-vf", f"{cropf}fps={n / (s1 - s0):.6f},scale={self.width}:-2:flags=lanczos", "-q:v", "2",
                                "-start_number", "0", "-frames:v", str(n), os.path.join(self.dir, f"s{k}_%05d.jpg")], check=True)
        open(os.path.join(self.dir, "done"), "w").write("ok")

    def frame(self, t):
        """PIL RGB image at film time t (clamped to the first/last segment)."""
        self._extract()
        seg = None
        for k, (t0, t1, s0, s1) in enumerate(self.segments):
            if t0 <= t < t1:
                seg = k
                break
        if seg is None:
            seg = 0 if t < self.segments[0][0] else len(self.segments) - 1
        t0, t1, s0, s1 = self.segments[seg]
        i = 0 if s1 <= s0 else min(int((min(max(t, t0), t1) - t0) * self.fps), max(0, int(round((t1 - t0) * self.fps)) - 1))
        path = os.path.join(self.dir, f"s{seg}_{i:05d}.jpg")
        while not os.path.exists(path) and i > 0:
            i -= 1
            path = os.path.join(self.dir, f"s{seg}_{i:05d}.jpg")
        if self._last[0] == path:
            return self._last[1]
        im = Image.open(path).convert("RGB")
        self._last = (path, im)
        return im


def _H_scale():
    return G._H[0] / 1080.0


def screen_window(th, clip, w, h, t_in, title=None, bar=52, radius=26, title_size=28):
    """Glass app window that plays a ScreenClip: a thin bar (three glass dots + optional title) over the footage.
    The footage is fitted to fill the window body (cropped to its aspect). Returns f(t_local) for Card."""
    W_, H_ = int(u(w)), int(u(h))
    bar_h, rad = int(u(bar)), int(u(radius))
    ft = G.font("SemiBold", u(title_size))
    body = (int(u(14)), bar_h, W_ - int(u(14)), H_ - int(u(14)))
    bw, bh = body[2] - body[0], body[3] - body[1]
    mask = Image.new("L", (bw * 2, bh * 2), 0)
    ImageDraw.Draw(mask).rounded_rectangle([0, 0, bw * 2 - 1, bh * 2 - 1], radius=rad * 2, fill=255)
    mask = mask.resize((bw, bh), Image.LANCZOS)

    def f(tl):
        im = Image.new("RGBA", (W_, H_), (0, 0, 0, 0))
        dr = ImageDraw.Draw(im)
        for k in range(3):
            cx, cy, r = u(30) + k * u(24), bar_h / 2 + u(1), u(7)
            dr.ellipse([cx - r, cy - r, cx + r, cy + r], fill=th["sub"] + (110,))
        if title:
            tw = G.measure(title, ft)
            G.draw_text(dr, ((W_ - tw) / 2, bar_h / 2 - title_size * 0.62 * _H_scale()), title, ft, th["ink"] + (235,))
        fr = clip.frame(t_in + tl)
        k = max(bw / fr.width, bh / fr.height)
        fr2 = fr.resize((max(bw, int(fr.width * k + 0.5)), max(bh, int(fr.height * k + 0.5))), Image.LANCZOS)
        ox, oy = (fr2.width - bw) // 2, 0
        fr2 = fr2.crop((ox, oy, ox + bw, oy + bh))
        im.paste(fr2, (body[0], body[1]), mask)
        return im
    f.body = body
    f.size = (W_, H_)
    return f


class Cursor:
    """A pointer with a glass name tag ("Grok Bot", "You"). keys: [(t, x, y)] in 1080p px (film-space);
    it glides between keys (ease in-out). clicks: times of a click (press dip + ripple ring).
    t_in/t_out: when it is on screen (pops in with a spring)."""

    def __init__(self, name, keys, th, t_in, t_out, clicks=(), ink=None, tag_fill=None, trail=False, badges=False):
        self.trail, self.badges = trail, badges
        self.name, self.keys, self.th, self.t_in, self.t_out = name, sorted(keys), th, t_in, t_out
        self.clicks, self.ink = list(clicks), ink or th["ink"]
        self.tag_fill = tag_fill
        S = 3
        sz = int(u(40))
        arrow = Image.new("RGBA", (sz * S, int(sz * 1.3) * S), (0, 0, 0, 0))
        pts = [(0, 0), (0, 0.92), (0.24, 0.70), (0.42, 1.08), (0.56, 1.02), (0.38, 0.64), (0.70, 0.64)]
        P_ = [(x * sz * S * 0.95 + 3 * S, y * sz * S * 0.95 + 3 * S) for x, y in pts]
        d = ImageDraw.Draw(arrow)
        d.polygon(P_, fill=(255, 255, 255, 255))
        inner = [(x * sz * S * 0.78 + 7 * S, y * sz * S * 0.78 + 9 * S) for x, y in pts]
        d.polygon(inner, fill=self.ink + (255,))
        self.arrow = arrow.resize((sz, int(sz * 1.3)), Image.LANCZOS)
        sh = self.arrow.split()[3].filter(ImageFilter.GaussianBlur(u(3)))
        self.shadow = Image.merge("RGBA", [Image.new("L", self.arrow.size, 0)] * 3 + [sh.point(lambda v: v * 0.35)])
        f = G.font("SemiBold", u(26))
        tw = G.measure(name, f)
        self.tag = Image.new("RGBA", (int(tw + u(36)), int(u(44))), (0, 0, 0, 0))
        G.draw_text(ImageDraw.Draw(self.tag), (u(18), u(4)), name, f, th["ink"] + (255,))

    def pos(self, t):
        ks = self.keys
        if t <= ks[0][0]:
            return ks[0][1:]
        for (a, b) in zip(ks, ks[1:]):
            if a[0] <= t < b[0]:
                k = G.ease_in_out((t - a[0]) / max(1e-3, b[0] - a[0]))
                return (G.lerp(a[1], b[1], k), G.lerp(a[2], b[2], k))
        return ks[-1][1:]

    def draw(self, frame, t, backdrop=None):
        if not (self.t_in <= t < self.t_out):
            return
        x, y = (u(v) for v in self.pos(t))
        pop = min(1.06, G.spring(t - self.t_in, 0.4, 0.25))
        out = G.ease_in((t - (self.t_out - 0.2)) / 0.2)
        press = 1.0
        im = Image.fromarray(frame).convert("RGBA")
        if self.trail:
            S = 2
            lay = Image.new("RGBA", (im.width * S // 2, im.height * S // 2), (0, 0, 0, 0))
            t0 = max(self.t_in, t - 0.45)                 # a short comet tail, not the whole path
            n = int((t - t0) / 0.015) + 1
            pts = [tuple(u(v) * S / 2 for v in self.pos(t0 + k * 0.015)) for k in range(n)]
            dl = ImageDraw.Draw(lay)
            for k in range(1, len(pts)):
                a = k / len(pts)
                dl.line([pts[k - 1], pts[k]], fill=(255, 255, 255, int(170 * a)), width=max(1, int(u(9) * a)))
                dl.line([pts[k - 1], pts[k]], fill=self.ink + (int(160 * a),), width=max(1, int(u(4) * a)))
            im.alpha_composite(lay.resize(im.size, Image.LANCZOS) if S != 2 else lay)
        if self.badges:
            fb = G.font("Bold", u(26))
            for k, c in enumerate(self.clicks):
                if t >= c:
                    bx, by = (u(v) for v in self.pos(c))
                    p = min(1.08, G.spring(t - c, 0.35, 0.3))
                    r = u(22) * p
                    bd = ImageDraw.Draw(im)
                    bd.ellipse([bx - r - u(30), by - r - u(30), bx + r - u(30), by + r - u(30)], fill=self.ink + (255,),
                               outline=(255, 255, 255, 255), width=int(u(3)))
                    if p > 0.6:
                        lab = str(k + 1)
                        tw = G.measure(lab, fb)
                        bd.text((bx - u(30) - tw / 2, by - u(30) - u(17)), lab, font=fb, fill=(255, 255, 255, 255))
        for c in self.clicks:
            a = t - c
            if 0 <= a < 0.6:
                r = u(14) + u(70) * G.ease_out(a / 0.6)
                al = int(200 * (1 - a / 0.6))
                ring = Image.new("RGBA", im.size, (0, 0, 0, 0))
                ImageDraw.Draw(ring).ellipse([x - r, y - r, x + r, y + r], outline=(255, 255, 255, al), width=int(u(4)))
                im.alpha_composite(ring)
            if 0 <= a < 0.18:
                press = 1 - 0.18 * math.sin(a / 0.18 * math.pi)
        sc = max(0.01, pop * press * (1 - out))
        ar = self.arrow.resize((max(1, int(self.arrow.width * sc)), max(1, int(self.arrow.height * sc))), Image.LANCZOS)
        shd = self.shadow.resize(ar.size, Image.LANCZOS)
        im.alpha_composite(shd, (int(x + u(3)), int(y + u(6))))
        im.alpha_composite(ar, (int(x), int(y)))
        frame[:] = np.asarray(im.convert("RGB"))
        if sc > 0.3:
            tg = self.tag
            G.glass(frame, x + u(36) + tg.width / 2 * sc, y + u(58), tg.width * sc, tg.height * sc, self.th,
                    mat=min(1.0, sc), content=tg.resize((max(1, int(tg.width * sc)), max(1, int(tg.height * sc)))),
                    shadow=True, spec_x=spec_pos(t, self.t_in), backdrop=backdrop)


class Connector:
    """A soft curved line from a to b (1080p px) that draws on from t_in, with a bead of light travelling a->b
    on a loop (data flowing). Ends at t_out (retracts)."""

    def __init__(self, a, b, t_in, t_out, th, bend=0.18, period=1.1, beads=True, dots=False, draw_dur=0.45, world=False):
        self.a, self.b, self.t_in, self.t_out, self.th, self.bend, self.period = a, b, t_in, t_out, th, bend, period
        self.beads, self.dots, self.draw_dur, self.world = beads, dots, draw_dur, world

    def _pts(self, n=64):
        (x0, y0), (x1, y1) = (tuple(u(v) for v in self.a), tuple(u(v) for v in self.b))
        if self.world:
            x0, y0, _ = cam_xy(x0, y0)
            x1, y1, _ = cam_xy(x1, y1)
        mx, my = (x0 + x1) / 2, (y0 + y1) / 2
        nx, ny = -(y1 - y0), (x1 - x0)
        cx, cy = mx + nx * self.bend, my + ny * self.bend
        return [((1 - s) ** 2 * x0 + 2 * (1 - s) * s * cx + s * s * x1, (1 - s) ** 2 * y0 + 2 * (1 - s) * s * cy + s * s * y1)
                for s in (i / n for i in range(n + 1))]

    def draw(self, frame, t, backdrop=None):
        if not (self.t_in <= t < self.t_out):
            return
        p = G.ease_in_out((t - self.t_in) / self.draw_dur)
        r = G.ease_in((t - (self.t_out - 0.25)) / 0.25)
        pts = self._pts()
        a, b = int(len(pts) * r), max(2, int(len(pts) * p))
        if b - a < 2:
            return
        S = 2
        H, W = frame.shape[:2]
        x0 = int(max(0, min(x for x, _ in pts) - u(30)))
        y0 = int(max(0, min(y for _, y in pts) - u(30)))
        x1 = int(min(W, max(x for x, _ in pts) + u(30)))
        y1 = int(min(H, max(y for _, y in pts) + u(30)))
        if x1 <= x0 or y1 <= y0:
            return
        lay = Image.new("RGBA", ((x1 - x0) * S, (y1 - y0) * S), (0, 0, 0, 0))
        d = ImageDraw.Draw(lay)
        seg = [((x - x0) * S, (y - y0) * S) for x, y in pts[a:b]]
        d.line(seg, fill=(255, 255, 255, 240), width=int(u(12) * S), joint="curve")
        d.line(seg, fill=self.th["ink"] + (120,), width=int(u(4) * S), joint="curve")
        if self.dots:
            for (ex, ey) in ([pts[a]] + ([pts[b - 1]] if p >= 1 else [])):
                rr = u(10) * S
                d.ellipse([(ex - x0) * S - rr, (ey - y0) * S - rr, (ex - x0) * S + rr, (ey - y0) * S + rr],
                          fill=self.th["ink"] + (255,), outline=(255, 255, 255, 255), width=int(u(3) * S))
        if p >= 1 and r == 0 and self.beads:
            q = ((t - self.t_in - self.draw_dur) / self.period) % 1.0
            for k in range(3):
                qq = q - k * 0.05
                if 0 <= qq <= 1:
                    bx, by = pts[int(qq * (len(pts) - 1))]
                    rr = u(9 - k * 2) * S
                    d.ellipse([(bx - x0) * S - rr * 1.6, (by - y0) * S - rr * 1.6, (bx - x0) * S + rr * 1.6, (by - y0) * S + rr * 1.6],
                              fill=(255, 255, 255, 200 - k * 60))
                    d.ellipse([(bx - x0) * S - rr * 0.7, (by - y0) * S - rr * 0.7, (bx - x0) * S + rr * 0.7, (by - y0) * S + rr * 0.7],
                              fill=self.th["ink"] + (230 - k * 70,))
        lay = lay.resize((x1 - x0, y1 - y0), Image.LANCZOS)
        base = Image.fromarray(frame[y0:y1, x0:x1]).convert("RGBA")
        base.alpha_composite(lay)
        frame[y0:y1, x0:x1] = np.asarray(base.convert("RGB"))


class Segmented:
    """Apple-style segmented control: a glass capsule of labels with a glass lens 'thumb' that springs from
    segment to segment. The thumb is real glass drawn over the labels, so it refracts and magnifies them.
    picks: [(t, index)] - the thumb moves to that segment at time t."""

    def __init__(self, life, cx, cy, labels, picks, th, seg_w=320, h=108):
        self.life, self.cx, self.cy, self.labels, self.picks, self.th = life, u(cx), u(cy), labels, sorted(picks), th
        self.seg_w, self.h = u(seg_w), u(h)
        self.w = self.seg_w * len(labels) + u(16)
        self.f = G.font("SemiBold", u(36))

    def _thumb_x(self, t):
        x = self.picks[0][1]
        for (pt, idx), (pt2, idx2) in zip(self.picks, self.picks[1:]):
            if t >= pt2:
                x = idx2
        k_from, k_to, tt = self.picks[0][1], self.picks[0][1], self.picks[0][0]
        for i in range(1, len(self.picks)):
            if t >= self.picks[i][0]:
                k_from, k_to, tt = self.picks[i - 1][1], self.picks[i][1], self.picks[i][0]
        k = G.spring(t - tt, 0.5, 0.22) if k_from != k_to else 1.0
        return G.lerp(k_from, k_to, k)

    def draw(self, frame, t, backdrop=None):
        st = self.life.state(t)
        if not st:
            return
        pos, mat, out = st
        s = (0.88 + 0.12 * pos) * (1 - 0.06 * out)
        w, h = self.w * s, self.h * s
        xi = self._thumb_x(t)
        S = 2
        im = Image.new("RGBA", (int(w * S), int(h * S)), (0, 0, 0, 0))
        dr = ImageDraw.Draw(im)
        fs = G.font("SemiBold", u(40) * s * S)
        for i, lab in enumerate(self.labels):
            near = max(0.0, 1 - abs(xi - i))
            col = tuple(int(G.lerp(a, b, near)) for a, b in zip(self.th["sub"], self.th["ink"]))
            tw = G.measure(lab, fs)
            cx = (u(8) + self.seg_w * (i + 0.5)) * s * S
            G.draw_text(dr, (cx - tw / 2, h * S / 2 - u(29) * s * S), lab, fs, col + (255,))
        im = im.resize((int(w), int(h)), Image.LANCZOS)
        G.glass(frame, self.cx, self.cy, w, h, self.th, mat=mat, content=im, spec_x=spec_pos(t, self.life.t_in),
                backdrop=backdrop)
        # the lens: a smaller, clearer glass capsule over the selected label (refracts the label under it)
        tx = self.cx - w / 2 + (u(8) + self.seg_w * (xi + 0.5)) * s
        moving = abs(xi - round(xi)) > 0.02
        grow = 1.0 + (0.10 if moving else 0.0)
        lens_th = dict(self.th, tint_a=0.5, blur=1.5, sat=1.05, bright=1.06, shadow=0.32, rim=1.0)
        lw, lh = (self.seg_w - u(10)) * s * grow, (self.h - u(16)) * s * grow
        lab = self.labels[int(round(min(max(xi, 0), len(self.labels) - 1)))]
        lim = Image.new("RGBA", (int(lw * 2), int(lh * 2)), (0, 0, 0, 0))
        lf = G.font("SemiBold", u(40) * s * 2 * (1.04 + 0.04 * (grow - 1) * 10))
        ltw = G.measure(lab, lf)
        G.draw_text(ImageDraw.Draw(lim), ((lim.width - ltw) / 2, lim.height / 2 - u(30) * s * 2), lab, lf, self.th["ink"] + (255,))
        lim = lim.resize((int(lw), int(lh)), Image.LANCZOS)
        G.glass(frame, tx, self.cy, lw, lh, lens_th, mat=mat, lens=2.4, spec_x=0.35, backdrop=frame.copy(), content=lim)


def tracker_content(th, items, fills, t_in, w=760, h=84):
    """Row of step pills (e.g. "Own computer" / "Own desktop"): outlined until its fill time, then filled ink
    with a tick. Returns f(t_local)."""
    W_, H_ = int(u(w)), int(u(h))
    f = G.font("SemiBold", u(30))

    def fn(tl):
        S = 2
        im = Image.new("RGBA", (W_ * S, H_ * S), (0, 0, 0, 0))
        dr = ImageDraw.Draw(im)
        n = len(items)
        gw = (W_ - u(24)) / n
        fs = G.font("SemiBold", u(30) * S)
        for i, lab in enumerate(items):
            x0, x1 = (u(12) + i * gw + u(6)) * S, (u(12) + (i + 1) * gw - u(6)) * S
            y0, y1 = u(12) * S, (H_ - u(12)) * S
            a = tl - (fills[i] - t_in)
            k = min(1.0, max(0.0, G.spring(a, 0.35, 0.2))) if a >= 0 else 0.0
            dr.rounded_rectangle([x0, y0, x1, y1], radius=(y1 - y0) / 2, outline=th["sub"] + (150,), width=int(u(2) * S))
            if k > 0:
                cx, cy = (x0 + x1) / 2, (y0 + y1) / 2
                hw, hh = (x1 - x0) / 2 * k, (y1 - y0) / 2
                dr.rounded_rectangle([cx - hw, cy - hh, cx + hw, cy + hh], radius=hh, fill=th["accent"] + (255,))
            col = th["accent_ink"] if k > 0.6 else th["ink"]
            label = ("✓ " if k > 0.6 else "") + lab
            tw = G.measure(label, fs)
            G.draw_text(dr, ((x0 + x1) / 2 - tw / 2, (y0 + y1) / 2 - u(21) * S), label, fs, col + (255,))
        return im.resize((W_, H_), Image.LANCZOS)
    return fn


def icon_tile(th, icon_path, label, w=230, h=230, icon=130):
    """Square glass tile: a 3D icon over a label."""
    W_, H_ = int(u(w)), int(u(h))
    im = Image.new("RGBA", (W_, H_), (0, 0, 0, 0))
    ic = load_icon(icon_path, u(icon))
    im.alpha_composite(ic, ((W_ - ic.width) // 2, int(u(22))))
    f = G.font("SemiBold", u(32))
    tw = G.measure(label, f)
    G.draw_text(ImageDraw.Draw(im), ((W_ - tw) / 2, H_ - u(62)), label, f, th["ink"] + (255,))
    return im


def mode_card(th, mode, name, icon_path, w=400, h=430, locked=False):
    """Series card: a small mode chip (EASY MODE), a 3D icon and the tool name."""
    W_, H_ = int(u(w)), int(u(h))
    S = 2
    im = Image.new("RGBA", (W_ * S, H_ * S), (0, 0, 0, 0))
    dr = ImageDraw.Draw(im)
    fc = G.font("Bold", u(24) * S)
    cw = G.measure(mode.upper(), fc, 0.06)
    dr.rounded_rectangle([u(36) * S, u(34) * S, (u(36) + cw + u(32)) * S, u(78) * S], radius=u(22) * S,
                         fill=th["accent"] + (255,))
    G.draw_text(dr, ((u(52)) * S, u(41) * S), mode.upper(), fc, th["accent_ink"] + (255,), tracking=0.06)
    ic = load_icon(icon_path, u(190))
    if locked:
        ic = ic.copy()
        ic.putalpha(ic.getchannel("A").point(lambda v: int(v * 0.45)))
    big = ic.resize((ic.width * S, ic.height * S), Image.LANCZOS)
    im.alpha_composite(big, (int((W_ * S - big.width) / 2), int(u(104) * S)))
    fn = G.font("Bold", u(52) * S)
    tw = G.measure(name, fn, -0.02)
    G.draw_text(dr, ((W_ * S - tw) / 2, (H_ - u(96)) * S), name, fn, (th["sub"] if locked else th["ink"]) + (255,), tracking=-0.02)
    return im.resize((W_, H_), Image.LANCZOS)


def vs_orb(th, d=150):
    D = int(u(d))
    im = Image.new("RGBA", (D, D), (0, 0, 0, 0))
    f = G.font("Bold", u(58))
    tw = G.measure("vs", f)
    G.draw_text(ImageDraw.Draw(im), ((D - tw) / 2, D / 2 - u(40)), "vs", f, th["ink"] + (255,))
    return im


class Sprite:
    """A free-floating 3D object (no glass panel): springs in from 0.6 scale while rising, bobs gently, and
    casts a soft contact shadow. height in 1080p px."""

    def __init__(self, life, cx, cy, image_path, height, bob=5, shadow=True):
        self.life, self.cx, self.cy, self.h, self.bob, self.shadow = life, u(cx), u(cy), u(height), u(bob), shadow
        self.img = load_icon(image_path, 2000)
        k = self.h / self.img.height
        self.img = self.img.resize((int(self.img.width * k), int(self.h)), Image.LANCZOS)

    def draw(self, frame, t, backdrop=None):
        st = self.life.state(t)
        if not st:
            return
        pos, mat, out = st
        s = max(0.01, (0.6 + 0.4 * pos) * (1 - 0.1 * out))
        y = self.cy + u(40) * (1 - pos) + u(20) * out + self.bob * math.sin((t - self.life.t_in) * 2.1)
        cx = self.cx
        if getattr(self, "world", False):
            cx, y, z = cam_xy(self.cx, y)
            s *= z
        if s * self.img.height > u(4000):
            return
        im = self.img.resize((max(1, int(self.img.width * s)), max(1, int(self.img.height * s))), Image.LANCZOS)
        a = min(1.0, mat * 1.2)
        if a < 1:
            im.putalpha(im.getchannel("A").point(lambda v: int(v * a)))
        base = Image.fromarray(frame).convert("RGBA")
        if self.shadow:
            sw, sh = im.width * 0.7, u(26) * s
            sd = Image.new("RGBA", base.size, (0, 0, 0, 0))
            ImageDraw.Draw(sd).ellipse([cx - sw / 2, y + im.height / 2 - sh / 2 + u(18), cx + sw / 2,
                                        y + im.height / 2 + sh / 2 + u(18)], fill=(30, 36, 60, int(60 * a)))
            base.alpha_composite(sd.filter(ImageFilter.GaussianBlur(u(14))))
        base.alpha_composite(im, (int(cx - im.width / 2), int(y - im.height / 2)))
        frame[:] = np.asarray(base.convert("RGB"))


# ---------------------------------------------------------------- world devices (diagram space)

def dot_grid(frame, step=44, alpha=26, r=2.2):
    """Faint dot grid that moves with the camera, so a pan reads as travel across one canvas (draw it right
    after stage.draw, before the board)."""
    H, W = frame.shape[:2]
    stp = u(step) * CAM["z"]
    if stp < u(10):
        return
    ox, oy, _ = cam_xy(0.0, 0.0)
    im = Image.new("RGBA", (W, H), (0, 0, 0, 0))
    d = ImageDraw.Draw(im)
    rr = max(1.0, u(r) * min(2.0, CAM["z"]))
    x0 = ox % stp
    y0 = oy % stp
    ys = np.arange(y0, H, stp)
    xs = np.arange(x0, W, stp)
    for y in ys:
        for x in xs:
            d.ellipse([x - rr, y - rr, x + rr, y + rr], fill=(40, 50, 90, alpha))
    base = Image.fromarray(frame).convert("RGBA")
    base.alpha_composite(im)
    frame[:] = np.asarray(base.convert("RGB"))


class Node:
    """A diagram node: a round glass lens holding a picture (a footage crop, a live crop of the presenter's
    face, or an icon), with a small-caps label under it. image: f(t) -> PIL image (any size; cover-fitted).
    pulses: times of a ripple ring (a ping when it's named)."""

    def __init__(self, life, cx, cy, radius, image, label, th, pulses=(), world=True):
        self.life, self.cx, self.cy, self.r, self.image, self.label, self.th = life, u(cx), u(cy), u(radius), image, label, th
        self.pulses, self.world = pulses, world
        self.moves = []

    def move(self, t, cx=None, cy=None, dur=0.6, bounce=0.12):
        self.moves.append((t, None if cx is None else u(cx), None if cy is None else u(cy), dur, bounce))
        self.moves.sort(key=lambda m: m[0])
        return self

    def draw(self, frame, t, backdrop=None):
        st = self.life.state(t)
        if not st:
            return
        pos, mat, out = st
        cx, cy = self.cx, self.cy
        for (mt, mx, my, d, b) in self.moves:
            if t >= mt:
                k = G.spring(t - mt, d, b)
                cx = cx if mx is None else G.lerp(cx, mx, k)
                cy = cy if my is None else G.lerp(cy, my, k)
        s = (0.7 + 0.3 * pos) * (1 - 0.08 * out)
        z = 1.0
        if self.world:
            cx, cy, z = cam_xy(cx, cy)
        R = self.r * s * z
        if R < 2:
            return
        D = int(2 * R)
        pic = self.image(t).convert("RGB")
        k = max(D / pic.width, D / pic.height)
        pic = pic.resize((max(D, int(pic.width * k + 1)), max(D, int(pic.height * k + 1))), Image.LANCZOS)
        ox, oy = (pic.width - D) // 2, (pic.height - D) // 2
        pic = pic.crop((ox, oy, ox + D, oy + D))
        inner = int(D * 0.86)
        pic = pic.resize((inner, inner), Image.LANCZOS)
        m = Image.new("L", (inner * 2, inner * 2), 0)
        ImageDraw.Draw(m).ellipse([0, 0, inner * 2 - 1, inner * 2 - 1], fill=255)
        m = m.resize((inner, inner), Image.LANCZOS)
        content = Image.new("RGBA", (D, D), (0, 0, 0, 0))
        content.paste(pic, ((D - inner) // 2, (D - inner) // 2), m)
        G.glass(frame, cx, cy, D, D, self.th, r=R, mat=mat, content=content, spec_x=spec_pos(t, self.life.t_in))
        im = Image.fromarray(frame).convert("RGBA")
        d = ImageDraw.Draw(im)
        for p0 in self.pulses:
            a = t - p0
            if 0 <= a < 0.8:
                rr = R + u(70) * z * G.ease_out(a / 0.8)
                d.ellipse([cx - rr, cy - rr, cx + rr, cy + rr], outline=self.th["ink"] + (int(160 * (1 - a / 0.8)),),
                          width=max(1, int(u(3) * z)))
        if self.label and mat > 0.2:
            f = G.font("Bold", u(26) * z * s)
            lab = self.label.upper()
            tw = G.measure(lab, f, 0.12)
            G.draw_text(d, (cx - tw / 2, cy + R + u(16) * z), lab, f, self.th["ink"] + (int(255 * mat),), tracking=0.12)
        frame[:] = np.asarray(im.convert("RGB"))


def clip_image(clip, crop=None):
    """Node image from a ScreenClip, optionally cropped (0-1 box)."""
    def f(t):
        im = clip.frame(t)
        if crop:
            W_, H_ = im.size
            im = im.crop((int(crop[0] * W_), int(crop[1] * H_), int(crop[2] * W_), int(crop[3] * H_)))
        return im
    return f


LIVE = {"frame": None}     # the film sets LIVE["frame"] = source frame each render_frame call


def live_face(box):
    """Node image: a live crop of the presenter's own footage (box in source px). Only cropped, never altered."""
    def f(t):
        fr = LIVE["frame"]
        if fr is None:
            return Image.new("RGB", (8, 8), (200, 200, 210))
        return Image.fromarray(fr).crop(box)
    return f


def icon_image(path):
    ic = load_icon(path, 400)
    bg = Image.new("RGB", (ic.width + 160, ic.height + 160), (236, 238, 246))
    bg.paste(ic, (80, 80), ic)
    return lambda t: bg


class Track:
    """Difficulty track: a glass capsule rail with notches and labels; an ink fill and a glass knob (a lens)
    spring from notch to notch. picks: [(t, index)]. names: small names under the labels (optional)."""

    def __init__(self, life, cx, cy, labels, picks, th, width=1300, names=None, world=True):
        self.life, self.cx, self.cy, self.labels, self.picks, self.th = life, u(cx), u(cy), labels, sorted(picks), th
        self.w, self.names, self.world = u(width), names, world

    def _k(self, t):
        a, b, tt = self.picks[0][1], self.picks[0][1], self.picks[0][0]
        for i in range(1, len(self.picks)):
            if t >= self.picks[i][0]:
                a, b, tt = self.picks[i - 1][1], self.picks[i][1], self.picks[i][0]
        return G.lerp(a, b, G.spring(t - tt, 0.6, 0.18) if a != b else 1.0)

    def notch_x(self, i):
        n = len(self.labels)
        return self.cx - self.w / 2 + u(70) + (self.w - u(140)) * i / (n - 1)

    def draw(self, frame, t, backdrop=None):
        st = self.life.state(t)
        if not st:
            return
        pos, mat, out = st
        s = (0.9 + 0.1 * pos)
        cx, cy, z = cam_xy(self.cx, self.cy) if self.world else (self.cx, self.cy, 1.0)
        s *= z
        w, h = self.w * s, u(64) * s
        k = self._k(t)
        S = 2
        im = Image.new("RGBA", (int(w * S), int(h * S)), (0, 0, 0, 0))
        d = ImageDraw.Draw(im)
        n = len(self.labels)
        nx = lambda i: (u(70) + (self.w - u(140)) * i / (n - 1)) * s * S
        fill_to = nx(0) + (nx(n - 1) - nx(0)) * k / (n - 1)
        d.rounded_rectangle([u(24) * s * S, h * S / 2 - u(10) * s * S, fill_to, h * S / 2 + u(10) * s * S],
                            radius=u(10) * s * S, fill=self.th["accent"] + (255,))
        for i in range(n):
            r = u(9) * s * S
            d.ellipse([nx(i) - r, h * S / 2 - r, nx(i) + r, h * S / 2 + r], fill=(255, 255, 255, 255),
                      outline=self.th["ink"] + (200,), width=int(u(3) * s * S))
        im = im.resize((int(w), int(h)), Image.LANCZOS)
        G.glass(frame, cx, cy, w, h, self.th, mat=mat, content=im, spec_x=spec_pos(t, self.life.t_in))
        # labels under the rail
        lay = Image.fromarray(frame).convert("RGBA")
        d = ImageDraw.Draw(lay)
        for i, lab in enumerate(self.labels):
            x = cx - w / 2 + nx(i) / S
            near = max(0.0, 1 - abs(k - i))
            f = G.font("Bold", u(40) * s * (1 + 0.25 * near))
            col = tuple(int(G.lerp(a, b, near)) for a, b in zip(self.th["sub"], self.th["ink"]))
            tw = G.measure(lab, f, -0.01)
            G.draw_text(d, (x - tw / 2, cy + u(56) * s), lab, f, col + (int(255 * mat),))
            if self.names:
                fn = G.font("Medium", u(26) * s)
                tn = G.measure(self.names[i], fn)
                G.draw_text(d, (x - tn / 2, cy + u(118) * s + u(10) * s * near), self.names[i], fn, self.th["sub"] + (int(255 * mat),))
        frame[:] = np.asarray(lay.convert("RGB"))
        # the knob: a clear glass lens riding the rail
        kx = cx - w / 2 + (nx(0) + (nx(n - 1) - nx(0)) * k / (n - 1)) / S
        lens_th = dict(self.th, tint_a=0.18, blur=1.2, shadow=0.35, rim=1.0)
        G.glass(frame, kx, cy, u(96) * s, u(96) * s, lens_th, r=u(48) * s, mat=mat, lens=2.6, spec_x=0.3,
                backdrop=frame.copy())


class Magnifier:
    """A Liquid Glass lens with no frame: a clear disc that magnifies what is under it. keys: [(t, x, y)] in
    1080p px; it glides between keys (spring). Use it to point at 'the difference'."""

    def __init__(self, life, keys, th, radius=150, zoom=3.2):
        self.life, self.keys, self.th, self.r, self.zoom = life, sorted(keys), th, u(radius), zoom

    def draw(self, frame, t, backdrop=None):
        st = self.life.state(t)
        if not st:
            return
        pos, mat, out = st
        x, y = self.keys[0][1:]
        for (kt, kx, ky) in self.keys:
            if t >= kt:
                k = G.spring(t - kt, 0.7, 0.14)
                x, y = G.lerp(x, kx, k), G.lerp(y, ky, k)
        x, y = u(x), u(y)
        s = (0.6 + 0.4 * pos) * (1 - 0.1 * out)
        R = self.r * s
        H, W = frame.shape[:2]
        # magnified copy of the area under the lens
        src = Image.fromarray(frame)
        rr = R / 1.45
        box = (int(x - rr), int(y - rr), int(x + rr), int(y + rr))
        mag = src.crop(box).resize((int(2 * R), int(2 * R)), Image.LANCZOS).convert("RGBA")
        m = Image.new("L", (int(4 * R), int(4 * R)), 0)
        ImageDraw.Draw(m).ellipse([0, 0, int(4 * R) - 1, int(4 * R) - 1], fill=255)
        m = m.resize(mag.size, Image.LANCZOS).point(lambda v: int(v * mat))
        base = src.convert("RGBA")
        base.paste(mag, (int(x - R), int(y - R)), m)
        frame[:] = np.asarray(base.convert("RGB"))
        lens_th = dict(self.th, tint_a=0.04, blur=0.6, shadow=0.38, rim=1.0, sheen=0.05)
        G.glass(frame, x, y, 2 * R, 2 * R, lens_th, r=R, mat=mat, lens=1.6, spec_x=0.3, backdrop=frame.copy())


class Slot:
    """An empty, dashed outline where something is missing (no glass: it isn't there)."""

    def __init__(self, life, cx, cy, w, h, th, r=28, world=False):
        self.life, self.cx, self.cy, self.w, self.h, self.th, self.r, self.world = life, u(cx), u(cy), u(w), u(h), th, u(r), world

    def draw(self, frame, t, backdrop=None):
        st = self.life.state(t)
        if not st:
            return
        pos, mat, out = st
        s = (0.9 + 0.1 * pos) * (1 - 0.05 * out)
        cx, cy, z = cam_xy(self.cx, self.cy) if self.world else (self.cx, self.cy, 1.0)
        w, h = self.w * s * z, self.h * s * z
        S = 2
        lay = Image.new("RGBA", (int(w * S) + 8, int(h * S) + 8), (0, 0, 0, 0))
        d = ImageDraw.Draw(lay)
        per = 2 * (w + h) * S
        dash = u(16) * S
        # dashed rounded rect: draw the outline then cut gaps with a mask of short rectangles along the edges
        d.rounded_rectangle([4, 4, w * S + 3, h * S + 3], radius=self.r * S, outline=self.th["sub"] + (int(190 * mat),),
                            width=int(u(3) * S))
        cut = Image.new("L", lay.size, 255)
        dc = ImageDraw.Draw(cut)
        x = 4 + self.r * S
        while x < w * S - self.r * S:
            dc.rectangle([x + dash * 0.6, 0, x + dash, lay.height], fill=0)
            x += dash
        y = 4 + self.r * S
        while y < h * S - self.r * S:
            dc.rectangle([0, y + dash * 0.6, lay.width, y + dash], fill=0)
            y += dash
        lay.putalpha(Image.fromarray(np.minimum(np.asarray(lay.getchannel("A")), np.asarray(cut))))
        lay = lay.resize((int(w) + 4, int(h) + 4), Image.LANCZOS)
        base = Image.fromarray(frame).convert("RGBA")
        base.alpha_composite(lay, (int(cx - w / 2), int(cy - h / 2)))
        frame[:] = np.asarray(base.convert("RGB"))


def server_slab(th, w=420, h=96, lights=3, t_on=None):
    """One glass slab of a server stack: a row of status lights (they light up from t_on, card-local time)."""
    W_, H_ = int(u(w)), int(u(h))

    def f(tl):
        im = Image.new("RGBA", (W_ * 2, H_ * 2), (0, 0, 0, 0))
        d = ImageDraw.Draw(im)
        for k in range(lights):
            x, y, r = (u(44) + k * u(34)) * 2, H_, u(9) * 2
            on = t_on is not None and tl >= t_on + 0.08 * k
            d.ellipse([x - r, y - r, x + r, y + r], fill=(th["accent"] + (255,)) if on else (th["sub"] + (90,)))
        for k in range(4):
            x0 = (W_ - u(170) + k * u(36)) * 2
            d.rounded_rectangle([x0, H_ - u(24) * 2, x0 + u(20) * 2, H_ + u(24) * 2], radius=u(6) * 2, fill=th["sub"] + (60,))
        return im.resize((W_, H_), Image.LANCZOS)
    return f


def task_chip(th, w=230, h=74):
    """Small finished-task chip: a tick and two text bars (abstract work items)."""
    W_, H_ = int(u(w)), int(u(h))
    im = Image.new("RGBA", (W_ * 2, H_ * 2), (0, 0, 0, 0))
    d = ImageDraw.Draw(im)
    cx, cy, r = u(38) * 2, H_, u(17) * 2
    d.ellipse([cx - r, cy - r, cx + r, cy + r], fill=th["accent"] + (255,))
    d.line([(cx - r * 0.45, cy), (cx - r * 0.1, cy + r * 0.38), (cx + r * 0.5, cy - r * 0.34)], fill=th["accent_ink"] + (255,), width=int(u(4) * 2))
    d.rounded_rectangle([u(72) * 2, H_ - u(16) * 2, (W_ - u(30)) * 2, H_ - u(6) * 2], radius=u(5) * 2, fill=th["ink"] + (170,))
    d.rounded_rectangle([u(72) * 2, H_ + u(6) * 2, (W_ - u(80)) * 2, H_ + u(16) * 2], radius=u(5) * 2, fill=th["sub"] + (120,))
    return im.resize((W_, H_), Image.LANCZOS)
