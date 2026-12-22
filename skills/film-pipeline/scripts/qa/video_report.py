#!/usr/bin/env python3
"""Final-file check: what a deliverable really is, before you call it done.

usage: video_report.py FILE [--duration S] [--fps F] [--size 1920x1080] [--lufs -14] [--json FILE]

Reports container, video (codec, size, fps, frame count, pixel format, colour tags) and audio (codec, rate,
channels, duration), the picture/sound length difference, integrated loudness (LUFS) and true peak, black
stretches and frozen stretches. With expectations given, prints PASS/FAIL per item and exits 1 on a failure.
Loudness targets used so far: -14 LUFS integrated, true peak at or under -1 dBTP.
"""
import argparse
import json
import re
import subprocess
import sys


def probe(path):
    r = subprocess.run(["ffprobe", "-v", "error", "-count_packets", "-show_streams", "-show_format", "-of", "json",
                        str(path)], capture_output=True, text=True, check=True)
    return json.loads(r.stdout)


def scan(path, has_audio):
    """One decoding pass: black and frozen stretches, loudness."""
    cmd = ["ffmpeg", "-hide_banner", "-nostats", "-i", str(path), "-map", "0:v:0",
           "-vf", "blackdetect=d=0.4:pix_th=0.08,freezedetect=n=0.001:d=1.5"]
    if has_audio:
        cmd += ["-map", "0:a:0", "-af", "ebur128=peak=true"]
    cmd += ["-f", "null", "-"]
    err = subprocess.run(cmd, capture_output=True, text=True).stderr
    black = [(float(a), float(b)) for a, b in re.findall(r"black_start:([\d.]+) black_end:([\d.]+)", err)]
    fs = [float(x) for x in re.findall(r"freeze_start: ([\d.]+)", err)]
    fe = [float(x) for x in re.findall(r"freeze_end: ([\d.]+)", err)]
    frozen = list(zip(fs, fe + [None] * (len(fs) - len(fe))))
    summary = err[err.rfind("Summary:"):] if "Summary:" in err else ""
    lufs = re.search(r"I:\s+(-?[\d.]+) LUFS", summary)
    peak = re.search(r"Peak:\s+(-?[\d.]+|-inf) dBFS", summary)
    lra = re.search(r"LRA:\s+([\d.]+) LU", summary)
    return {"black": black, "frozen": frozen,
            "lufs": float(lufs.group(1)) if lufs else None,
            "true_peak": float(peak.group(1)) if peak and peak.group(1) != "-inf" else None,
            "lra": float(lra.group(1)) if lra else None}


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("file")
    ap.add_argument("--duration", type=float, help="expected length in seconds")
    ap.add_argument("--fps", type=float)
    ap.add_argument("--size", help="expected WIDTHxHEIGHT")
    ap.add_argument("--lufs", type=float, help="expected integrated loudness (+-1 LU)")
    ap.add_argument("--json")
    a = ap.parse_args()

    j = probe(a.file)
    v = next((s for s in j["streams"] if s["codec_type"] == "video"), None)
    au = next((s for s in j["streams"] if s["codec_type"] == "audio"), None)
    fmt = j["format"]
    rep = {"file": a.file, "container": fmt.get("format_name"), "duration": float(fmt.get("duration", 0)),
           "size_mb": round(int(fmt.get("size", 0)) / 1e6, 2), "bitrate_kbps": round(int(fmt.get("bit_rate", 0)) / 1e3)}
    if v:
        n, d = v["r_frame_rate"].split("/")
        rep["video"] = {"codec": v["codec_name"], "profile": v.get("profile"), "width": v["width"], "height": v["height"],
                        "fps": round(float(n) / float(d), 3), "frames": int(v.get("nb_read_packets") or 0),
                        "pix_fmt": v.get("pix_fmt"), "duration": float(v.get("duration") or rep["duration"]),
                        "color": "/".join(str(v.get(k, "?")) for k in ("color_space", "color_primaries", "color_transfer"))}
    if au:
        rep["audio"] = {"codec": au["codec_name"], "rate": int(au["sample_rate"]), "channels": au["channels"],
                        "duration": float(au.get("duration") or 0), "bitrate_kbps": round(int(au.get("bit_rate") or 0) / 1e3)}
    rep.update(scan(a.file, au is not None))

    vv, aa = rep.get("video"), rep.get("audio")
    print(f"{a.file}: {rep['container']}, {rep['duration']:.3f} s, {rep['size_mb']} MB, {rep['bitrate_kbps']} kb/s")
    if vv:
        print(f"  video: {vv['codec']} {vv['profile'] or ''} {vv['width']}x{vv['height']} {vv['fps']} fps, {vv['frames']} frames, "
              f"{vv['pix_fmt']}, colour {vv['color']}")
    else:
        print("  video: none")
    if aa:
        print(f"  audio: {aa['codec']} {aa['rate']} Hz {aa['channels']} ch {aa['bitrate_kbps']} kb/s, {aa['duration']:.3f} s"
              f" · loudness {rep['lufs']} LUFS, true peak {rep['true_peak']} dBTP, LRA {rep['lra']} LU")
    else:
        print("  audio: none")
    if vv and aa and vv["fps"]:
        gap = aa["duration"] - vv["duration"]
        print(f"  picture vs sound: {gap:+.3f} s ({gap * vv['fps']:+.1f} frames)")
    for s, e in rep["black"]:
        print(f"  black {s:.2f}-{e:.2f} s")
    for s, e in rep["frozen"]:
        print(f"  frozen {s:.2f}-{'end' if e is None else f'{e:.2f}'} s")

    checks = []
    if a.duration is not None:
        checks.append(("duration", abs(rep["duration"] - a.duration) <= 1 / (vv["fps"] if vv else 25), f"{rep['duration']:.3f} vs {a.duration}"))
    if a.fps is not None and vv:
        checks.append(("fps", abs(vv["fps"] - a.fps) < 0.01, f"{vv['fps']} vs {a.fps}"))
    if a.size and vv:
        checks.append(("size", f"{vv['width']}x{vv['height']}" == a.size, f"{vv['width']}x{vv['height']} vs {a.size}"))
    if a.lufs is not None:
        ok = rep["lufs"] is not None and abs(rep["lufs"] - a.lufs) <= 1 and (rep["true_peak"] or -99) <= -0.9
        checks.append(("loudness", ok, f"{rep['lufs']} LUFS / {rep['true_peak']} dBTP vs {a.lufs} LUFS / -1 dBTP"))
    if vv and aa:
        checks.append(("sound length", abs(aa["duration"] - vv["duration"]) <= 1.5 / vv["fps"], f"{aa['duration']:.3f} vs {vv['duration']:.3f}"))
    for name, ok, why in checks:
        print(f"  {'PASS' if ok else 'FAIL'} {name}: {why}")
    if a.json:
        rep["checks"] = [{"name": n, "ok": o, "detail": w} for n, o, w in checks]
        with open(a.json, "w") as f:
            json.dump(rep, f, indent=1)
    sys.exit(0 if all(ok for _, ok, _ in checks) else 1)


if __name__ == "__main__":
    main()
