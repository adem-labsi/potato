"""Core compositing library: everything is a pure function of programme time t.
Canvas = float32 RGB 0..1 (H,W,3). Sprites = premultiplied float32 RGBA (h,w,4)."""
import math, functools, numpy as np, cv2
from PIL import Image, ImageDraw, ImageFont

W, H = 1920, 1080
FPS = 30000 / 1001
FONT_DIR = "assets/fonts/"
F_SERIF = FONT_DIR + "InstrumentSerif-Italic.ttf"   # role 1: display serif italic
F_SANS = FONT_DIR + "ArchivoBlack-Regular.ttf"      # role 2: heavy grotesk labels
F_MONO = FONT_DIR + "SpecialElite-Regular.ttf"      # role 3: typewriter captions

PAPER = (0.937, 0.910, 0.855)
PAPER_W = (0.984, 0.973, 0.945)
INK = (0.10, 0.09, 0.08)
RED = (0.80, 0.25, 0.16)
SKYBLUE = (0.36, 0.62, 0.86)

clamp = lambda v, a=0.0, b=1.0: max(a, min(b, v))
def expo(u): u = clamp(u); return 1.0 if u >= 1 else 1 - 2 ** (-10 * u)
def sine_io(u): u = clamp(u); return -(math.cos(math.pi * u) - 1) / 2
def cubic_io(u): u = clamp(u); return 4*u*u*u if u < .5 else 1 - (-2*u+2)**3/2
def q12(t): return math.floor(t * 12 + 1e-6) / 12          # stop-motion "on twos"
def f12(t): return math.floor(t * 12 + 1e-6)
def hsh(*a):
    h = 2166136261
    for v in a:
        h ^= int(v * 1000) & 0xffffffff; h = (h * 16777619) & 0xffffffff
    return h / 0xffffffff
def boil(t, seed, amp=1.2):
    f = f12(t); return ((hsh(f, seed, 1) - .5) * 2 * amp, (hsh(f, seed, 2) - .5) * 2 * amp)

# ───────────────────────── noise / textures ─────────────────────────
def smooth_noise(h, w, cell, seed, octaves=3):
    rng = np.random.default_rng(seed); out = np.zeros((h, w), np.float32); a = 1.0; tot = 0
    for o in range(octaves):
        gh, gw = max(2, int(h / cell) + 2), max(2, int(w / cell) + 2)
        g = rng.standard_normal((gh, gw)).astype(np.float32)
        out += a * cv2.resize(g, (w, h), interpolation=cv2.INTER_CUBIC); tot += a
        cell /= 2.1; a *= 0.5
    return out / tot

@functools.lru_cache(None)
def paper_tex(h, w, seed=1, base=PAPER, mottle=0.035, speck=0.04):
    n = smooth_noise(h, w, 90, seed, 4)
    fine = np.random.default_rng(seed + 9).standard_normal((h, w)).astype(np.float32)
    img = np.ones((h, w, 3), np.float32) * np.array(base, np.float32)
    img *= (1 + mottle * n)[..., None]
    img *= (1 + 0.012 * fine)[..., None]
    sp = np.random.default_rng(seed + 3).random((h, w)) < speck * 0.01
    img[sp] *= 0.75
    return np.clip(img, 0, 1)

NEWS_WORDS = "paper print column margin sheet fold edge line texture grain".split()

@functools.lru_cache(None)
def newsprint(h, w, seed=3, size=19, alpha=0.20, cols=3):
    """Original newsprint texture: columns of small serif text built from the video's own words."""
    im = Image.new("L", (w, h), 0); d = ImageDraw.Draw(im)
    f = ImageFont.truetype(FONT_DIR + "InstrumentSerif-Regular.ttf", size)
    rng = np.random.default_rng(seed); gap = 34; cw = (w - gap * (cols + 1)) / cols
    for c in range(cols):
        x0 = gap + c * (cw + gap); y = 18
        while y < h:
            line = "";
            while True:
                wd = NEWS_WORDS[rng.integers(len(NEWS_WORDS))]
                if d.textlength(line + " " + wd, font=f) > cw: break
                line = (line + " " + wd).strip()
            d.text((x0, y), line, fill=255, font=f); y += size * 1.18
    a = np.asarray(im, np.float32) / 255 * alpha
    return a

