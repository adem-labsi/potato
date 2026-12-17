"""collage_fx — reusable devices for the Tenex paper-collage edit style.
Everything is a pure function of programme time t. Import with `from collage_fx import *`, then set
fx.WORDS (word timings) and fx.TRACK / fx.N_FRAMES (presenter head track) from your film module:

    import collage_fx as fx; from collage_fx import *
    fx.WORDS = json.load(open("src/words.json")); fx.TRACK = json.load(open("work/track.json")); fx.N_FRAMES = N

Contents: post() collage-only finishing · computer()/terminal()/draw_computer() 1981 PC with live screen ·
cut() sticker cut-outs · torn_band/news_page/paper_cloud/puff/film_strip/browser_card/ticket props ·
word_t/draw_text/draw_words/draw_label/typed/place/pop/tick/exit_scale helpers ·
rip_two() centre page rip · presenter_crop/split_progress/reveal/compose_split splits ·
page_over() full-page takeover · make_sunburst()/logo_reveal() reveal kit · mode_card() section cards.
"""
import json, math, numpy as np, cv2
from lib import *

WORDS = []          # [{"w","s","e"}] from tools/transcribe.py
TRACK = {"headx": [], "top": []}
N_FRAMES = 0

def headx(t):
    if not TRACK["headx"]: return W / 2
    i = int(clamp(round(t * FPS), 0, len(TRACK["headx"]) - 1)); return TRACK["headx"][i]

