"""Ex5: bouncing ball: physical timing, apex/contact handle types, squash & stretch,
roll via driver, motion blur, PNG frames + stroboscopic check image.

Rig:  Empty 'Bounce' (origin = contact point): location + squash/stretch scale (world-aligned)
      └─ Ball mesh child at (0,0,r): rotation_euler[1] driven by Bounce world X / r (rolls without slipping)
usage: bl ex5_bounce.py <outdir> [--preview]
"""
import sys, os, math
sys.path.insert(0, os.path.expanduser('~/AI/lib')); import bx, bpy
import numpy as np

a = bx.args()
outdir = bx.P(a[0] if a else 'renders/ex5/v1')
preview = '--preview' in a
bx.reset()
sc = bpy.context.scene
FPS, G, R = 24, 9.81, 0.4
H0, E_H, VX0, FRICTION = 2.4, 0.36, 3.0, 0.85     # start height, height ratio per bounce, x speed, x loss per contact

# ---------------------------------------------------------------- rig
rig = bx.link(bpy.data.objects.new('Bounce', None)); rig.empty_display_type = 'PLAIN_AXES'
ball = bx.uv_sphere('Ball', R, 48, 24); bx.smooth(ball)
ball.parent = rig; ball.location = (0, 0, R)

m = bx.material('BallMat'); nt = m.node_tree; b = bx.bsdf(m)
chk = nt.nodes.new('ShaderNodeTexChecker'); chk.inputs['Scale'].default_value = 1.6
nt.links.new(bx.coords(nt, 'Object'), chk.inputs['Vector'])
chk.inputs['Color1'].default_value = (0.32, 0.02, 0.015, 1); chk.inputs['Color2'].default_value = (0.75, 0.70, 0.60, 1)
nt.links.new(chk.outputs['Color'], b.inputs['Base Color'])
b.inputs['Roughness'].default_value = 0.35; b.inputs['Coat Weight'].default_value = 0.6
bx.assign(ball, m)

# roll driver: rot_y = x / r  (TRANSFORMS variable -> simple expression, no Python autoexec needed)
fc = ball.driver_add('rotation_euler', 1)
d = fc.driver; d.type = 'SCRIPTED'
v = d.variables.new(); v.name = 'x'; v.type = 'TRANSFORMS'
v.targets[0].id = rig; v.targets[0].transform_type = 'LOC_X'; v.targets[0].transform_space = 'WORLD_SPACE'
d.expression = f'x / {R}'

# ---------------------------------------------------------------- timing (physics, rounded to whole frames)
def t_fall(h):
    return math.sqrt(2 * h / G) * FPS               # frames to fall from h

events = []                                         # (frame, kind, height, x)
f, x, h, vx = 1.0, -3.5, H0, VX0
events.append((f, 'apex', h, x))
first_v = math.sqrt(2 * H0 * G)
impacts = []
while h > 0.05:
    tf = t_fall(h)
    f += tf; x += vx * tf / FPS
    events.append((round(f), 'contact', 0.0, x)); impacts.append((round(f), math.sqrt(2 * h * G) / first_v))
    vx *= FRICTION; h *= E_H
    if h <= 0.05:
        break
    tf = t_fall(h)
    f += tf; x += vx * tf / FPS
    events.append((round(f), 'apex', h, x))
# final roll-out: decelerate to rest (quad ease-out covers v*T/2)
T_roll = 0.8 * FPS
end_x = x + vx * (T_roll / FPS) / 2
end_f = round(f + T_roll)
sc.frame_start, sc.frame_end = 1, end_f + 8
print('EVENTS', [(e[0], e[1], round(e[2], 3)) for e in events], 'end', end_f, round(end_x, 2))

# ---------------------------------------------------------------- keys
for fr, kind, hz, _ in events:
    bx.key(rig, 'location', fr, hz, index=2)
xs = [(fr, xx) for fr, _, _, xx in events if True]
for fr, xx in xs:
    bx.key(rig, 'location', fr, xx, index=0)
bx.key(rig, 'location', end_f, end_x, index=0)
rig.location[1] = 0; bx.key(rig, 'location', 1, index=1)


