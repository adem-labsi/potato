"""Liquid glass library: the material, the motion and the type. Films decide WHAT appears and WHEN; this file decides
HOW it looks. Don't restyle it per video. If a device is missing, add it here in the same style.

Everything works on one RGB uint8 frame (H x W x 3) at the source's native size. Sizes are written for 1080p and
scale with the frame height (see `u()`), so a 4K or 720p source keeps the same proportions.

The footage itself is never touched outside a glass panel: no grade, no blur, no tint. Blur and refraction happen
only inside panels, on what is behind them.
"""
import math
import os
from functools import lru_cache

import numpy as np
from PIL import Image, ImageDraw, ImageFilter, ImageFont

KIT = os.path.dirname(os.path.abspath(__file__))
FONTS = os.path.join(KIT, "assets", "fonts")

# ---------------------------------------------------------------- scale

_H = [1080]


def set_frame_height(h):
    """Call once with the source height. All sizes below are authored at 1080p."""
    _H[0] = h


def u(px):
    """1080p pixels -> pixels at the current frame height."""
    return px * _H[0] / 1080.0


# ---------------------------------------------------------------- themes
# A = light, airy white glass.  B = dark glass with one accent colour.
THEMES = {
    "light": dict(tint=(1.0, 1.0, 1.0), tint_a=0.42, sat=1.18, bright=1.10, blur=26, sheen=0.10,
                  rim=0.95, rim_back=0.35, shadow=0.30, ink=(16, 18, 24), sub=(64, 70, 84),
                  accent=(16, 18, 24), accent_ink=(255, 255, 255), dim=0.0),
    "dark": dict(tint=(0.05, 0.055, 0.07), tint_a=0.52, sat=1.15, bright=0.80, blur=26, sheen=0.05,
                 rim=0.60, rim_back=0.22, shadow=0.45, ink=(246, 247, 250), sub=(168, 175, 188),
                 accent=(255, 229, 1), accent_ink=(16, 16, 16), dim=0.0),
}
TENEX_YELLOW = (255, 229, 1)


def theme(name, **over):
    t = dict(THEMES[name])
    t.update(over)
    return t


# ---------------------------------------------------------------- motion

def spring(t, duration=0.5, bounce=0.2):
    """Apple-style spring, 0 -> 1. duration ~ settle time, bounce 0 (none) .. 0.3 (clearly bouncy).
    Damping ratio = 1 - bounce. Returns >1 briefly when bounce > 0 (the overshoot)."""
    if t <= 0:
        return 0.0
    z = max(1e-3, 1.0 - bounce)
    w0 = 2 * math.pi / duration
    if z >= 1:
        return 1 - math.exp(-w0 * t) * (1 + w0 * t)
    wd = w0 * math.sqrt(1 - z * z)
    return 1 - math.exp(-z * w0 * t) * (math.cos(wd * t) + (z * w0 / wd) * math.sin(wd * t))


def ease_out(x):
    x = min(max(x, 0.0), 1.0)
    return 1 - (1 - x) ** 3


def ease_in(x):
    x = min(max(x, 0.0), 1.0)
    return x ** 3


def ease_in_out(x):
    x = min(max(x, 0.0), 1.0)
    return x * x * (3 - 2 * x)


def lerp(a, b, k):
    return a + (b - a) * k


class Life:
    """Entrance / hold / exit timing for one element. All times in seconds.
    enter: spring in starting at t_in (start the spring ~0.08 s before the word so it lands on it).
    exit:  quick ease-in, no bounce, ending at t_out."""

    def __init__(self, t_in, t_out, dur=0.5, bounce=0.2, exit_dur=0.22):
        self.t_in, self.t_out, self.dur, self.bounce, self.exit_dur = t_in, t_out, dur, bounce, exit_dur

    def alive(self, t):
        return self.t_in <= t < self.t_out

    def state(self, t):
        """(pos, mat, out) or None when not on screen.
        pos: spring 0 -> 1 with a small overshoot (drive scale and slide with it).
        mat: materialise 0 -> 1, no overshoot (drive blur, tint, lens, rim, content).
        out: exit progress 0 -> 1 (shrink a little, slide a little, de-materialise)."""
        if not self.alive(t):
            return None
        a = t - self.t_in
        pos = spring(a, self.dur, self.bounce)
        mat = ease_out(a / (self.dur * 0.55))
        k = ease_in((t - (self.t_out - self.exit_dur)) / self.exit_dur)
        return (pos, mat * (1 - k), k)


# ---------------------------------------------------------------- geometry

