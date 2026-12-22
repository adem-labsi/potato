#!/usr/bin/env python3
"""Check rendered frame folders before you assemble: gaps, unreadable or suspiciously small frames, extras.

usage:
  frame_audit.py DIR --expect N [--start 0] [--min-kb 100]
  frame_audit.py ROOT --shots shots.json [--min-kb 100]     shots.json = {"p01": 144, "p02": 96, …} (frames per shot)

Frame numbers are the last group of digits in each file name (0001.png, shot_0001.png, f_0001.exr). Every
frame is opened and fully decoded (PNG/JPEG/TIFF/WebP); EXR files are only size-checked. Frames at or past
the expected count are listed as extras: harmless when a shot was shortened, so they are not errors.
Exit code 1 when a shot has gaps or bad frames. Add --json FILE for a machine-readable report.
"""
import argparse
import json
import re
import sys
from pathlib import Path

from PIL import Image

IMG = {".png", ".jpg", ".jpeg", ".tif", ".tiff", ".webp", ".exr", ".bmp"}


def audit(d: Path, expect: int, start: int, min_kb: float):
    frames = {}
    if d.is_dir():
        for f in d.iterdir():
            m = re.search(r"(\d+)(?=\.[^.]+$)", f.name)
            if m and f.suffix.lower() in IMG and not f.name.startswith("."):
                frames[int(m.group(1))] = f
    want = range(start, start + expect)
    gaps = [n for n in want if n not in frames]
    extra = sorted(n for n in frames if n not in want)
    small, bad = [], []
    for n in want:
        f = frames.get(n)
        if not f:
            continue
        if f.stat().st_size < min_kb * 1024:
            small.append(n)
        if f.suffix.lower() == ".exr":
            continue
        try:
            with Image.open(f) as im:
                im.verify()
            with Image.open(f) as im:
                im.load()
        except Exception as e:  # truncated or corrupt file
            bad.append((n, str(e)[:80]))
    return {"dir": str(d), "expected": expect, "present": expect - len(gaps), "gaps": gaps, "extra": extra,
            "small": small, "bad": bad, "ok": not gaps and not bad}


def ranges(ns):
    out, s = [], None
    for i, n in enumerate(ns):
        if s is None:
            s = n
        if i + 1 == len(ns) or ns[i + 1] != n + 1:
            out.append(f"{s}" if s == n else f"{s}-{n}")
            s = None
    return ", ".join(out)


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("dir", type=Path)
    ap.add_argument("--expect", type=int, help="number of frames the edit uses")
    ap.add_argument("--start", type=int, default=0, help="first frame number (default 0)")
    ap.add_argument("--shots", type=Path, help="JSON {shot folder: frame count} under DIR")
    ap.add_argument("--min-kb", type=float, default=100, help="flag frames smaller than this (default 100)")
    ap.add_argument("--json", type=Path, help="also write the report as JSON")
    a = ap.parse_args()
    if a.shots:
        shots = json.loads(a.shots.read_text())
        reports = [dict(audit(a.dir / k, int(v), a.start, a.min_kb), shot=k) for k, v in shots.items()]
    elif a.expect:
        reports = [dict(audit(a.dir, a.expect, a.start, a.min_kb), shot=a.dir.name)]
    else:
        ap.error("give --expect N or --shots FILE")
    total = sum(r["expected"] for r in reports)
    have = sum(r["present"] for r in reports)
    for r in reports:
        line = f"{r['shot']:<14} {r['present']:>5}/{r['expected']:<5} {'OK ' if r['ok'] else 'BAD'}"
        if r["gaps"]:
            line += f"  missing: {ranges(r['gaps'])}"
        if r["bad"]:
            line += f"  unreadable: {', '.join(str(n) for n, _ in r['bad'])}"
        if r["small"]:
            line += f"  small (<{a.min_kb:g} KB): {ranges(r['small'])}"
        if r["extra"]:
            line += f"  extra beyond the edit: {len(r['extra'])}"
        print(line)
    print(f"total {have}/{total} frames, {sum(not r['ok'] for r in reports)} shot(s) with problems")
    if a.json:
        a.json.write_text(json.dumps(reports, indent=1))
    sys.exit(0 if all(r["ok"] for r in reports) else 1)


if __name__ == "__main__":
    main()