def halftone(h, w, cell=9, angle=30, rmax=0.42, field=None):
    yy, xx = np.mgrid[0:h, 0:w].astype(np.float32)
    ca, sa = math.cos(math.radians(angle)), math.sin(math.radians(angle))
    u = (xx * ca + yy * sa) / cell; v = (-xx * sa + yy * ca) / cell
    du, dv = u - np.round(u), v - np.round(v); d = np.sqrt(du * du + dv * dv)
    r = rmax if field is None else rmax * field
    return np.clip((r - d) * cell * 0.9, 0, 1)

# ───────────────────────── torn paper ─────────────────────────
def rect_sdf(h, w, pad):
    yy, xx = np.mgrid[0:h, 0:w].astype(np.float32)
    dx = np.minimum(xx - pad, (w - pad) - xx); dy = np.minimum(yy - pad, (h - pad) - yy)
    inside = np.minimum(dx, dy)
    ox = np.maximum(0, -dx); oy = np.maximum(0, -dy)
    outside = -np.sqrt(ox * ox + oy * oy)
    return np.where((dx >= 0) & (dy >= 0), inside, outside)

def torn_piece(face, seed=1, amp=9.0, rim=(4, 13), shadow=(6, 10, 14, 0.32), edges="lrtb", pad=None,
               fibres=1.0, rim_color=PAPER_W):
    """face: float RGB (h,w,3) or RGBA. Returns premultiplied RGBA sprite with torn white fibrous rim + drop shadow,
    and the offset (pad) of the face's top-left inside the sprite."""
    fh, fw = face.shape[:2]; pad = pad or int(amp * 2 + rim[1] + shadow[2] * 2 + 6)
    h, w = fh + 2 * pad, fw + 2 * pad
    yy, xx = np.mgrid[0:h, 0:w].astype(np.float32)
    big = 1e4
    dl = xx - pad if "l" in edges else big; dr = (w - pad) - xx if "r" in edges else big
    dt = yy - pad if "t" in edges else big; db = (h - pad) - yy if "b" in edges else big
    d = np.minimum(np.minimum(dl, dr), np.minimum(dt, db))
    n1 = smooth_noise(h, w, 46, seed, 4) * amp
    n2 = smooth_noise(h, w, 30, seed + 7, 4) * amp * 0.7
    # white paper layer extends beyond the printed face by a variable rim
    rimw = rim[0] + (rim[1] - rim[0]) * (0.5 + 0.5 * np.tanh(smooth_noise(h, w, 120, seed + 3, 2) * 1.6))
    paper_d = d + n1 + rimw
    fib = smooth_noise(h, w, 2.2, seed + 11, 1) * 2.2 * fibres
    a_paper = np.clip((paper_d + fib) / 1.4, 0, 1)
    a_face = np.clip((d + n2 - 1.0) / 1.2, 0, 1) * (a_paper > 0.99)
    # layer the face
    fr = np.zeros((h, w, 4), np.float32)
    if face.shape[2] == 3:
        fr[pad:pad + fh, pad:pad + fw, :3] = face; fr[pad:pad + fh, pad:pad + fw, 3] = 1
    else:
        fr[pad:pad + fh, pad:pad + fw] = face
    fa = fr[..., 3] * a_face
    rimc = np.array(rim_color, np.float32) * (1 + 0.02 * smooth_noise(h, w, 8, seed + 5, 2))[..., None]
    rgb = rimc * (1 - fa[..., None]) + fr[..., :3] * fa[..., None]
    # slight paper edge shading near the tear
    edge = np.clip(1 - (paper_d) / 5, 0, 1)
    rgb = rgb * (1 - 0.06 * edge[..., None])
    out = np.dstack([rgb * a_paper[..., None], a_paper])
    if shadow:
        dx, dy, bl, al = shadow
        sh = cv2.GaussianBlur(a_paper, (0, 0), bl / 2)
        M = np.float32([[1, 0, dx], [0, 1, dy]]); sh = cv2.warpAffine(sh, M, (w, h)) * al
        contact = cv2.warpAffine(cv2.GaussianBlur(a_paper, (0, 0), 1.2), np.float32([[1, 0, .6], [0, 1, 1.3]]), (w, h)) * 0.25
        sh = np.clip(np.maximum(sh, contact), 0, 1)
        base = np.dstack([np.zeros((h, w, 3), np.float32), sh])   # premult black shadow
        out = over(base, out)
    return out, pad

def over(dst, src):
    """premult RGBA over premult RGBA (same size)"""
    a = src[..., 3:4]
    return src + dst * (1 - a)