@lru_cache(maxsize=256)
def _sdf(w, h, r, pad):
    """Signed distance (px) to a rounded rect of size w x h, radius r, sampled on a (h+2pad) x (w+2pad) grid.
    Returns d, nx, ny (outward normal)."""
    ys, xs = np.mgrid[0:h + 2 * pad, 0:w + 2 * pad].astype(np.float32)
    px = xs + 0.5 - pad - w / 2.0
    py = ys + 0.5 - pad - h / 2.0
    qx = np.abs(px) - (w / 2.0 - r)
    qy = np.abs(py) - (h / 2.0 - r)
    ox, oy = np.maximum(qx, 0), np.maximum(qy, 0)
    outside = np.sqrt(ox * ox + oy * oy)
    d = outside + np.minimum(np.maximum(qx, qy), 0) - r
    # normal: corner region -> radial, edge region -> axis
    gx = np.where(qx > qy, 1.0, 0.0).astype(np.float32)
    gy = 1.0 - gx
    corner = (qx > 0) & (qy > 0)
    ln = np.maximum(outside, 1e-3)
    nx = np.where(corner, ox / ln, gx) * np.sign(px)
    ny = np.where(corner, oy / ln, gy) * np.sign(py)
    return d.astype(np.float32), nx.astype(np.float32), ny.astype(np.float32)


