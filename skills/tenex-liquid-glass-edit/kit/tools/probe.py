"""Size, frame rate and frame count using ffmpeg only (no ffprobe needed):  python3 tools/probe.py <video>"""
import re
import subprocess
import sys


def probe(path):
    err = subprocess.run(["ffmpeg", "-hide_banner", "-i", path, "-map", "0:v:0", "-c", "copy", "-f", "null", "-"],
                         capture_output=True, text=True).stderr
    v = re.search(r"Stream #0.*Video:.*?(\d{3,5})x(\d{3,5}).*?([\d.]+) fps", err)
    frames = re.findall(r"frame=\s*(\d+)", err)
    return {"width": int(v.group(1)), "height": int(v.group(2)), "fps": v.group(3),
            "frames": int(frames[-1]) if frames else None, "has_audio": "Audio:" in err}


if __name__ == "__main__":
    print(probe(sys.argv[1]))