def cutout_sprite(rgba_u8, height=None, width=None, rim=7, shadow=(7, 11, 12, 0.36), seed=1, sticker=True):
    """Alpha cut-out → sticker with a white paper border (as in collage refs) + drop shadow. Premult RGBA."""
    im = rgba_u8.astype(np.float32) / 255
    h0, w0 = im.shape[:2]
    s = (height / h0) if height else (width / w0)
    nw, nh = max(1, int(w0 * s)), max(1, int(h0 * s))
    im = cv2.resize(im, (nw, nh), interpolation=cv2.INTER_AREA)
    rgb, a = im[..., 2::-1] if False else im[..., :3][..., ::-1], im[..., 3]
    pad = rim + shadow[2] * 2 + 8
    H2, W2 = nh + 2 * pad, nw + 2 * pad
    A = np.zeros((H2, W2), np.float32); A[pad:pad + nh, pad:pad + nw] = a
    C = np.zeros((H2, W2, 3), np.float32); C[pad:pad + nh, pad:pad + nw] = rgb
    if sticker:
        k = cv2.getStructuringElement(cv2.MORPH_ELLIPSE, (rim * 2 + 1, rim * 2 + 1))
        wob = smooth_noise(H2, W2, 25, seed, 2) * rim * 0.35
        dist = cv2.distanceTransform((A < 0.5).astype(np.uint8), cv2.DIST_L2, 5)
        ap = np.clip((rim + wob - dist) / 1.3, 0, 1)
        ap = np.maximum(ap, A)
    else:
        ap = A
    rgb_all = np.array(PAPER_W, np.float32) * (1 - A[..., None]) + C * A[..., None]
    out = np.dstack([rgb_all * ap[..., None], ap])
    if shadow:
        dx, dy, bl, al = shadow
        sh = cv2.warpAffine(cv2.GaussianBlur(ap, (0, 0), bl / 2), np.float32([[1, 0, dx], [0, 1, dy]]), (W2, H2)) * al
        out = over(np.dstack([np.zeros((H2, W2, 3), np.float32), sh]), out)
    return out, pad

# ───────────────────────── text sprites ─────────────────────────
@functools.lru_cache(None)
def font(path, size): return ImageFont.truetype(path, size)

@functools.lru_cache(4096)
def text_sprite(text, path, size, color=INK, shadow=None, tracking=0):
    f = font(path, size)
    bb = f.getbbox(text)
    tw = int(f.getlength(text) + tracking * max(0, len(text) - 1)) + 4
    pad = int(size * 0.35)
    w, h = tw + 2 * pad, int(size * 1.45) + 2 * pad
    im = Image.new("L", (w, h), 0); d = ImageDraw.Draw(im)
    if tracking:
        x = pad
        for ch in text:
            d.text((x, pad), ch, fill=255, font=f); x += f.getlength(ch) + tracking
    else:
        d.text((pad, pad), text, fill=255, font=f)
    a = np.asarray(im, np.float32) / 255
    out = np.dstack([np.ones_like(a)[..., None] * np.array(color, np.float32) * a[..., None], a]) if False else \
        np.dstack([np.array(color, np.float32)[None, None, :] * a[..., None], a])
    if shadow:
        bl, al = shadow
        sh = cv2.GaussianBlur(a, (0, 0), bl) * al
        out = over(np.dstack([np.zeros(a.shape + (3,), np.float32), sh]), out)
    asc, desc = f.getmetrics()
    return out, pad, tw, asc   # anchor: (pad, pad) = top-left of the text box, asc = baseline offset

def text_width(text, path, size, tracking=0):
    return font(path, size).getlength(text) + tracking * max(0, len(text) - 1)

@functools.lru_cache(512)
def label_box(text, size=56, bg=(0.07, 0.07, 0.075), fg=(0.98, 0.97, 0.95), padx=0.32, pady=0.16):
    """Heavy grotesk label in a tight box (reference device: 'ALL ABOUT LAYERING')."""
    f = font(F_SANS, size); tw = f.getlength(text); asc, desc = f.getmetrics()
    bw, bh = int(tw + 2 * padx * size), int(size * (1 + 2 * pady) + size * 0.06)
    sp = 14
    im = Image.new("RGBA", (bw + 2 * sp, bh + 2 * sp), (0, 0, 0, 0)); d = ImageDraw.Draw(im)
    d.rectangle([sp, sp, sp + bw, sp + bh], fill=tuple(int(c * 255) for c in bg) + (255,))
    capH = f.getbbox("H")
    ty = sp + (bh - (capH[3] - capH[1])) / 2 - capH[1]
    d.text((sp + padx * size, ty), text, font=f, fill=tuple(int(c * 255) for c in fg) + (255,))
    a = np.asarray(im, np.float32) / 255
    rgb, al = a[..., :3], a[..., 3]
    out = np.dstack([rgb * al[..., None], al])
    sh = cv2.warpAffine(cv2.GaussianBlur(al, (0, 0), 5), np.float32([[1, 0, 4], [0, 1, 7]]), (al.shape[1], al.shape[0])) * 0.35
    return over(np.dstack([np.zeros(al.shape + (3,), np.float32), sh]), out), sp, bw, bh

