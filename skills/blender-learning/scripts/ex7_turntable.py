"""Ex7: seamless product turntable of the Ex1 prop + loop verification (ffmpeg encode is done in the shell).

- opens renders/ex1/hardsurface_v005.blend (keeps its materials, lights, bloom effect)
- parents every mesh except the floor (INCLUDING hidden boolean cutters) to an Empty that spins 360°
- keys 0 at frame 1 and 2π at frame N+1, LINEAR; renders 1..N so the loop never shows a duplicate frame
- loop check: renders frame N+1 as a still and diffs it against frame 1 (should be ~0)
usage: bl ex7_turntable.py <outdir> [N]
"""
import sys, os, math
sys.path.insert(0, os.path.expanduser('~/AI/lib')); import bx, bpy
import numpy as np

a = bx.args()
outdir = bx.P(a[0] if a else 'renders/ex7/v1')
N = int(a[1]) if len(a) > 1 else 96
bpy.ops.wm.open_mainfile(filepath=bx.P('renders/ex1/hardsurface_v005.blend'))
sc = bpy.context.scene

# ---------------------------------------------------------------- rig
tt = bx.link(bpy.data.objects.new('Turntable', None))
movers = [o for o in bpy.data.objects if o.type == 'MESH' and o.name != 'Floor']
for o in movers:
    mw = o.matrix_world.copy()
    o.parent = tt
    o.matrix_world = mw                              # keep world placement (empty is identity anyway)
print('PARENTED', sorted(o.name for o in movers))

sc.frame_start, sc.frame_end = 1, N
tt.rotation_euler = (0, 0, 0); tt.keyframe_insert('rotation_euler', index=2, frame=1)
tt.rotation_euler = (0, 0, 2 * math.pi); tt.keyframe_insert('rotation_euler', index=2, frame=N + 1)
bx.linear_all(tt)

# ---------------------------------------------------------------- stage: cyc instead of the infinite floor
bpy.data.objects['Floor'].hide_render = True
cyc = bx.cyc('Cyc', half_w=16, front=-16, back=7.0, r=3.5, top=12)   # back wall beyond the Rim light (y=5)
bx.assign(cyc, bx.material('CycMat', (0.11, 0.115, 0.125), 0, 0.85, **{'Specular IOR Level': 0.2}))

# framing must fit the widest silhouette over the whole spin (box diagonal), not just the hero angle
from mathutils import Vector
cam, target = sc.camera, Vector((0, 0, 1.05))
cam.location = target + (cam.location - target) * 1.25
bx.look_at(cam, target)

bx.setup_render('CYCLES', (640, 360), 24, look='AgX - Medium High Contrast')
sc.render.fps = 24

# ---------------------------------------------------------------- render
bx.render_frames(os.path.join(outdir, 'frames'), 'f_')
sc.frame_set(N + 1)
bx.render_still(os.path.join(outdir, 'check_after_last.png'))


def load(p):
    im = bpy.data.images.load(p)
    px = np.empty(len(im.pixels), dtype=np.float32); im.pixels.foreach_get(px)
    bpy.data.images.remove(im)
    return px


fr = lambda i: os.path.join(outdir, 'frames', f'f_{i:04d}.png')
f1, fN, fN1, f2 = load(fr(1)), load(fr(N)), load(os.path.join(outdir, 'check_after_last.png')), load(fr(2))
print('LOOP diff(frame N+1, frame 1) = %.5f   (should be ~0)' % np.abs(fN1 - f1).mean())
print('STEP diff(frame N,   frame 1) = %.5f   (should match a normal step)' % np.abs(fN - f1).mean())
print('STEP diff(frame 2,   frame 1) = %.5f' % np.abs(f2 - f1).mean())
bx.contact_sheet([fr(i) for i in (1, N // 4 + 1, N // 2 + 1, 3 * N // 4 + 1)], os.path.join(outdir, 'quarters.png'), cols=2)
bx.save_versioned('renders/ex7/turntable.blend')
