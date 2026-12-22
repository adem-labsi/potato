#!/usr/bin/env python3
"""Contact sheet of a frame folder or a video: evenly spaced frames on a labelled grid, to review a shot at a glance.

usage: contact_sheet.py SRC [--out sheet.jpg] [--n 12] [--cols 4] [--width 2400] [--frames 0,40,96] [--fps 24] [--title TEXT]

SRC is a folder of frames (sorted by the number in their names) or a video file. Each tile is labelled with
the frame number, and the timecode for a video or when --fps gives the frame folder's rate. Transparent frames (RGBA titles) are shown over a grey checkerboard so the
alpha is visible. Look at several sheets across a shot: the first frames often have a different camera.
"""
import argparse
import json
import re
import subprocess
from io import BytesIO
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont


def tc(i, fps):
    s = i / fps
    return f"{int(s // 60):02d}:{s % 60:05.2f}"


def checker(w, h, n=16):
    im = Image.new("RGB", (w, h), (90, 90, 90))
    d = ImageDraw.Draw(im)
    for y in range(0, h, n):
        for x in range((y // n) % 2 * n, w, 2 * n):
            d.rectangle([x, y, x + n - 1, y + n - 1], fill=(120, 120, 120))
    return im


def flat(im, w, h):
    im = im.convert("RGBA").resize((w, h), Image.LANCZOS)
    bg = checker(w, h)
    bg.paste(im, (0, 0), im)
    return bg


def video_info(p):
    r = subprocess.run(["ffprobe", "-v", "error", "-select_streams", "v:0", "-show_entries",
                        "stream=r_frame_rate,nb_frames:format=duration", "-of", "json", str(p)],
                       capture_output=True, text=True, check=True)
    j = json.loads(r.stdout)
    num, den = j["streams"][0]["r_frame_rate"].split("/")
    fps = float(num) / float(den)
    dur = float(j["format"]["duration"])
    return fps, int(j["streams"][0].get("nb_frames") or round(dur * fps))


def video_frame(p, i, fps):
    r = subprocess.run(["ffmpeg", "-v", "error", "-ss", f"{i / fps:.4f}", "-i", str(p), "-frames:v", "1",
                        "-f", "image2pipe", "-c:v", "png", "-"], capture_output=True, check=True)
    return Image.open(BytesIO(r.stdout))


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("src", type=Path)
    ap.add_argument("--out", type=Path)
    ap.add_argument("--n", type=int, default=12, help="number of tiles (default 12)")
    ap.add_argument("--cols", type=int, default=4)
    ap.add_argument("--width", type=int, default=2400, help="sheet width in pixels")
    ap.add_argument("--frames", help="exact frame numbers, comma separated (instead of --n evenly spaced)")
    ap.add_argument("--fps", type=float, help="frame rate of a frame folder, for timecodes (a video gives its own)")
    ap.add_argument("--title", help="text in the sheet's header")
    a = ap.parse_args()

    if a.src.is_dir():
        files = {}
        for f in a.src.iterdir():
            m = re.search(r"(\d+)(?=\.[^.]+$)", f.name)
            if m and f.suffix.lower() in (".png", ".jpg", ".jpeg", ".tif", ".tiff", ".webp"):
                files[int(m.group(1))] = f
        if not files:
            raise SystemExit(f"no frames in {a.src}")
        nums = sorted(files)
        fps, count = a.fps, len(nums)
        get = lambda i: Image.open(files[i])
    else:
        fps, count = video_info(a.src)
        nums = list(range(count))
        get = lambda i: video_frame(a.src, i, fps)

    if a.frames:
        pick = [int(x) for x in a.frames.split(",")]
    else:
        n = min(a.n, len(nums))
        pick = [nums[round(k * (len(nums) - 1) / max(n - 1, 1))] for k in range(n)]
    cols = min(a.cols, len(pick))
    rows = -(-len(pick) // cols)
    tw = a.width // cols
    first = get(pick[0])
    th = round(tw * first.height / first.width)
    head = 40
    sheet = Image.new("RGB", (cols * tw, rows * th + head), (16, 16, 16))
    d = ImageDraw.Draw(sheet)
    try:
        font = ImageFont.truetype("DejaVuSans.ttf", 18)
        big = ImageFont.truetype("DejaVuSans-Bold.ttf", 22)
    except OSError:
        font = big = ImageFont.load_default()
    d.text((10, 8), a.title or f"{a.src.name}  ·  {count} frames" + (f"  ·  {fps:g} fps" if fps else ""), fill=(235, 235, 235), font=big)
    for k, i in enumerate(pick):
        x, y = (k % cols) * tw, (k // cols) * th + head
        sheet.paste(flat(first if k == 0 else get(i), tw, th), (x, y))
        label = f"f{i}  {tc(i, fps)}" if fps else f"f{i}"
        d.rectangle([x, y, x + 12 + 11 * len(label), y + 26], fill=(0, 0, 0))
        d.text((x + 6, y + 3), label, fill=(255, 230, 0), font=font)
    out = a.out or (a.src.parent / f"{a.src.stem}_sheet.jpg" if not a.src.is_dir() else a.src.parent / f"{a.src.name}_sheet.jpg")
    sheet.save(out, quality=88)
    print(out)


if __name__ == "__main__":
    main()