# ───────────────────────── collage-only finishing (unchanged from the intro) ─────────────────────────
def post(img, frame, gmap):
    l = img @ np.float32([0.2126, 0.7152, 0.0722])
    bright = np.clip((l - 0.76) / 0.24, 0, 1)[..., None] * img
    small = cv2.resize(bright, (W // 4, H // 4), interpolation=cv2.INTER_AREA)
    small = cv2.GaussianBlur(small, (0, 0), 9) * 0.6 + cv2.GaussianBlur(small, (0, 0), 3) * 0.4
    bloom = cv2.resize(small, (W, H), interpolation=cv2.INTER_LINEAR)
    img = img + bloom * 0.26
    img = np.where(img > 0.85, 0.85 + (img - 0.85) / (1 + (img - 0.85) / 0.15), img)
    yy, xx = np.ogrid[0:H, 0:W]
    d = np.sqrt(((xx - W / 2) / (W / 2)) ** 2 * 0.9 + ((yy - H / 2) / (H / 2)) ** 2 * 0.6)
    img = img * (1 - 0.16 * np.clip((d - 0.55) / 0.6, 0, 1))[..., None]
    rng = np.random.default_rng(1000 + frame)
    g = rng.standard_normal((H, W)).astype(np.float32)
    g = cv2.GaussianBlur(g, (0, 0), 0.65) * 1.9
    gc = cv2.resize(rng.standard_normal((H // 3, W // 3)).astype(np.float32), (W, H), interpolation=cv2.INTER_CUBIC) * 0.35
    l2 = np.clip(img @ np.float32([0.2126, 0.7152, 0.0722]), 0, 1)
    wl = 0.35 + 0.65 * (1 - np.abs(l2 - 0.5) * 2) ** 0.7
    img = img + ((g + gc) * gmap * wl)[..., None]
    return np.clip(img, 0, 1)

# ───────────────────────── shared props (same recipes as the intro) ─────────────────────────
A = {}
SCREEN = (110, 27, 292, 149)          # screen glass of assets/cut/ibm1981.png (cut-out px)
TERM_BG = np.float32([0.035, 0.075, 0.05]); TERM_FG = (0.42, 1.0, 0.58)

def computer(height, seed):
    im = cv2.imread("assets/cut/ibm1981.png", cv2.IMREAD_UNCHANGED)
    spr, pad = cutout_sprite(im, height=height, seed=seed, rim=max(3, int(height * 0.022)))
    return spr, pad, height / im.shape[0]

def cut(name, seed, height=None, width=None, sticker=True, shadow=(7, 11, 12, 0.36)):
    return cutout_sprite(cv2.imread(f"assets/cut/{name}.png", cv2.IMREAD_UNCHANGED), height=height, width=width,
                         seed=seed, sticker=sticker, shadow=shadow)

def terminal(w, h, t, t0, lines, size, seed=0, bars=False, cps=26):
    img = np.zeros((h, w, 3), np.float32) + TERM_BG
    if bars:
        f = max(0, f12(t) - f12(t0)) if t >= t0 else -1
        rows = max(3, h // 9)
        for r in range(rows):
            n = f - r * 2 - int(hsh(seed, r) * 3)
            if n < 0: continue
            L = int(min(w * (0.35 + 0.5 * hsh(seed, r, 9)), 6 + n * 7))
            y = 5 + r * 9
            if y + 3 >= h: break
            img[y:y + 3, 5:5 + L] = TERM_FG
    else:
        if t >= t0:
            n = int((q12(t) - t0) * cps) + 1
            y = size * 1.05; last = ("", y)
            for ln in lines:
                if n <= 0: break
                sub = ln[:n]; n -= len(ln)
                if sub:
                    spr, pad, tw, asc = text_sprite(sub, F_MONO, size, TERM_FG)
                    blit(img, spr, size * 0.45 - pad, y - asc - pad)
                last = (sub, y)
                y += size * 1.25
            if (f12(t) // 3) % 2 == 0:
                cx = size * 0.45 + text_width(last[0], F_MONO, size) + 3
                img[int(max(0, last[1] - size * 0.75)):int(min(h, last[1] + 2)), int(cx):int(min(w, cx + size * 0.55))] = TERM_FG
    glow = cv2.GaussianBlur(img, (0, 0), max(1.5, h / 60))
    img = img + np.clip(glow - TERM_BG, 0, 1) * 0.7
    img[::3] *= 0.86
    yy, xx = np.mgrid[0:h, 0:w].astype(np.float32)
    v = 1 - 0.35 * (((xx / w - .5) * 2) ** 4 + ((yy / h - .5) * 2) ** 4)
    img = img * v[..., None]
    r = max(3, int(min(w, h) * 0.08))
    cm = np.zeros((h, w), np.uint8); cv2.rectangle(cm, (r, 0), (w - r, h), 1, -1); cv2.rectangle(cm, (0, r), (w, h - r), 1, -1)
    for cx, cy in [(r, r), (w - r - 1, r), (r, h - r - 1), (w - r - 1, h - r - 1)]: cv2.circle(cm, (cx, cy), r, 1, -1)
    a = cv2.GaussianBlur(cm.astype(np.float32), (3, 3), 0)
    return np.dstack([np.clip(img, 0, 1) * a[..., None], a])

def draw_computer(c, pc, x, y, t, s=1.0, rot=0.0, t0=None, lines=None, size=20, seed=0, bars=False):
    spr, pad, k = pc
    acx, acy = spr.shape[1] / 2, spr.shape[0] / 2
    blit(c, spr, x, y, s=s, rot=rot, ax=acx, ay=acy)
    if t0 is None: return
    sx0, sy0 = pad + SCREEN[0] * k + 2, pad + SCREEN[1] * k + 2
    sw, sh = int((SCREEN[2] - SCREEN[0]) * k) - 3, int((SCREEN[3] - SCREEN[1]) * k) - 3
    term = terminal(sw, sh, t, t0, lines or [], size, seed, bars)
    blit(c, term, x, y, s=s, rot=rot, ax=acx - sx0, ay=acy - sy0)

def torn_band(w, h, seed, base=PAPER, news=True, edges="tb", amp=10):
    face = paper_tex(h, w, seed, base).copy()
    if news:
        a = newsprint(h, w, seed, 18, 0.16, 4)
        face = face * (1 - a[..., None]) + np.float32(INK) * a[..., None]
    return torn_piece(face, seed=seed, amp=amp, rim=(4, 12), shadow=(4, 9, 16, 0.30), edges=edges)

def news_page(h, w, seed, cols):
    p = paper_tex(h, w, seed).copy(); a = newsprint(h, w, seed, 19, 0.11, cols)
    return p * (1 - a[..., None]) + np.float32(INK) * a[..., None]

def paper_cloud(cw, ch, seed):
    back = cloud_mask(cw, ch, seed, bumps=5)
    face = paper_tex(ch, cw, seed, PAPER_W).copy()
    yy = np.linspace(0, 1, ch, dtype=np.float32)[:, None, None]
    face = face * (1 - 0.10 * np.clip((yy - 0.55) / 0.45, 0, 1) * np.float32([1.0, 0.8, 0.45]))
    fw, fh = int(cw * 1.07), int(ch * 0.47)
    front = np.zeros((fh, fw), np.float32)
    cv2.ellipse(front, (fw // 2, int(fh * 0.63)), (int(fw * 0.47), int(fh * 0.34)), 0, 0, 360, 1, -1)
    for x0, r in [(0.17, 0.34), (0.36, 0.43), (0.56, 0.39), (0.77, 0.33)]:
        cv2.circle(front, (int(fw * x0), int(fh * 0.49)), int(fh * r), 1, -1)
    fface = paper_tex(fh, fw, seed + 30, PAPER_W).copy() * np.float32([0.985, 0.985, 0.99])
    return (torn_shape(back, face, seed=seed, amp=5, rim=(3, 8), shadow=(4, 8, 12, 0.30)),
            torn_shape(front, fface, seed=seed + 40, amp=4, rim=(2, 6), shadow=(2, 5, 8, 0.25)))

def puff(size, seed):
    m = cloud_mask(size, int(size * 0.7), seed, bumps=4)
    f = paper_tex(int(size * 0.7), size, seed, (0.80, 0.80, 0.79)).copy()     # grey smoke print so it reads on paper
    ht = halftone(f.shape[0], size, cell=7, angle=30, rmax=0.30)
    f = f * (1 - 0.30 * ht[..., None])
    return torn_shape(m, f, seed=seed, amp=3, rim=(2, 6), shadow=(3, 6, 8, 0.28))


def film_strip(w, h, seed):
    """paper film ribbon (vertical): dark base, sprocket holes, small green 'frames'. Long; cropped as it unspools."""
    base = paper_tex(h, w, seed, (0.16, 0.15, 0.14)).copy()
    hole = np.float32(PAPER_W)
    for y in range(10, h - 20, 34):
        cv2.rectangle(base, (8, y), (22, y + 16), hole.tolist(), -1)
        cv2.rectangle(base, (w - 23, y), (w - 9, y + 16), hole.tolist(), -1)
    fr_h = 92
    for k, y in enumerate(range(14, h - fr_h, fr_h + 14)):
        t = terminal(w - 64, fr_h, 99, 0, [], 12, seed=seed + k, bars=True)
        x0 = 32
        blit(base, t, x0, y)
    return base

def browser_card(w, h):
    """code-drawn generic paper 'browser window' (no real product UI)."""
    c = paper_tex(h, w, 611, PAPER_W).copy()
    ink = np.float32(INK).tolist()
    cv2.rectangle(c, (0, 0), (w, 42), (0.10, 0.09, 0.08), -1)
    for k in range(3): cv2.circle(c, (22 + k * 22, 21), 7, (0.94, 0.91, 0.85), -1)
    cv2.rectangle(c, (96, 9), (w - 18, 33), (0.94, 0.91, 0.85), -1)
    spr, pad, tw, asc = text_sprite("localhost", F_MONO, 19, INK)
    blit(c, spr, 108 - pad, 28 - asc - pad)
    yy = 64
    cv2.rectangle(c, (22, yy), (int(w * 0.62), yy + 22), (0.22, 0.21, 0.20), -1)
    cv2.rectangle(c, (22, yy + 36), (int(w * 0.45), yy + 48), (0.55, 0.53, 0.50), -1)
    bw = (w - 22 * 4) // 3
    for k in range(3):
        x0 = 22 + k * (bw + 22)
        ph = archival(np.ones((h - yy - 78, bw, 3), np.float32) * 0.6, warm=0.6)
        ht = halftone(ph.shape[0], bw, cell=6, angle=30, rmax=0.36)
        ph = ph * (1 - 0.35 * ht[..., None])
        c[yy + 62:yy + 62 + ph.shape[0], x0:x0 + bw] = ph
    return c

def ticket(w, h, seed):
    face = paper_tex(h, w, seed, PAPER_W).copy()
    # dashed perforation + empty check box on the right
    for y in range(14, h - 14, 18): cv2.line(face, (w - 150, y), (w - 150, y + 9), (0.55, 0.52, 0.48), 2)
    cv2.rectangle(face, (w - 108, h // 2 - 34), (w - 40, h // 2 + 34), (0.12, 0.11, 0.10), 4)
    return torn_piece(face, seed=seed, amp=6, rim=(3, 9), shadow=(7, 12, 16, 0.36))


# ───────────────────────── helpers ─────────────────────────
def word_t(w, after=0.0):
    for x in WORDS:
        if x["w"].strip(".,!?").lower() == w.lower() and x["s"] >= after: return x["s"]
    raise KeyError((w, after))

def draw_text(c, text, path, size, x, y, color, t, t0, align="left", shadow=None, soft=True, alpha=1.0):
    if t < t0: return 0
    spr, pad, tw, asc = text_sprite(text, path, size, color, shadow)
    if align == "right": x -= tw
    elif align == "center": x -= tw / 2
    if soft:
        k = soft_in(t, t0)
        blit(c, spr, x - pad, y - asc - pad + k["dy"] * size, alpha=k["op"] * alpha, blur=k["blur"])
    else:
        blit(c, spr, x - pad, y - asc - pad, alpha=alpha)
    return tw

def draw_words(c, words, path, size, x, y, color, t, align="left", shadow=None, gap=0.26, alpha=1.0):
    widths = [text_width(w[0], path, size) for w in words]; sp = size * gap
    total = sum(widths) + sp * (len(words) - 1)
    if align == "right": x -= total
    elif align == "center": x -= total / 2
    for (wd, w) in zip(words, widths):
        col = wd[2] if len(wd) > 2 else color
        draw_text(c, wd[0], path, size, x, y, col, t, wd[1], shadow=shadow, alpha=alpha); x += w + sp
    return total

def exit_scale(t, t_out):
    """paper exits on twos: shrink to nothing over 3 drawings (never a fade)."""
    if t_out is None or t < t_out: return 1.0
    f = f12(t) - f12(t_out); return [0.9, 0.6, 0.0][min(f, 2)]

def draw_label(c, text, size, x, y, t, t0, anchor="tl", rot=0.0, seed=0, t_out=None):
    st = slap(t, t0)
    if st is None: return
    s, r = st
    s *= exit_scale(t, t_out)
    if s <= 0: return
    spr, sp, bw, bh = label_box(text, size)
    ax = sp + (0 if anchor[1] == "l" else bw if anchor[1] == "r" else bw / 2)
    ay = sp + (0 if anchor[0] == "t" else bh / 2)
    bx, by = boil(t, seed, 0.8)
    blit(c, spr, x + bx, y + by, s=s, rot=r + rot, ax=ax, ay=ay)

def typed(c, text, size, x, y, color, t, t0, t1, caret=True, shadow=None):
    if t < t0: return
    tq = q12(t)
    n = int(clamp((tq - t0) / max(1e-3, t1 - t0)) * len(text) + 0.999) if tq >= t0 else 1
    n = max(1, min(len(text), n)); sub = text[:n]
    if sub.strip(): draw_text(c, sub, F_MONO, size, x, y, color, t, t0, shadow=shadow, soft=False)
    if caret and (t < t1 + 0.6) and (f12(t) // 4) % 2 == 0:
        cx = x + text_width(sub, F_MONO, size) + 4
        c[int(y - size * 0.72):int(y + size * 0.08), int(cx):int(cx + max(3, size * 0.07))] = color

def place(c, spr, x, y, t, t0, seed, rot=0.0, dist=1000, rot0=-7, t_out=None, s0=1.0, b=1.0):
    """drop-in on twos + boil + exit; sprite anchored at its centre. Returns (s, dy, r) or None."""
    d = drop(t, t0, dist=dist, rot0=rot0)
    if d is None: return None
    dy, r, s = d
    s *= exit_scale(t, t_out) * s0
    if s <= 0: return None
    bx, by = boil(t, seed, b)
    blit(c, spr, x + bx, y + dy + by, s=s, rot=rot + r, ax=spr.shape[1] / 2, ay=spr.shape[0] / 2)
    return s, dy, r, bx, by

def pop(t, t0):
    if t < t0: return 1.0
    f = f12(t) - f12(t0); return [1.07, 1.035, 1.0][min(f, 2)]

def tick(c, t, t0, cx, cy, size=1.0, width=11):
    if t < t0: return
    f = f12(t) - f12(t0); p = clamp((f + 1) / 2)
    pts = [(cx - 22 * size, cy), (cx - 4 * size, cy + 20 * size), (cx + 30 * size, cy - 32 * size)]
    seg = pts[:2] if p < 1 else pts
    ov = np.zeros(c.shape[:2], np.float32); cv2.polylines(ov, [np.int32(seg)], False, 1.0, width, cv2.LINE_AA)
    c[:] = c * (1 - ov[..., None]) + np.float32(RED) * ov[..., None]


RIP_D = [0, 34, 170, 470, 1000]
def rip_two(under, top, d, seeds=(41, 42)):
    """top page torn down the middle, its halves pulled d px apart over `under` (torn rims + shadows)."""
    if d <= 0: return top
    L = np.zeros_like(top); R = np.zeros_like(top); h = W // 2
    if d < h: L[:, :h - d] = top[:, d:h]; R[:, h + d:] = top[:, h:W - d]
    out = reveal(under, L, h - d, "r", seeds[0])
    return reveal(out, R, h + d, "l", seeds[1])


# ───────────────────────── splits / pages (intro recipes) ─────────────────────────
def presenter_crop(pw, t, width):
    hx = headx(t)
    x0 = int(round(clamp(hx - width / 2, 0, W - width)))
    return pw[:, x0:x0 + width]

def split_progress(t, t_in, t_out, dur=0.42):
    p_in = sine_io((t - t_in) / dur)
    p_out = sine_io((t - t_out) / dur) if t_out is not None else 0
    return clamp(p_in - p_out)

EDGE_S = 70; EDGE_PAD = 46
def edge_masks(side, seed):
    key = ("edge", side, seed)
    if key in A: return A[key]
    w = EDGE_PAD + EDGE_S; h = H
    yy, xx = np.mgrid[0:h, 0:w].astype(np.float32)
    d = xx - EDGE_PAD
    n1 = smooth_noise(h, 4, 46, seed, 4)[:, :1] * 9.0
    n2 = smooth_noise(h, 4, 30, seed + 7, 4)[:, :1] * 6.0
    rimw = 5 + 9 * (0.5 + 0.5 * np.tanh(smooth_noise(h, 4, 120, seed + 3, 2)[:, :1] * 1.6))
    paper_d = d + n1 + rimw
    fib = smooth_noise(h, w, 2.2, seed + 11, 1) * 2.2
    a_paper = np.clip((paper_d + fib) / 1.4, 0, 1)
    a_face = np.clip((d + n2 - 1.0) / 1.2, 0, 1) * (a_paper > 0.99)
    rim = np.float32(PAPER_W) * (1 + 0.02 * smooth_noise(h, w, 8, seed + 5, 2))[..., None]
    rim = rim * (1 - 0.06 * np.clip(1 - paper_d / 5, 0, 1))[..., None]
    sh = cv2.GaussianBlur(a_paper, (0, 0), 9) * 0.5
    if side == "r":
        a_paper, a_face, rim, sh = a_paper[:, ::-1], a_face[:, ::-1], rim[:, ::-1], sh[:, ::-1]
    A[key] = tuple(np.ascontiguousarray(x) for x in (a_paper, a_face, rim, sh))
    return A[key]

def reveal(under, content, x_edge, side, seed):
    out = under.copy()
    ap, af, rim, sh = edge_masks(side, seed)
    w = ap.shape[1]
    if side == "l":
        if x_edge + EDGE_S < W: out[:, max(0, x_edge + EDGE_S):] = content[:, max(0, x_edge + EDGE_S):]
        X0 = x_edge - EDGE_PAD
    else:
        if x_edge - EDGE_S > 0: out[:, :min(W, x_edge - EDGE_S)] = content[:, :min(W, x_edge - EDGE_S)]
        X0 = x_edge - EDGE_S
    a0, a1 = max(0, X0), min(W, X0 + w)
    if a1 <= a0: return out
    s0, s1 = a0 - X0, a1 - X0
    cc = content[:, a0:a1]; u = out[:, a0:a1]
    apx, afx, rx, shx = ap[:, s0:s1, None], af[:, s0:s1, None], rim[:, s0:s1], sh[:, s0:s1, None]
    u = u * (1 - shx)
    paper = rx * (1 - afx) + cc * afx
    out[:, a0:a1] = u * (1 - apx) + paper * apx
    return out

def compose_split(t, pw, insert, side, p, seed, gm, ref=None):
    iw = insert.shape[1]
    if ref is not None:
        r = np.zeros((H, W, 3), np.float32)
        if side == "right":
            e = int(round(W - iw * p)); pwid = min(W, e + EDGE_S)
            if pwid > 0: r[:, :pwid] = presenter_crop(ref[0], t, pwid)
        else:
            e = int(round(iw * p)); x0 = max(0, e - EDGE_S)
            if x0 < W: r[:, x0:] = presenter_crop(ref[0], t, W - x0)
        ref[0] = r
    content = np.zeros((H, W, 3), np.float32)
    if side == "right":
        edge = int(round(W - iw * p))
        under = np.zeros((H, W, 3), np.float32)
        pwid = min(W, edge + EDGE_S)
        if pwid > 0: under[:, :pwid] = presenter_crop(pw, t, pwid)
        content[:, edge:] = insert[:, :W - edge]
        gm[:, max(0, edge):] = 1.0
        return reveal(under, content, edge, "l", seed)
    else:
        edge = int(round(iw * p))
        under = np.zeros((H, W, 3), np.float32)
        x0 = max(0, edge - EDGE_S)
        if x0 < W: under[:, x0:] = presenter_crop(pw, t, W - x0)
        if edge > 0: content[:, :edge] = insert[:, iw - edge:]
        gm[:, :max(0, edge)] = 1.0
        return reveal(under, content, edge, "r", seed)


# ───────────────────────── full-page takeover (slides in from the right, out to the left) ─────────────────────────
def page_over(t, base, page, t_in, t_out, gm, dur=0.38):
    if t < t_in: return base
    if t < t_in + dur:
        p = cubic_io((t - t_in) / dur); x = int(round(W * (1 - p)))
        content = np.zeros_like(base); content[:, x:] = page[:, :W - x]
        gm[:, x:] = 1.0
        return reveal(base, content, x, "l", 91)
    if t_out is not None and t >= t_out:
        p = cubic_io((t - t_out) / dur); x = int(round(W * (1 - p)))
        if x <= -EDGE_PAD: return base
        content = np.zeros_like(base); content[:, :max(0, x)] = page[:, W - max(0, x):]
        gm[:, :max(0, x)] = 1.0
        return reveal(base, content, x, "r", 92)
    gm[:] = 1.0
    return page

# ───────────────────────── reveal kit (sunburst + logo built from parts) ─────────────────────────
def make_sunburst(R=1500, rays=18, seed=703):
    """torn-paper sunburst sprite (premult RGBA, 2R square). Blit over a sky/page and rotate on twos."""
    m = np.zeros((2 * R, 2 * R), np.float32); step = 360 / rays
    for k in range(rays):
        a0 = math.radians(k * step); a1 = math.radians(k * step + step * 0.475)
        pts = np.int32([[R, R], [R + 2 * R * math.cos(a0), R + 2 * R * math.sin(a0)], [R + 2 * R * math.cos(a1), R + 2 * R * math.sin(a1)]])
        cv2.fillPoly(m, [pts], 1.0)
    cv2.circle(m, (R, R), 170, 0, -1)
    face = paper_tex(2 * R, 2 * R, seed, PAPER_W).copy()
    return torn_shape(m, face, seed=seed + 1, amp=5, rim=(3, 9), shadow=(6, 10, 14, 0.30))[0]

def sky_page(seed=0, name="sky1"):
    bg = cover_crop(load_rgb(f"assets/raw/{name}.jpg"), W, H, cx=0.5, cy=0.4) * 0.92 + 0.05
    return (bg * (1 - 0.05 * halftone(H, W, cell=9, angle=30, rmax=0.3)[..., None])).astype(np.float32)

def logo_reveal(c, t, t_rip, parts, cx, cy, t_lock=None, word=None, word_xy=None, t_word=None, fly=(-1, 1), gap=1):
    """Logo arrives part by part on twos (each part = sticker sprite on the SAME canvas so they align), flying in
    along `fly` (unit-ish direction it comes FROM), then an optional wordmark slaps on. Pops on t_lock."""
    lock = pop(t, t_lock) if t_lock is not None else 1.0
    for k, (sp, pd) in enumerate(parts):
        t0 = t_rip + (1 + k * gap) / 12
        if t < t0: continue
        g = f12(t) - f12(t0)
        off = [260, 90, -12, 0][min(g, 3)]; sc = [1.25, 1.08, 0.985, 1.0][min(g, 3)]
        bx, by = boil(t, 700 + k, 0.9)
        blit(c, sp, cx + fly[0] * off + bx, cy + fly[1] * off + by, s=sc * lock, ax=sp.shape[1] / 2, ay=sp.shape[0] / 2)
    if word is not None and t_word is not None:
        st = slap(t, t_word)
        if st is not None:
            s, r = st; sp, pd = word; bx, by = boil(t, 710, 0.8)
            blit(c, sp, word_xy[0] + bx, word_xy[1] + by, s=s * lock, rot=r * 0.6, ax=sp.shape[1] / 2, ay=sp.shape[0] / 2)

def mode_card(label, name, picture=None, cw=540, ch=700, seed=400, tagline=None):
    """torn paper card: black label top-left, a picture sprite, product name in the serif. picture=(sprite, x, y, rot)."""
    face = paper_tex(ch, cw, seed, PAPER_W).copy()
    if picture is not None:
        sp, x, y, r = picture; blit(face, sp, x, y, rot=r, ax=sp.shape[1] / 2, ay=sp.shape[0] / 2)
    spr, sp_, bw, bh = label_box(label, 50); blit(face, spr, 34 - sp_, 34 - sp_)
    draw_text(face, name, F_SERIF, 110 if not tagline else 86, 40, 630 if not tagline else 545, INK, 99, 0, soft=False)
    if tagline:
        msz = 30
        while max(text_width(l, F_MONO, msz) for l in tagline) > cw - 80: msz -= 1
        for j, l in enumerate(tagline): draw_text(face, l, F_MONO, msz, 42, 605 + j * 42, (0.22, 0.21, 0.2), 99, 0, soft=False)
    return torn_piece(face, seed=seed + 10, amp=7, rim=(3, 10), shadow=(8, 13, 18, 0.36))

def collage_finish(i, out, ref, gm):
    """apply grain/bloom/vignette ONLY where graphics touched the frame (gm = full pages/inserts)."""
    diff = np.abs(out - ref).max(-1)
    cm = np.maximum(gm, np.clip((diff - 1.5 / 255) * 120, 0, 1))
    if cm.max() <= 0: return None
    gmap = 0.020 + 0.022 * cv2.GaussianBlur(gm, (0, 0), 6)
    lk = post(out, i, gmap)
    return out * (1 - cm[..., None]) + lk * cm[..., None]