# ───────────────────────── blitting ─────────────────────────
def blit(canvas, spr, x, y, s=1.0, rot=0.0, alpha=1.0, ax=0.0, ay=0.0, blur=0.0):
    """Draw premult sprite onto canvas (RGB float). (x,y) = canvas position of the sprite's anchor point
    (ax, ay in sprite pixels). Scale s, rotation rot (deg, clockwise)."""
    if alpha <= 0.002: return
    if blur > 0.4:
        k = blur
        spr = cv2.GaussianBlur(spr, (0, 0), k)
    h, w = spr.shape[:2]; CH, CW = canvas.shape[:2]
    r = math.radians(rot); c, sn = math.cos(r) * s, math.sin(r) * s
    # sprite (u,v) → canvas: X = c*(u-ax) - sn*(v-ay) + x ; Y = sn*(u-ax) + c*(v-ay) + y
    M = np.float32([[c, -sn, x - c * ax + sn * ay], [sn, c, y - sn * ax - c * ay]])
    corners = np.float32([[0, 0], [w, 0], [0, h], [w, h]])
    pts = corners @ M[:, :2].T + M[:, 2]
    x0, y0 = max(0, int(math.floor(pts[:, 0].min())) - 1), max(0, int(math.floor(pts[:, 1].min())) - 1)
    x1, y1 = min(CW, int(math.ceil(pts[:, 0].max())) + 1), min(CH, int(math.ceil(pts[:, 1].max())) + 1)
    if x1 <= x0 or y1 <= y0: return
    M2 = M.copy(); M2[0, 2] -= x0; M2[1, 2] -= y0
    if abs(s - 1) < 1e-4 and abs(rot) < 1e-4 and float(M2[0, 2]).is_integer() and float(M2[1, 2]).is_integer():
        wsp = np.zeros((y1 - y0, x1 - x0, 4), np.float32)
        ox, oy = int(M2[0, 2]), int(M2[1, 2])
        sx0, sy0 = max(0, -ox), max(0, -oy); dx0, dy0 = max(0, ox), max(0, oy)
        ww = min(w - sx0, (x1 - x0) - dx0); hh = min(h - sy0, (y1 - y0) - dy0)
        if ww <= 0 or hh <= 0: return
        wsp[dy0:dy0 + hh, dx0:dx0 + ww] = spr[sy0:sy0 + hh, sx0:sx0 + ww]
    else:
        wsp = cv2.warpAffine(spr, M2, (x1 - x0, y1 - y0), flags=cv2.INTER_LINEAR, borderMode=cv2.BORDER_CONSTANT)
    if alpha < 1: wsp = wsp * alpha
    reg = canvas[y0:y1, x0:x1]
    reg *= (1 - wsp[..., 3:4]); reg += wsp[..., :3]

def blit_masked(canvas, spr, mask, **kw):
    """blit, then restore pixels where mask (H,W) is 1 — used for 'behind presenter' with a pre-built presenter layer."""
    raise NotImplementedError

def cover_crop(img, w, h, cx=0.5, cy=0.5, zoom=1.0):
    ih, iw = img.shape[:2]; s = max(w / iw, h / ih) * zoom
    nw, nh = int(math.ceil(iw * s)), int(math.ceil(ih * s))
    r = cv2.resize(img, (nw, nh), interpolation=cv2.INTER_AREA if s < 1 else cv2.INTER_CUBIC)
    x0 = int(clamp(cx * nw - w / 2, 0, nw - w)); y0 = int(clamp(cy * nh - h / 2, 0, nh - h))
    return r[y0:y0 + h, x0:x0 + w]

def load_rgb(path):
    im = cv2.imread(path, cv2.IMREAD_COLOR)[..., ::-1].astype(np.float32) / 255
    return im

