"""Ex9 step 1: synthetic tracking plate with a KNOWN camera path (ground truth for grading the solve).

Scene: high-contrast textured ground + 40 textured blocks at many depths (parallax), sun + sky. No motion blur, no DOF.
Camera: 35 mm on a 36 mm sensor, 72 frames, a sideways dolly with a slight push-in and pan.
Writes frames/f_####.png (960x540) and truth.json (per-frame camera world matrix, focal, sensor).
usage: bl ex9_plate.py <outdir>
"""
import sys, os, json, math, random
sys.path.insert(0, os.path.expanduser('~/AI/lib')); import bx, bpy
from mathutils import Vector

outdir = bx.P(bx.args()[0] if bx.args() else 'renders/ex9/plate')
bx.reset()
sc = bpy.context.scene
random.seed(7)


def tex_mat(name, scale, c1, c2):
    m = bx.material(name, roughness=0.8); nt = m.node_tree
    n = bx.noise(nt, bx.coords(nt, 'Object', scale), 1.0, 6, 0.65)
    r = bx.ramp(nt, [(0.42, c1), (0.58, c2)]); nt.links.new(n.outputs['Factor'], r.inputs['Factor'])
    nt.links.new(r.outputs['Color'], bx.bsdf(m).inputs['Base Color'])
    return m


ground = bx.plane('Ground', 60); bx.assign(ground, tex_mat('GroundTex', 1.5, (0.05, 0.05, 0.05), (0.7, 0.65, 0.55)))
mats = [tex_mat(f'Block{i}', 4 + i, c1, c2) for i, (c1, c2) in enumerate(
    [((0.02, 0.05, 0.12), (0.7, 0.75, 0.8)), ((0.15, 0.03, 0.02), (0.85, 0.7, 0.5)), ((0.03, 0.1, 0.03), (0.8, 0.85, 0.6))])]
for i in range(40):
    x, y = random.uniform(-9, 9), random.uniform(1, 22)
    s = random.uniform(0.4, 1.4); h = random.uniform(0.5, 3.0)
    o = bx.cube(f'B{i}', 1.0, (x, y, h * s / 2), (s, s * random.uniform(0.6, 1.4), h * s))
    o.rotation_euler.z = random.uniform(0, math.pi)
    bx.assign(o, mats[i % 3])

cam = bx.camera((-3.0, -6.0, 1.7), (0, 6, 1.0), 35)
cam.data.sensor_width = 36.0; cam.data.sensor_fit = 'HORIZONTAL'
sc.frame_start, sc.frame_end = 1, 72
target = bpy.data.objects.new('CamTarget', None); bx.link(target)
con = cam.constraints.new('TRACK_TO'); con.target = target; con.track_axis = 'TRACK_NEGATIVE_Z'; con.up_axis = 'UP_Y'
bx.key(cam, 'location', 1, (-3.0, -6.0, 1.7)); bx.key(cam, 'location', 72, (3.0, -4.5, 2.1))
bx.key(target, 'location', 1, (-1.0, 6, 1.0)); bx.key(target, 'location', 72, (1.5, 6, 0.8))

bx.world_sky(strength=0.4, sun_elev_deg=35, sun_rot_deg=30)
sun = bx.light('SUN', (0, 0, 10), 3.0, 0, (1, 0.95, 0.88), (3, 5, 0), 'Sun'); sun.data.angle = math.radians(1)
bx.setup_render('CYCLES', (960, 540), 16)
sc.render.use_motion_blur = False

truth = {'focal_mm': 35.0, 'sensor_mm': 36.0, 'res': [960, 540], 'frames': {}}
for f in range(1, 73):
    sc.frame_set(f)
    truth['frames'][f] = [list(r) for r in cam.matrix_world]
with open(os.path.join(outdir, 'truth.json') if os.makedirs(outdir, exist_ok=True) is None else '', 'w') as fh:
    json.dump(truth, fh)
bx.render_frames(os.path.join(outdir, 'frames'), 'f_')
bx.contact_sheet([os.path.join(outdir, 'frames', f'f_{f:04d}.png') for f in (1, 36, 72)],
                 os.path.join(outdir, 'sheet.png'), cols=3)
bx.save_versioned('renders/ex9/plate.blend')
print('PLATE done', outdir)
