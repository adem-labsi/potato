#!/usr/bin/env python3
"""Find jumps (pops, missing frames, camera snaps) and frozen stretches in a frame folder or a video.

usage: jump_scan.py SRC [--cuts 0,144,288] [--k 6] [--freeze 0.0005] [--min-run 12] [--fps 25]

Every frame is reduced to 320x180 grey; the mean absolute difference between consecutive frames is compared
with the median + k x MAD of the whole sequence. Flags next to a known cut (--cuts, frame numbers, +-1) are
expected and reported as such; the others need a look. Runs of at least --min-run frames whose difference
stays under --freeze (on a 0-1 scale) are reported as frozen: fine for holds and fades, a fault otherwise.
The default (0.0005) separates a real freeze (0 for rendered frames, under 0.0003 after compression) from slow
motion (about 0.0017 in a test).
"""
import argparse
import json
import re
import subprocess
from pathlib import Path

import numpy as np
from PIL import Image

W, H = 320, 180


def from_dir(d):
    files = {}
    for f in Path(d).iterdir():
        m = re.search(r"(\d+)(?=\.[^.]+$)", f.name)
        if m and f.suffix.lower() in (".png", ".jpg", ".jpeg", ".tif", ".tiff", ".webp"):
            files[int(m.group(1))] = f
    nums = sorted(files)
    for n in nums:
        with Image.open(files[n]) as im:
            yield n, np.asarray(im.convert("L").resize((W, H), Image.BILINEAR), np.float32) / 255


def from_video(p):
    proc = subprocess.Popen(["ffmpeg", "-v", "error", "-i", str(p), "-vf", f"scale={W}:{H}", "-f", "rawvideo",
                             "-pix_fmt", "gray", "-"], stdout=subprocess.PIPE)
    n = 0
    while True:
        b = proc.stdout.read(W * H)
        if len(b) < W * H:
            break
        yield n, np.frombuffer(b, np.uint8).reshape(H, W).astype(np.float32) / 255
        n += 1
    proc.wait()


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("src", type=Path)
    ap.add_argument("--cuts", default="", help="frame numbers of intended cuts, comma separated")
    ap.add_argument("--k", type=float, default=6, help="threshold = median + k x MAD (default 6)")
    ap.add_argument("--freeze", type=float, default=0.0005, help="difference under which a frame counts as frozen")
    ap.add_argument("--min-run", type=int, default=12, help="frozen frames in a row before it is reported")
    ap.add_argument("--fps", type=float, default=25)
    ap.add_argument("--json", type=Path)
    a = ap.parse_args()
    cuts = {int(c) for c in a.cuts.split(",") if c.strip()}
    nums, diffs, prev = [], [], None
    for n, g in (from_dir(a.src) if a.src.is_dir() else from_video(a.src)):
        if prev is not None:
            nums.append(n)
            diffs.append(float(np.abs(g - prev).mean()))
        prev = g
    if not diffs:
        raise SystemExit("fewer than two frames")
    d = np.array(diffs)
    med = float(np.median(d))
    mad = float(np.median(np.abs(d - med))) or 1e-6
    thr = med + a.k * mad
    jumps = [(n, v) for n, v in zip(nums, d) if v > thr]
    runs, s = [], None
    for i, v in enumerate(list(d) + [1.0]):
        if v < a.freeze and s is None:
            s = i
        elif v >= a.freeze and s is not None:
            if i - s >= a.min_run:
                runs.append((nums[s] - 1, nums[i - 1]))
            s = None
    print(f"{len(d) + 1} frames · median diff {med:.4f} · MAD {mad:.4f} · threshold {thr:.4f}")
    for n, v in jumps:
        near = any(abs(n - c) <= 1 for c in cuts)
        print(f"  jump at frame {n} ({n / a.fps:.2f} s): {v:.4f} {'(at a cut)' if near else '<- check'}")
    for s0, s1 in runs:
        print(f"  frozen frames {s0}-{s1} ({(s1 - s0 + 1) / a.fps:.1f} s): a hold or fade? otherwise a fault")
    if not jumps and not runs:
        print("  no jumps, no frozen stretches")
    if a.json:
        a.json.write_text(json.dumps({"threshold": thr, "jumps": jumps, "frozen": runs, "diffs": dict(zip(nums, diffs))}))


if __name__ == "__main__":
    main()