def archival(img, warm=0.6, fade=0.06, contrast=1.05):
    """B&W print on paper: neutral grey toned slightly warm, lifted blacks."""
    l = img @ np.float32([0.2126, 0.7152, 0.0722]) if img.ndim == 3 else img
    l = np.clip((l - 0.5) * contrast + 0.5, 0, 1)
    l = fade + (1 - fade * 1.6) * l
    tone = np.array([1.0, 0.975, 0.93], np.float32) * warm + (1 - warm)
    return np.clip(l[..., None] * tone, 0, 1)

def soft_in(t, t0, dur=0.32):
    u = (t - t0) / dur; e = expo(u)
    return dict(dy=(1 - e) * 0.32, blur=(1 - e) * 7, op=clamp(u * 4.5))

SLAP = [(1.32, -6.0), (1.10, -1.8), (0.985, 0.6), (1.0, 0.0)]
def slap(t, t0):
    """card/label slaps on, on twos: 3 drawings + settle."""
    if t < t0: return None
    f = f12(t) - f12(t0)
    s, r = SLAP[min(f, 3)]
    return s, r

def drop(t, t0, dist=900, rot0=-8):
    """drop-in on twos: edge enters → mid-air → lands (1.03) → settle."""
    if t < t0: return None
    f = f12(t) - f12(t0)
    tab = [(-dist, rot0 * 1.0, 1.0), (-dist * 0.38, rot0, 1.0), (0, 1.2, 1.03), (0, 0, 1.0)]
    return tab[min(f, 3)]

def torn_shape(mask, face, seed=1, amp=6.0, rim=(4, 10), shadow=(5, 8, 12, 0.32), fibres=1.0, rim_color=PAPER_W):
    """Like torn_piece but for any shape: mask (h,w) float 0..1 of the printed face, face (h,w,3)."""
    fh, fw = mask.shape; pad = int(amp * 2 + rim[1] + shadow[2] * 2 + 6)
    h, w = fh + 2 * pad, fw + 2 * pad
    M = np.zeros((h, w), np.uint8); M[pad:pad + fh, pad:pad + fw] = (mask > 0.5)
    din = cv2.distanceTransform(M, cv2.DIST_L2, 5); dout = cv2.distanceTransform(1 - M, cv2.DIST_L2, 5)
    d = din - dout
    n1 = smooth_noise(h, w, 30, seed, 4) * amp; n2 = smooth_noise(h, w, 22, seed + 7, 4) * amp * 0.6
    rimw = rim[0] + (rim[1] - rim[0]) * (0.5 + 0.5 * np.tanh(smooth_noise(h, w, 80, seed + 3, 2) * 1.6))
    paper_d = d + n1 + rimw
    fib = smooth_noise(h, w, 2.2, seed + 11, 1) * 2.2 * fibres
    a_paper = np.clip((paper_d + fib) / 1.4, 0, 1)
    a_face = np.clip((d + n2 - 1.0) / 1.2, 0, 1) * (a_paper > 0.99)
    F = np.zeros((h, w, 3), np.float32); F[pad:pad + fh, pad:pad + fw] = face
    rimc = np.array(rim_color, np.float32) * (1 + 0.02 * smooth_noise(h, w, 8, seed + 5, 2))[..., None]
    rgb = rimc * (1 - a_face[..., None]) + F * a_face[..., None]
    rgb = rgb * (1 - 0.06 * np.clip(1 - paper_d / 5, 0, 1)[..., None])
    out = np.dstack([rgb * a_paper[..., None], a_paper])
    if shadow:
        dx, dy, bl, al = shadow
        sh = cv2.warpAffine(cv2.GaussianBlur(a_paper, (0, 0), bl / 2), np.float32([[1, 0, dx], [0, 1, dy]]), (w, h)) * al
        out = over(np.dstack([np.zeros((h, w, 3), np.float32), sh]), out)
    return out, pad

def cloud_mask(w, h, seed, bumps=5):
    """puffy cloud silhouette: flat-ish bottom + overlapping circles on top."""
    rng = np.random.default_rng(seed); m = np.zeros((h, w), np.uint8)
    base_y = int(h * 0.78)
    cv2.ellipse(m, (w // 2, base_y), (int(w * 0.46), int(h * 0.20)), 0, 0, 360, 1, -1)
    xs = np.linspace(w * 0.16, w * 0.84, bumps)
    for k, x in enumerate(xs):
        r = int(h * (0.22 + 0.20 * math.sin(math.pi * k / (bumps - 1)) + rng.uniform(-0.03, 0.05)))
        cv2.circle(m, (int(x + rng.uniform(-8, 8)), int(base_y - r * 0.55)), r, 1, -1)
    return m.astype(np.float32)
