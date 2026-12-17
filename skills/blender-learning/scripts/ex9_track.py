"""Ex9 step 2 (needs a WINDOW, not -b): track + solve the synthetic plate, then grade against ground truth.

Runs from a timer once the UI is up, uses the blender-video-editing skill's track_camera helper
(borrows the largest area as a Clip Editor), aligns the solved path to the true one with a similarity
transform (a solve has arbitrary scale/position/orientation), reports errors, saves, quits.
usage: blender --factory-startup --python ex9_track.py -- <platedir> <outdir> [focal|none]
"""
import sys, os, json, math, traceback
import bpy
import numpy as np

argv = sys.argv[sys.argv.index('--') + 1:] if '--' in sys.argv else []
PLATE, OUT = argv[0], argv[1]
FOCAL = None if len(argv) > 2 and argv[2] == 'none' else 35.0
THRESH = float(argv[3]) if len(argv) > 3 else 0.3          # detect_features threshold (lower = more features)
MIN_DIST = int(argv[4]) if len(argv) > 4 else 60            # px between features
SKILL = '/home/jiro/.claude/plugins/cache/blender-agent-skills/blender-agent-skills/2.0.0/skills/blender-video-editing/scripts'
sys.path.insert(0, SKILL)
sys.path.insert(0, os.path.expanduser('~/AI/lib'))
os.makedirs(OUT, exist_ok=True)


def umeyama(src, dst):
    """Similarity (s, R, t) minimising |dst - (s R src + t)|²."""
    mu_s, mu_d = src.mean(0), dst.mean(0)
    xs, xd = src - mu_s, dst - mu_d
    cov = xd.T @ xs / len(src)
    U, D, Vt = np.linalg.svd(cov)
    S = np.eye(3)
    if np.linalg.det(U) * np.linalg.det(Vt) < 0:
        S[2, 2] = -1
    R = U @ S @ Vt
    s = np.trace(np.diag(D) @ S) / xs.var(0).sum()
    return s, R, mu_d - s * R @ mu_s


def grade(mc, truth):
    rec = mc.tracking.objects.active.reconstruction
    sol = {c.frame: np.array(c.matrix) for c in rec.cameras}
    frames = sorted(f for f in sol if str(f) in truth['frames'])
    gt = {f: np.array(truth['frames'][str(f)]) for f in frames}
    P_s = np.array([sol[f][:3, 3] for f in frames]); P_g = np.array([gt[f][:3, 3] for f in frames])
    s, R, t = umeyama(P_s, P_g)
    P_a = (s * (R @ P_s.T)).T + t
    pos_err = np.linalg.norm(P_a - P_g, axis=1)
    path_len = float(np.linalg.norm(np.diff(P_g, axis=0), axis=1).sum())
    rot_err = []
    for f in frames:
        Ra = R @ sol[f][:3, :3]; Rg = gt[f][:3, :3]
        c = (np.trace(Ra.T @ Rg) - 1) / 2
        rot_err.append(math.degrees(math.acos(max(-1.0, min(1.0, c)))))
    return {'frames_solved': len(frames), 'path_length_m': round(path_len, 3),
            'pos_rms_m': round(float(np.sqrt((pos_err ** 2).mean())), 4),
            'pos_max_m': round(float(pos_err.max()), 4),
            'pos_rms_pct_of_path': round(100 * float(np.sqrt((pos_err ** 2).mean())) / path_len, 3),
            'rot_mean_deg': round(float(np.mean(rot_err)), 4), 'rot_max_deg': round(float(np.max(rot_err)), 4),
            'scale_solve_to_world': round(float(s), 4)}


def main():
    res = {}
    try:
        import track_camera
        truth = json.load(open(os.path.join(PLATE, 'truth.json')))
        sc = bpy.context.scene
        sc.render.resolution_x, sc.render.resolution_y = truth['res']
        first = os.path.join(PLATE, 'frames', 'f_0001.png')
        res['track'] = track_camera.run(clip=first, focal=FOCAL, sensor=truth['sensor_mm'], threshold=THRESH, min_distance=MIN_DIST, setup_scene=True)
        mc = sc.active_clip
        res['clip'] = {'frame_start': mc.frame_start, 'duration': mc.frame_duration, 'size': list(mc.size)}
        if res['track'].get('solved'):
            res['grade'] = grade(mc, truth)
        trk = mc.tracking.objects.active.tracks
        res['track_lengths'] = sorted((sum(1 for m in t.markers if not m.mute) for t in trk), reverse=True)[:10]
        bpy.ops.wm.save_as_mainfile(filepath=os.path.join(OUT, 'solved.blend'), copy=True)
    except Exception:
        res['error'] = traceback.format_exc()
    with open(os.path.join(OUT, 'result.json'), 'w') as fh:
        json.dump(res, fh, indent=1, default=str)
    print('EX9RESULT', json.dumps(res, default=str))
    bpy.ops.wm.quit_blender()
    return None


bpy.app.timers.register(main, first_interval=2.0)
