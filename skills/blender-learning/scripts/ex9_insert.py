"""Ex9 step 4 (headless): the "grounded object" test for a camera solve.

1. Align the solved camera into the plate's world frame (rotation from orientations, then scale + translation).
2. Sliding, numerically: project fixed world points through the solved vs the true camera every frame → pixel drift.
3. Visually: render a CG sphere + shadow catcher through the solved camera (film transparent) and
   alpha-over it onto the plate frames.
usage: bl ex9_insert.py <solved.blend> <truth.json> <platedir> <outdir>
"""
import sys, os, json, math
sys.path.insert(0, os.path.expanduser('~/AI/lib')); import bx, bpy
import numpy as np
from mathutils import Matrix, Vector
from bpy_extras.object_utils import world_to_camera_view

blend, truth_path, plate, outdir = bx.args()[:4]
os.makedirs(outdir, exist_ok=True)
bpy.ops.wm.open_mainfile(filepath=blend)
truth = json.load(open(truth_path))
mc = bpy.data.movieclips[0]
rec = mc.tracking.objects.active.reconstruction
sol = {c.frame: np.array(c.matrix) for c in rec.cameras}
frames = sorted(f for f in sol if str(f) in truth['frames'])
gt = {f: np.array(truth['frames'][str(f)]) for f in frames}

# ---- alignment (same as ex9_grade): R from orientations, then s, t from positions
U, _, Vt = np.linalg.svd(sum(gt[f][:3, :3] @ sol[f][:3, :3].T for f in frames))
R = U @ np.diag([1, 1, np.linalg.det(U @ Vt)]) @ Vt
P_s = np.array([sol[f][:3, 3] for f in frames]); P_g = np.array([gt[f][:3, 3] for f in frames])
ms, mg = P_s.mean(0), P_g.mean(0)
s = float(((R @ (P_s - ms).T).T * (P_g - mg)).sum() / ((P_s - ms) ** 2).sum())

# ---- fresh scene in the same file: wipe the tracking-scene objects, keep the clip datablock
sc = bpy.context.scene
for o in list(bpy.data.objects):
    bpy.data.objects.remove(o)


def make_cam(name, mats):
    cd = bpy.data.cameras.new(name); cd.lens = truth['focal_mm']; cd.sensor_width = truth['sensor_mm']
    cd.sensor_fit = 'HORIZONTAL'
    cam = bx.link(bpy.data.objects.new(name, cd))
    for f, M in mats.items():
        cam.matrix_world = Matrix(M.tolist())
        cam.keyframe_insert('location', frame=f); cam.keyframe_insert('rotation_euler', frame=f)
    return cam


aligned = {}
for f in frames:
    M = np.eye(4); M[:3, :3] = R @ sol[f][:3, :3]; M[:3, 3] = s * R @ (sol[f][:3, 3] - ms) + mg
    aligned[f] = M
cam_s = make_cam('SolvedCam', aligned)
cam_t = make_cam('TrueCam', gt)
sc.frame_start, sc.frame_end = frames[0], frames[-1]
sc.render.resolution_x, sc.render.resolution_y = truth['res']

# ---- sliding in pixels: fixed world points at several depths
W, H = truth['res']
pts = [Vector(p) for p in ((0, -1, 0.5), (-3, 6, 0.0), (2, 12, 1.0), (-5, 20, 2.0))]
drift = []
for f in frames:
    sc.frame_set(f)
    for p in pts:
        a = world_to_camera_view(sc, cam_s, p); b = world_to_camera_view(sc, cam_t, p)
        drift.append(math.hypot((a.x - b.x) * W, (a.y - b.y) * H))
drift = np.array(drift).reshape(len(frames), len(pts))
print('DRIFT px  rms %.3f  max %.3f  per-point max %s' % (np.sqrt((drift ** 2).mean()), drift.max(),
      [round(v, 2) for v in drift.max(0)]))

# ---- insert: sphere + shadow catcher, lit like the plate
sc.camera = cam_s
ball = bx.uv_sphere('Insert', 0.5, 64, 32, (0, -1, 0.5)); bx.smooth(ball)
bx.assign(ball, bx.material('InsertMat', (0.6, 0.05, 0.02), 0.0, 0.25, **{'Coat Weight': 0.8}))
catcher = bx.plane('Catcher', 30); catcher.is_shadow_catcher = True
sun = bx.light('SUN', (0, 0, 10), 3.0, 0, (1, 0.95, 0.88), (3, 5, 0), 'Sun'); sun.data.angle = math.radians(1)
sc.world = bpy.data.worlds.new('W') if sc.world is None else sc.world
bx.world_sky(strength=0.4, sun_elev_deg=35, sun_rot_deg=30)
bx.setup_render('CYCLES', tuple(truth['res']), 16, film_transparent=True)
bx.render_frames(os.path.join(outdir, 'fg'), 'f_')

# ---- alpha-over onto the plate (both display-referred PNGs from the same view transform)
os.makedirs(os.path.join(outdir, 'comp'), exist_ok=True)
for f in frames:
    fg, size = bx._pixels(os.path.join(outdir, 'fg', f'f_{f:04d}.png'))
    bg, _ = bx._pixels(os.path.join(plate, 'frames', f'f_{f:04d}.png'))
    fg = fg.reshape(-1, 4); bg = bg.reshape(-1, 4)
    a = fg[:, 3:4]
    out = np.concatenate([fg[:, :3] * a + bg[:, :3] * (1 - a), np.ones_like(a)], 1)
    im = bpy.data.images.new('c', *size, alpha=False); im.pixels.foreach_set(out.ravel())
    im.filepath_raw = os.path.join(outdir, 'comp', f'f_{f:04d}.png'); im.file_format = 'PNG'; im.save()
    bpy.data.images.remove(im)
bx.contact_sheet([os.path.join(outdir, 'comp', f'f_{f:04d}.png') for f in (1, 24, 48, 72)],
                 os.path.join(outdir, 'comp_sheet.png'), cols=2)
print('INSERT done')