def _blur(img, sigma):
    """Fast gaussian on float32 HxWx3 (0..1): downsample, blur, upsample."""
    if sigma < 0.6:
        return img
    h, w = img.shape[:2]
    f = 4 if sigma > 12 else 2 if sigma > 4 else 1
    im = Image.fromarray(np.clip(img * 255, 0, 255).astype(np.uint8))
    if f > 1:
        im = im.resize((max(1, w // f), max(1, h // f)), Image.BOX)
    im = im.filter(ImageFilter.GaussianBlur(sigma / f))
    if f > 1:
        im = im.resize((w, h), Image.BILINEAR)
    return np.asarray(im, np.float32) / 255.0


def _sample(img, x, y):
    """Bilinear sample img (h,w,3) at float coords x,y (same shape)."""
    h, w = img.shape[:2]
    x = np.clip(x, 0, w - 1.001)
    y = np.clip(y, 0, h - 1.001)
    x0 = x.astype(np.int32)
    y0 = y.astype(np.int32)
    fx = (x - x0)[..., None]
    fy = (y - y0)[..., None]
    a = img[y0, x0]
    b = img[y0, x0 + 1]
    c = img[y0 + 1, x0]
    d = img[y0 + 1, x0 + 1]
    return (a * (1 - fx) + b * fx) * (1 - fy) + (c * (1 - fx) + d * fx) * fy


# ---------------------------------------------------------------- the material

def glass(frame, cx, cy, w, h, th, r=None, mat=1.0, lens=1.0, spec_x=0.3, spec=1.0, content=None,
          content_alpha=1.0, shadow=True, backdrop=None):
    """Draw one glass panel centred at (cx, cy), size w x h px, in place on `frame` (uint8 RGB).
    th: theme dict. r: corner radius (default capsule if h < 140 at 1080p, else 32 at 1080p).
    mat: materialise 0..1 (blur, tint, lens, rim, shadow and content all ramp with it; never an opacity fade).
    spec_x: 0..1 position of the specular highlight along the top edge (move it slowly for the moving sheen).
    content: RGBA PIL image the size of the panel (text, logo...), drawn on the glass.
    backdrop: optional uint8 frame to refract instead of `frame` (use the clean source frame so stacked panels
    don't blur each other)."""
    H, W = frame.shape[:2]
    w, h = int(round(w)), int(round(h))
    if w < 4 or h < 4 or mat <= 0.001:
        return
    if r is None:
        r = h / 2.0 if h < u(140) else u(32)
    r = min(r, h / 2.0, w / 2.0)
    soft = int(u(18) + 0.10 * min(w, h))
    pad = int(soft * 2.2 + u(16))
    x0, y0 = int(round(cx - w / 2.0)) - pad, int(round(cy - h / 2.0)) - pad
    gw, gh = w + 2 * pad, h + 2 * pad
    # clip the working box to the frame
    fx0, fy0, fx1, fy1 = max(0, x0), max(0, y0), min(W, x0 + gw), min(H, y0 + gh)
    if fx1 <= fx0 or fy1 <= fy0:
        return
    d, nx, ny = _sdf(w, h, int(round(r)), pad)
    sl = (slice(fy0 - y0, fy1 - y0), slice(fx0 - x0, fx1 - x0))
    d, nx, ny = d[sl], nx[sl], ny[sl]
    region = frame[fy0:fy1, fx0:fx1].astype(np.float32) / 255.0
    src = (backdrop if backdrop is not None else frame)[fy0:fy1, fx0:fx1].astype(np.float32) / 255.0

    # 1. soft shadow below (outside only; the panel covers the inside)
    if shadow:
        dy = int(u(10) + 0.03 * h)
        ds = np.full_like(d, 1e4)
        ds[dy:] = d[:-dy] if dy > 0 else d
        sh = np.clip(1 - np.maximum(ds, 0) / soft, 0, 1) ** 2.2
        sh *= np.clip(d / 2.0, 0, 1)
        region *= (1 - th["shadow"] * mat * sh)[..., None]

    # 2. blurred, saturated backdrop
    blurred = _blur(src, u(th["blur"]) * (0.25 + 0.75 * mat))
    # 3. lensing: within the edge band, sample from further inside so the backdrop bends at the rim
    band = max(u(10), min(u(46), 0.22 * min(w, h)))
    k = np.clip(1 + d / band, 0, 1) * (d < 0)
    amt = (u(8) + 0.12 * min(w, h)) * lens * mat
    ys, xs = np.mgrid[0:region.shape[0], 0:region.shape[1]].astype(np.float32)
    disp = amt * k ** 2.4
    inner = _sample(blurred, xs - nx * disp, ys - ny * disp)
    lum = (inner * np.array([0.2126, 0.7152, 0.0722], np.float32)).sum(-1, keepdims=True)
    inner = lum + (inner - lum) * (1 + (th["sat"] - 1) * mat)
    inner = inner * (1 + (th["bright"] - 1) * mat)
    ta = th["tint_a"] * mat
    inner = inner * (1 - ta) + np.array(th["tint"], np.float32) * ta
    # 4. sheen: lighter at the top, a little darker at the bottom
    py = (ys - (pad - (fy0 - y0))) / max(h, 1)
    inner += (th["sheen"] * mat * (0.6 - py))[..., None]
    # 5. specular highlight that drifts along the top edge
    if spec > 0:
        px = (xs - (pad - (fx0 - x0))) / max(w, 1)
        sx = spec_x
        g = np.exp(-((px - sx) / 0.28) ** 2 - ((py - 0.06) / 0.16) ** 2)
        inner += (0.16 * spec * mat * g)[..., None]
    # 6. inner edge glow (thickness)
    glow = np.exp(np.minimum(d, 0) / u(3.5)) * (d < 0)
    inner += (0.10 * mat * glow)[..., None] * (1.0 if th["tint"][0] > 0.5 else 0.8)

    a = np.clip(0.5 - d, 0, 1)[..., None]  # anti-aliased panel coverage
    out = region * (1 - a) + inner * a

    # 7. rim: thin stroke, brightest facing the light (top-left), faint on the far side
    lx, ly = -0.55, -0.83
    facing = nx * lx + ny * ly
    ring = np.clip(1 - np.abs(d + u(0.9)) / u(1.1), 0, 1)
    ri = (th["rim"] * np.maximum(facing, 0) ** 1.5 + th["rim_back"] * np.maximum(-facing, 0) ** 2 + 0.12) * mat
    out = out + (1 - out) * (ring * ri)[..., None]

    # 8. content (text, logos)
    if content is not None and content_alpha > 0:
        c = np.asarray(content, np.float32) / 255.0
        cx0 = pad - (fx0 - x0)
        cy0 = pad - (fy0 - y0)
        ch, cw = c.shape[:2]
        ox0, oy0 = max(0, cx0), max(0, cy0)
        ox1, oy1 = min(out.shape[1], cx0 + cw), min(out.shape[0], cy0 + ch)
        if ox1 > ox0 and oy1 > oy0:
            cc = c[oy0 - cy0:oy1 - cy0, ox0 - cx0:ox1 - cx0]
            ca = cc[..., 3:4] * content_alpha * a[oy0:oy1, ox0:ox1]
            out[oy0:oy1, ox0:ox1] = out[oy0:oy1, ox0:ox1] * (1 - ca) + cc[..., :3] * ca

    frame[fy0:fy1, fx0:fx1] = np.clip(out * 255 + 0.5, 0, 255).astype(np.uint8)


# ---------------------------------------------------------------- type

@lru_cache(maxsize=64)
def font(weight="SemiBold", size=40):
    return ImageFont.truetype(os.path.join(FONTS, f"Inter-{weight}.ttf"), int(round(size)))


def text_size(s, f, tracking=0.0):
    if not s:
        return 0, 0
    b = f.getbbox(s)
    return b[2] - b[0] + tracking * f.size * max(0, len(s) - 1), f.size


def draw_text(dr, xy, s, f, fill, tracking=-0.01):
    """Inter looks best slightly tight at display sizes. tracking is a fraction of the font size."""
    x, y = xy
    if abs(tracking) < 1e-4:
        dr.text((x, y), s, font=f, fill=fill)
        return
    for ch in s:
        dr.text((x, y), ch, font=f, fill=fill)
        x += f.getlength(ch) + tracking * f.size


def measure(s, f, tracking=-0.01):
    return sum(f.getlength(ch) for ch in s) + tracking * f.size * max(0, len(s) - 1)


def logo(path, height):
    im = Image.open(path).convert("RGBA")
    k = height / im.height
    return im.resize((max(1, int(im.width * k)), int(height)), Image.LANCZOS)
