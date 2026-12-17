"""Render the local 1080p SDR clip with the adjacent scene.py."""
import argparse
from fractions import Fraction
import os
from pathlib import Path
import subprocess
import tempfile

import cv2
import numpy as np
from PIL import Image
from scene import draw

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--still", type=float, help="Preview the frame at this time in seconds")
    args = parser.parse_args()
    source, output = args.source.resolve(strict=True), args.output.absolute()
    expected = ".png" if args.still is not None else ".mp4"
    if output.exists() or output.suffix.lower() != expected:
        parser.error(f"Use a new {expected} output filename.")
    if source.suffix.lower() not in {".mp4", ".mov"} or not source.is_file():
        parser.error("Choose a local MP4 or MOV file.")
    os.chdir(Path(__file__).resolve().parent)
    cap = cv2.VideoCapture(str(source))
    width = int(cap.get(cv2.CAP_PROP_FRAME_WIDTH))
    height = int(cap.get(cv2.CAP_PROP_FRAME_HEIGHT))
    fps = cap.get(cv2.CAP_PROP_FPS)
    frames = int(cap.get(cv2.CAP_PROP_FRAME_COUNT))
    if (width, height) != (1920, 1080) or frames < 1 or fps <= 0:
        parser.error("The starter requires a decodable 1920 x 1080 constant-rate SDR clip.")
    rate = Fraction(fps).limit_denominator(1001)
    try:
        if args.still is not None:
            index = round(args.still * fps)
            if not 0 <= index < frames:
                parser.error("Preview time falls outside the clip.")
            cap.set(cv2.CAP_PROP_POS_FRAMES, index)
            ok, frame = cap.read()
            if not ok:
                raise ValueError("Could not decode the preview frame.")
            img = Image.fromarray(draw(cv2.cvtColor(frame, cv2.COLOR_BGR2RGB), index / fps))
            with output.open("xb") as f:
                img.save(f, format="PNG")
            return
        with tempfile.TemporaryDirectory(dir=output.parent) as tmp:
            candidate = Path(tmp) / "render.mp4"
            cmd = ["ffmpeg", "-nostdin", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "rgb24",
                   "-s", "1920x1080", "-r", str(rate), "-i", "pipe:0", "-i", str(source),
                   "-map", "0:v:0", "-map", "1:a:0?", "-map_metadata", "-1", "-map_chapters", "-1",
                   "-c:v", "libx264", "-crf", "17", "-pix_fmt", "yuv420p", "-vf",
                   "scale=out_color_matrix=bt709:out_range=tv", "-colorspace", "bt709",
                   "-color_primaries", "bt709", "-color_trc", "bt709", "-c:a", "copy",
                   "-movflags", "+faststart", str(candidate)]
            with subprocess.Popen(cmd, stdin=subprocess.PIPE) as enc:
                try:
                    count = 0
                    while True:
                        ok, frame = cap.read()
                        if not ok:
                            break
                        rgb = draw(cv2.cvtColor(frame, cv2.COLOR_BGR2RGB), count / fps)
                        enc.stdin.write(np.ascontiguousarray(rgb, dtype=np.uint8).tobytes())
                        count += 1
                finally:
                    enc.stdin.close()
                if enc.wait() or count != frames:
                    raise RuntimeError(f"Incomplete render ({count} of {frames} frames).")
            os.link(candidate, output)
    finally:
        cap.release()

if __name__ == "__main__":
    main()
