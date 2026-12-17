"""Ex9 step 3 (headless): re-grade a saved solve against ground truth.

A position-only similarity fit can't fix the roll about a near-straight dolly path, so the alignment
rotation is fitted from camera ORIENTATIONS (chordal mean on SO(3)), then scale + translation from positions.
usage: bl ex9_grade.py <solved.blend> <truth.json>
"""
import sys, os, json, math
sys.path.insert(0, os.path.expanduser('~/AI/lib')); import bx, bpy
import numpy as np

blend, truth_path = bx.args()[:2]
bpy.ops.wm.open_mainfile(filepath=blend)
truth = json.load(open(truth_path))
mc = bpy.data.movieclips[0]
rec = mc.tracking.objects.active.reconstruction
sol = {c.frame: np.array(c.matrix) for c in rec.cameras}
frames = sorted(f for f in sol if str(f) in truth['frames'])
gt = {f: np.array(truth['frames'][str(f)]) for f in frames}


def proj_so3(M):
    U, _, Vt = np.linalg.svd(M)
    return U @ np.diag([1, 1, np.linalg.det(U @ Vt)]) @ Vt


def rot_deg(A, B):
    c = (np.trace(A.T @ B) - 1) / 2
    return math.degrees(math.acos(max(-1.0, min(1.0, c))))


# alignment rotation from orientations: R ≈ Rg Rs^T averaged over frames
R = proj_so3(sum(gt[f][:3, :3] @ sol[f][:3, :3].T for f in frames))
P_s = np.array([sol[f][:3, 3] for f in frames]); P_g = np.array([gt[f][:3, 3] for f in frames])
ms, mg = P_s.mean(0), P_g.mean(0)
RPs = (R @ (P_s - ms).T).T
s = float((RPs * (P_g - mg)).sum() / ((P_s - ms) ** 2).sum())
P_a = s * RPs + mg
pos = np.linalg.norm(P_a - P_g, axis=1)
rot = [rot_deg(R @ sol[f][:3, :3], gt[f][:3, :3]) for f in frames]
path = float(np.linalg.norm(np.diff(P_g, axis=0), axis=1).sum())
res = {'frames': len(frames), 'solve_error_px': round(rec.average_error, 4), 'scale': round(s, 4),
       'pos_rms_m': round(float(np.sqrt((pos ** 2).mean())), 4), 'pos_max_m': round(float(pos.max()), 4),
       'pos_rms_pct_of_path': round(100 * float(np.sqrt((pos ** 2).mean())) / path, 3),
       'rot_mean_deg': round(float(np.mean(rot)), 4), 'rot_max_deg': round(float(np.max(rot)), 4),
       'focal_mm_solved': round(mc.tracking.camera.focal_length, 3),
       'worst_frames_pos': [int(frames[i]) for i in np.argsort(pos)[-3:]]}
print('GRADE', json.dumps(res))