def sq(z):                                          # volume-preserving scale with z factor
    s = 1 / math.sqrt(z)
    return (s, s, z)


for fr, kind, _, _ in events:
    if kind == 'apex':
        bx.key(rig, 'scale', fr, (1, 1, 1))     # round at the apex: stretch only with speed
for fr, k in impacts:
    bx.key(rig, 'scale', fr - 1, sq(1 + 0.28 * k))   # stretch into the hit
    bx.key(rig, 'scale', fr, sq(1 - 0.38 * k))       # squash on contact
    bx.key(rig, 'scale', fr + 1, sq(1 + 0.18 * k))   # stretch out of it
    bx.key(rig, 'scale', fr + 3, (1, 1, 1))

# handle types: contact = VECTOR (sharp V), apex = AUTO_CLAMPED (flat ease); x: linear, then ease-out roll
contacts = {fr for fr, kind, _, _ in events if kind == 'contact'}
for c in bx.fcurves(rig):
    for kp in c.keyframe_points:
        fr = round(kp.co.x)
        if c.data_path == 'location' and c.array_index == 2:
            t = 'VECTOR' if fr in contacts else 'AUTO_CLAMPED'
            kp.handle_left_type = kp.handle_right_type = t
        elif c.data_path == 'location' and c.array_index == 0:
            kp.interpolation = 'LINEAR'
    if c.data_path == 'location' and c.array_index == 0:
        last = c.keyframe_points[-2]                 # segment last-contact -> rest
        last.interpolation = 'QUAD'; last.easing = 'EASE_OUT'
    c.update()

# ---------------------------------------------------------------- scene
back = bx.cyc('Cyc', half_w=14, front=-16, back=2.5, r=2.0)
bx.assign(back, bx.material('Backdrop', (0.05, 0.055, 0.065), 0, 0.85))
bx.camera((-0.2, -12.5, 1.9), (-0.2, 0, 1.3), 50)
key = bx.light('AREA', (-2, -4, 6), 900, 4.0, (1, 0.95, 0.88), (0, 0, 0), 'Key')
bx.light('AREA', (2, 0, 6), 350, 3.0, (0.7, 0.8, 1.0), (0, 0, 0.5), 'Rim')
bx.world_color((0.01, 0.01, 0.012))
bx.setup_render('CYCLES', (640, 360), 16 if preview else 24, look='AgX - Medium High Contrast')
sc.render.fps = FPS
sc.render.use_motion_blur = True
sc.render.motion_blur_shutter = 0.5

# ---------------------------------------------------------------- verify curves numerically before rendering
dg = bpy.context.evaluated_depsgraph_get()
rows = []
for fr in range(1, sc.frame_end + 1):
    sc.frame_set(fr)
    bw = ball.matrix_world
    rows.append((fr, round(rig.location.x, 2), round(rig.location.z, 3), round(rig.scale.z, 2),
                 round(math.degrees(ball.rotation_euler[1])), round(bw.translation.z, 3)))
print('FRAME x z scaleZ rotYdeg ballCenterZ')
for r in rows:
    print('ROW', *r)

# ---------------------------------------------------------------- render frames + stroboscope
bx.render_frames(os.path.join(outdir, 'frames'), 'f_')
paths = [os.path.join(outdir, 'frames', f'f_{fr:04d}.png') for fr in range(1, sc.frame_end + 1)]
acc = None
for p in paths[::2]:
    im = bpy.data.images.load(p)
    px = np.empty(len(im.pixels), dtype=np.float32); im.pixels.foreach_get(px)
    acc = px if acc is None else np.maximum(acc, px)
    bpy.data.images.remove(im)
w, h = sc.render.resolution_x, sc.render.resolution_y
st = bpy.data.images.new('strobe', w, h, alpha=False); st.pixels.foreach_set(acc)
st.filepath_raw = os.path.join(outdir, 'strobe.png'); st.file_format = 'PNG'; st.save()
picks = [contacts_f - 1 for contacts_f in sorted(contacts)][:1] + sorted(contacts)[:1] + [sorted(contacts)[0] + 1]
bx.contact_sheet([paths[i - 1] for i in picks], os.path.join(outdir, 'contact.png'), cols=3)
bx.save_versioned('renders/ex5/bounce.blend')
