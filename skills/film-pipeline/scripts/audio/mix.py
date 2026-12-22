#!/usr/bin/env python3
"""Mix music, voice-over and effects from a JSON spec into a mastered WAV of exactly the picture's length.

usage: mix.py SPEC.json OUT.wav

SPEC = {
  "duration": 50.0,                                    # seconds: the picture's length (the mix is cut to it)
  "music": {"file": "music/score.wav", "gain_db": -1.5, "at": 0},
  "vo":    {"file": "vo/vo_timeline.wav", "gain_db": 0, "at": 0, "duck_db": 6},   # music ducks under the voice
  "sfx":   [{"file": "sfx/whoosh.wav", "at": 3.45, "gain_db": -8}, …],             # "at" = where the file starts
  "lufs": -14, "true_peak": -1                         # loudness target, checked after mastering
}
Paths are relative to the spec file. Every input is resampled to 48 kHz stereo. An effect whose peak sits
p seconds into its file and must land on a cut at t starts at t - p. Output: 48 kHz, 24-bit WAV, measured
again after mastering (printed). Mux it with:  ffmpeg -i picture.mp4 -i OUT.wav -map 0:v -map 1:a -c:v copy -c:a aac -b:a 320k final.mp4
"""
import json
import re
import subprocess
import sys
from pathlib import Path


def run(cmd):
    r = subprocess.run(cmd, capture_output=True, text=True)
    if r.returncode:
        sys.exit(f"ffmpeg failed:\n{r.stderr[-3000:]}")
    return r.stderr


def main():
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    spec_path, out = Path(sys.argv[1]), Path(sys.argv[2])
    spec = json.loads(spec_path.read_text())
    base = spec_path.parent
    dur = float(spec["duration"])
    inputs, chains, labels = [], [], []

    def add(item, tag):
        k = len(inputs) // 2
        inputs.extend(["-i", str((base / item["file"]).resolve())])
        ms = max(0, round(float(item.get("at", 0)) * 1000))
        chains.append(f"[{k}:a]aresample=48000,aformat=sample_fmts=fltp:channel_layouts=stereo,"
                      f"volume={float(item.get('gain_db', 0))}dB,adelay={ms}|{ms},apad=whole_dur={dur}[{tag}]")
        return tag

    music = add(spec["music"], "m0") if spec.get("music") else None
    vo = add(spec["vo"], "v0") if spec.get("vo") else None
    for i, s in enumerate(spec.get("sfx", [])):
        labels.append(f"[{add(s, f's{i}')}]")
    if music and vo:
        duck = float(spec["vo"].get("duck_db", 6))
        ratio = max(1.5, 10 ** (duck / 20) * 1.5)
        chains.append("[v0]asplit=2[vo][vk]")
        chains.append(f"[m0][vk]sidechaincompress=threshold=0.03:ratio={ratio:.1f}:attack=20:release=400[m]")
        labels = ["[m]", "[vo]"] + labels
    elif music:
        labels = ["[m0]"] + labels
    elif vo:
        labels = ["[v0]"] + labels
    if not labels:
        sys.exit("nothing to mix: give music, vo or sfx")
    chains.append("".join(labels) + f"amix=inputs={len(labels)}:normalize=0:duration=longest,"
                  f"atrim=0:{dur},alimiter=limit=0.95:level=false[mix]")
    raw = out.with_suffix(".premaster.wav")
    run(["ffmpeg", "-v", "error", "-y", *inputs, "-filter_complex", ";".join(chains), "-map", "[mix]",
         "-ar", "48000", "-c:a", "pcm_f32le", str(raw)])
    lufs, tp = float(spec.get("lufs", -14)), float(spec.get("true_peak", -1))
    # mastering: a plain gain to the target loudness, then a true-peak limiter (4x oversampled), measured again
    # with EBU R128 and corrected until it is within 0.3 LU; loudnorm's own estimate missed by 0.7 LU before
    i0, p0 = measure(raw)
    gain, lim = lufs - i0, 10 ** ((tp - 0.2) / 20)
    for _ in range(4):
        run(["ffmpeg", "-v", "error", "-y", "-i", str(raw), "-af",
             f"volume={gain:.2f}dB,aresample=192000,alimiter=limit={lim:.4f}:attack=1:release=60:level=false,aresample=48000",
             "-c:a", "pcm_s24le", "-t", str(dur), str(out)])
        i1, p1 = measure(out)
        if abs(i1 - lufs) <= 0.3 and p1 <= tp + 0.05:
            break
        gain += lufs - i1
    raw.unlink()
    ok = abs(i1 - lufs) <= 0.3 and p1 <= tp + 0.05
    print(f"{out}: {dur} s, {i1:.1f} LUFS, true peak {p1:.1f} dBTP (target {lufs} LUFS / {tp} dBTP; "
          f"premaster {i0:.1f} LUFS / {p0:.1f} dBTP, gain {gain:+.1f} dB){'' if ok else '  <- MISSED the target: the limiter is eating loudness; lower the music or effects peaks'}")
    sys.exit(0 if ok else 1)


def measure(path):
    """Integrated loudness (LUFS) and true peak (dBTP), as EBU R128 measures them."""
    err = run(["ffmpeg", "-hide_banner", "-nostats", "-i", str(path), "-af", "ebur128=peak=true", "-f", "null", "-"])
    s = err[err.rfind("Summary:"):]
    i = re.search(r"I:\s+(-?[\d.]+) LUFS", s)
    p = re.search(r"Peak:\s+(-?[\d.]+|-inf) dBFS", s)
    return float(i.group(1)) if i else -70.0, float(p.group(1)) if p and p.group(1) != "-inf" else -99.0


if __name__ == "__main__":
    main()
