"""Restartable frame render of a .blend file: renders only the frames that are missing, on the GPU.

usage (inside a job, holding the GPU):
  job start shot07 gpu-run bl /opt/agent-hub/skills/film-pipeline/scripts/render/render_frames.py \
      --blend scenes/shot07.blend --out frames/shot07 [--start 1] [--end 120] [--spp 16] [--noise .08] \
      [--res 1920 1080] [--device OPTIX|CUDA|CPU] [--every 1] [--frames 1,60,120]

- Frames already on disk are skipped, so a stopped or crashed job is simply started again; then run it once
  more alone (a "sweep") to fill frames lost to out-of-memory errors.
- Each frame is written to a temporary name and renamed when complete: no half-written PNGs.
- --frames renders only those frames (test frames across a move: start, middle, end, held frames).
- The GPU is enabled in the script, because Blender's --factory-startup forgets the preferences.
- Output: <out>/<frame:04d>.png (RGBA when the scene's film is transparent). Progress lines: "frame N k/total s".
"""
import argparse
import os
import sys
import time

import bpy


def args():
    # bl passes its arguments after "--"; tolerate an extra "--" typed by hand
    argv = [x for x in (sys.argv[sys.argv.index("--") + 1:] if "--" in sys.argv else []) if x != "--"]
    ap = argparse.ArgumentParser(prog="render_frames.py")
    ap.add_argument("--blend", required=True)
    ap.add_argument("--out", required=True)
    ap.add_argument("--start", type=int)
    ap.add_argument("--end", type=int)
    ap.add_argument("--frames", help="comma-separated frame numbers (instead of start..end)")
    ap.add_argument("--every", type=int, default=1, help="render every Nth frame (quick previews)")
    ap.add_argument("--spp", type=int, help="Cycles samples (16 was enough for the Posta film)")
    ap.add_argument("--noise", type=float, help="Cycles adaptive noise threshold (e.g. .08)")
    ap.add_argument("--res", nargs=2, type=int, metavar=("W", "H"))
    ap.add_argument("--percent", type=int, help="resolution percentage (50 for fast tests)")
    ap.add_argument("--device", default="OPTIX", help="OPTIX (default), CUDA or CPU")
    return ap.parse_args(argv)


def enable_gpu(kind):
    if kind == "CPU":
        bpy.context.scene.cycles.device = "CPU"
        return "CPU"
    prefs = bpy.context.preferences.addons["cycles"].preferences
    for k in ([kind] + [x for x in ("OPTIX", "CUDA") if x != kind]):
        try:
            prefs.compute_device_type = k
            prefs.get_devices()
        except Exception:
            continue
        gpus = [d for d in prefs.devices if d.type == k]
        if gpus:
            for d in prefs.devices:
                d.use = d.type == k
            bpy.context.scene.cycles.device = "GPU"
            return f"{k}: " + ", ".join(d.name for d in gpus)
    bpy.context.scene.cycles.device = "CPU"
    return "CPU (no GPU found)"


def main():
    a = args()
    bpy.ops.wm.open_mainfile(filepath=os.path.abspath(a.blend))
    sc = bpy.context.scene
    if sc.render.engine == "CYCLES":
        print("device:", enable_gpu(a.device.upper()), flush=True)
        if a.spp:
            sc.cycles.samples = a.spp
        if a.noise:
            sc.cycles.use_adaptive_sampling = True
            sc.cycles.adaptive_threshold = a.noise
    if a.res:
        sc.render.resolution_x, sc.render.resolution_y = a.res
    if a.percent:
        sc.render.resolution_percentage = a.percent
    sc.render.image_settings.file_format = "PNG"
    sc.render.image_settings.color_mode = "RGBA" if sc.render.film_transparent else "RGB"
    os.makedirs(a.out, exist_ok=True)
    if a.frames:
        frames = [int(f) for f in a.frames.split(",")]
    else:
        frames = list(range(a.start if a.start is not None else sc.frame_start,
                            (a.end if a.end is not None else sc.frame_end) + 1, a.every))
    todo = [f for f in frames if not os.path.exists(os.path.join(a.out, f"{f:04d}.png"))]
    print(f"{len(frames)} frames, {len(frames) - len(todo)} already rendered, {len(todo)} to do", flush=True)
    for k, f in enumerate(todo, 1):
        t = time.time()
        sc.frame_set(f)
        final = os.path.join(a.out, f"{f:04d}.png")
        tmp = os.path.join(a.out, f".{f:04d}.tmp.png")
        sc.render.filepath = tmp
        bpy.ops.render.render(write_still=True)
        os.replace(tmp, final)
        print(f"frame {f} {k}/{len(todo)} {time.time() - t:.1f}s", flush=True)
    print("ALLDONE", flush=True)


main()
