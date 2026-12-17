"""Frame and matte I/O shared by stills.py, render.py and tools/matte.py. ffmpeg only.

Colour: decode BT.709 limited range -> full-range RGB, encode back to BT.709 limited. Source pixels outside the
glass go back into the encoder untouched.
"""
import importlib
import os
import subprocess
import sys

import numpy as np
from PIL import Image

KIT = os.path.dirname(os.path.abspath(__file__))
DEC = "scale=in_color_matrix=bt709:in_range=tv:out_range=full:flags=accurate_rnd+full_chroma_int+bicubic"
ENC = "scale=out_color_matrix=bt709:out_range=tv:flags=accurate_rnd+full_chroma_int+bicubic"
MATTE_DIR = os.environ.get("LG_MATTE", os.path.join(KIT, "work", "matte"))


def load_film(name):
    sys.path.insert(0, KIT)
    sys.path.insert(0, os.path.join(KIT, "examples"))
    sys.path.insert(0, os.path.join(KIT, "films"))
    return importlib.import_module(name)


def probe(path):
    sys.path.insert(0, os.path.join(KIT, "tools"))
    from probe import probe as p
    return p(path)


def rate(fps):
    """ffmpeg frame-rate string for an fps read by probe ("29.97" -> "30000/1001")."""
    return {"23.98": "24000/1001", "23.976": "24000/1001", "29.97": "30000/1001", "59.94": "60000/1001"}.get(str(fps), str(fps))


def frames(src, first, count, w, h):
    """Yield `count` RGB frames starting at SOURCE frame index `first` (frame-exact via the trim filter)."""
    dec = subprocess.Popen(["ffmpeg", "-v", "error", "-i", src, "-vf",
                            f"trim=start_frame={first}:end_frame={first + count},setpts=PTS-STARTPTS,{DEC}",
                            "-f", "rawvideo", "-pix_fmt", "rgb24", "-"], stdout=subprocess.PIPE)
    for _ in range(count):
        b = dec.stdout.read(w * h * 3)
        if len(b) < w * h * 3:
            break
        yield np.frombuffer(b, np.uint8).reshape(h, w, 3)
    dec.stdout.close()
    dec.wait()


def frame_at(src, idx, w, h):
    """One SOURCE frame by index. Seeks to 2 s before, then trims, so it stays frame-exact and fast."""
    pre = max(0, idx - 60)
    fps = float(probe(src)["fps"])
    dec = subprocess.run(["ffmpeg", "-v", "error", "-ss", f"{pre / fps:.4f}", "-i", src, "-vf",
                          f"trim=start_frame={idx - pre}:end_frame={idx - pre + 1},setpts=PTS-STARTPTS,{DEC}",
                          "-frames:v", "1", "-f", "rawvideo", "-pix_fmt", "rgb24", "-"], capture_output=True).stdout
    return np.frombuffer(dec, np.uint8).reshape(h, w, 3)


_mcache = {}


def matte(src_idx, smooth=1):
    """Person matte for a SOURCE frame (float32 HxWx1, 1 = presenter), averaged with +-smooth neighbours to
    stop edge shimmer. Returns None if the matte files are missing (behind-him placement then has to be skipped)."""
    acc, n = None, 0
    for k in range(src_idx - smooth, src_idx + smooth + 1):
        p = os.path.join(MATTE_DIR, f"{k:06d}.png")
        if k not in _mcache:
            _mcache[k] = np.asarray(Image.open(p), np.float32) / 255.0 if os.path.exists(p) else None
            if len(_mcache) > 16:
                _mcache.pop(min(_mcache))
        m = _mcache[k]
        if m is None:
            continue
        acc = m if acc is None else acc + m
        n += 1
    if acc is None:
        return None
    m = acc / n
    m = np.clip((m - 0.15) / 0.7, 0, 1)      # firm up the edge a little
    return m[..., None]
