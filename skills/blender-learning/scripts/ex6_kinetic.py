"""Ex6: kinetic typography, fully procedural (no keyframes): Geometry Nodes + Scene Time.

String to Curves -> Fill -> Extrude (per letter instance) -> per-letter eased stagger:
   e_i = smootherstep(frame; START + i*STAGGER, +DUR)  ->  flip up (rot X), rise, scale with overshoot pop
Underline bar wipes in after the letters; emissive + compositor bloom. EEVEE.
usage: bl ex6_kinetic.py <outdir> [--still N]
"""
import sys, os, math
sys.path.insert(0, os.path.expanduser('~/AI/lib')); import bx, bpy

a = bx.args()
outdir = bx.P(a[0] if a else 'renders/ex6/v1')
still = int(a[a.index('--still') + 1]) if '--still' in a else None
TEXT, START, STAGGER, DUR, BAR0, BAR_DUR = 'KINETIC', 6, 4, 16, 38, 16
bx.reset()
sc = bpy.context.scene
sc.frame_start, sc.frame_end = 1, 84

# ---------------------------------------------------------------- materials
gold = bx.material('GoldFace', (0.95, 0.62, 0.28), 1.0, 0.22)
side = bx.material('DarkSide', (0.04, 0.04, 0.05), 0.6, 0.35)
glow = bx.material('BarGlow', (0, 0, 0), 0, 0.5)
gb = bx.bsdf(glow); gb.inputs['Emission Color'].default_value = (0.0, 0.35, 1.0, 1); gb.inputs['Emission Strength'].default_value = 12

# ---------------------------------------------------------------- GN
host = bx.mesh_obj('Title', lambda bm: None)
ng, gi, go = bx.gn_modifier(host, 'Kinetic')
N = lambda t, **kw: bx.node(ng, t, **kw)
L = lambda x, y: ng.links.new(x, y)


def menu(sock, *choices):
    """Menu sockets: try candidates, report valid ones on failure."""
    for c in choices:
        try:
            sock.default_value = c; return c
        except TypeError as e:
            err = e
    raise err


s2c = N('GeometryNodeStringToCurves', Size=1.0); s2c.inputs['String'].default_value = TEXT
print('ALIGN', menu(s2c.inputs['Align X'], 'Center', 'CENTER'),
      'PIVOT', menu(s2c.inputs['Pivot Point'], 'Bottom Center', 'BOTTOM_CENTER'))
s2c.inputs['Character Spacing'].default_value = 1.08
fill = N('GeometryNodeFillCurve'); L(s2c.outputs['Curve Instances'], fill.inputs['Curve'])
ext = N('GeometryNodeExtrudeMesh', mode='FACES'); L(fill.outputs['Mesh'], ext.inputs['Mesh'])
ext.inputs['Offset Scale'].default_value = 0.22
m_side = N('GeometryNodeSetMaterial'); m_side.inputs['Material'].default_value = side
L(ext.outputs['Mesh'], m_side.inputs['Geometry'])
m_face = N('GeometryNodeSetMaterial'); m_face.inputs['Material'].default_value = gold
L(m_side.outputs[0], m_face.inputs['Geometry']); L(ext.outputs['Top'], m_face.inputs['Selection'])
letters = m_face.outputs[0]

# per-letter ease: e = smootherstep(frame, START+i*STAGGER, START+i*STAGGER+DUR)
t = N('GeometryNodeInputSceneTime'); idx = N('GeometryNodeInputIndex')
t0 = N('ShaderNodeMath', operation='MULTIPLY_ADD', in_1=STAGGER, in_2=START); L(idx.outputs[0], t0.inputs[0])
t1 = N('ShaderNodeMath', operation='ADD', in_1=DUR); L(t0.outputs[0], t1.inputs[0])
e = N('ShaderNodeMapRange', clamp=True, interpolation_type='SMOOTHERSTEP')
L(t.outputs['Frame'], e.inputs['Value']); L(t0.outputs[0], e.inputs['From Min']); L(t1.outputs[0], e.inputs['From Max'])
E = e.outputs['Result']
inv = N('ShaderNodeMath', operation='SUBTRACT', in_0=1.0); L(E, inv.inputs[1])   # 1 - e

# scale with a pop: e + 0.18*sin(pi*e)
pe = N('ShaderNodeMath', operation='MULTIPLY', in_1=math.pi); L(E, pe.inputs[0])
sn = N('ShaderNodeMath', operation='SINE'); L(pe.outputs[0], sn.inputs[0])
pop = N('ShaderNodeMath', operation='MULTIPLY_ADD', in_1=0.18); L(sn.outputs[0], pop.inputs[0]); L(E, pop.inputs[2])
scl = N('GeometryNodeScaleInstances'); L(letters, scl.inputs['Instances'])
L(pop.outputs[0], scl.inputs['Scale']); L(s2c.outputs['Pivot Point'], scl.inputs['Center'])

# flip up from lying flat: rot_x = (1-e) * -100deg about the letter's baseline pivot
ang = N('ShaderNodeMath', operation='MULTIPLY', in_1=math.radians(-100)); L(inv.outputs[0], ang.inputs[0])
eul = N('ShaderNodeCombineXYZ'); L(ang.outputs[0], eul.inputs['X'])
e2r = N('FunctionNodeEulerToRotation'); L(eul.outputs[0], e2r.inputs['Euler'])
rot = N('GeometryNodeRotateInstances'); L(scl.outputs[0], rot.inputs['Instances'])
L(e2r.outputs[0], rot.inputs['Rotation']); L(s2c.outputs['Pivot Point'], rot.inputs['Pivot Point'])
rot.inputs['Local Space'].default_value = False

# rise: y offset (1-e) * -0.6
dy = N('ShaderNodeMath', operation='MULTIPLY', in_1=-0.6); L(inv.outputs[0], dy.inputs[0])
off = N('ShaderNodeCombineXYZ'); L(dy.outputs[0], off.inputs['Y'])
tr = N('GeometryNodeTranslateInstances'); L(rot.outputs[0], tr.inputs['Instances']); L(off.outputs[0], tr.inputs['Translation'])
tr.inputs['Local Space'].default_value = False

# underline bar: width from the un-animated letters' bounding box, wipes in from the centre
rl = N('GeometryNodeRealizeInstances'); L(letters, rl.inputs['Geometry'])   # BoundBox of raw instances gave 0
bb = N('GeometryNodeBoundBox'); L(rl.outputs[0], bb.inputs['Geometry'])
sx_max = N('ShaderNodeSeparateXYZ'); L(bb.outputs['Max'], sx_max.inputs[0])
sx_min = N('ShaderNodeSeparateXYZ'); L(bb.outputs['Min'], sx_min.inputs[0])
width = N('ShaderNodeMath', operation='SUBTRACT'); L(sx_max.outputs['X'], width.inputs[0]); L(sx_min.outputs['X'], width.inputs[1])
eb = N('ShaderNodeMapRange', clamp=True, interpolation_type='SMOOTHERSTEP')
L(t.outputs['Frame'], eb.inputs['Value']); eb.inputs['From Min'].default_value = BAR0; eb.inputs['From Max'].default_value = BAR0 + BAR_DUR
bw = N('ShaderNodeMath', operation='MULTIPLY'); L(width.outputs[0], bw.inputs[0]); L(eb.outputs['Result'], bw.inputs[1])
bw_safe = N('ShaderNodeMath', operation='MAXIMUM', in_1=0.0001); L(bw.outputs[0], bw_safe.inputs[0])
thk_e = N('ShaderNodeMath', operation='MULTIPLY', in_1=8.0); L(eb.outputs['Result'], thk_e.inputs[0])
thk_c = N('ShaderNodeMath', operation='MINIMUM', in_1=1.0); L(thk_e.outputs[0], thk_c.inputs[0])
thk = N('ShaderNodeMath', operation='MULTIPLY', in_1=0.05); L(thk_c.outputs[0], thk.inputs[0])   # no dot before the wipe
bsize = N('ShaderNodeCombineXYZ'); L(bw_safe.outputs[0], bsize.inputs['X']); L(thk.outputs[0], bsize.inputs['Y']); L(thk.outputs[0], bsize.inputs['Z'])
cube = N('GeometryNodeMeshCube'); L(bsize.outputs[0], cube.inputs['Size'])
cx = N('ShaderNodeMath', operation='ADD'); L(sx_max.outputs['X'], cx.inputs[0]); L(sx_min.outputs['X'], cx.inputs[1])
cxh = N('ShaderNodeMath', operation='MULTIPLY', in_1=0.5); L(cx.outputs[0], cxh.inputs[0])
bpos = N('ShaderNodeCombineXYZ', Y=-0.22, Z=0.11); L(cxh.outputs[0], bpos.inputs['X'])
bxf = N('GeometryNodeTransform'); L(cube.outputs['Mesh'], bxf.inputs['Geometry']); L(bpos.outputs[0], bxf.inputs['Translation'])
bm = N('GeometryNodeSetMaterial'); bm.inputs['Material'].default_value = glow; L(bxf.outputs[0], bm.inputs['Geometry'])

join = N('GeometryNodeJoinGeometry'); L(tr.outputs[0], join.inputs[0]); L(bm.outputs[0], join.inputs[0])
stand = N('GeometryNodeTransform'); L(join.outputs[0], stand.inputs['Geometry'])
stand.inputs['Rotation'].default_value = (math.radians(90), 0, 0)        # text plane XY -> XZ, extrusion faces -Y
real = N('GeometryNodeRealizeInstances'); L(stand.outputs[0], real.inputs['Geometry'])   # so to_mesh() sees letters
L(real.outputs[0], go.inputs['Geometry'])

# ---------------------------------------------------------------- scene
back = bx.cyc('Cyc', half_w=14, front=-16, back=3.0, r=2.0)
bx.assign(back, bx.material('Backdrop', (0.008, 0.009, 0.012), 0, 1.0, **{'Specular IOR Level': 0.1}))
host.location = (0, 0, 0.3)
bx.camera((0.0, -9.0, 1.1), (0.0, 0, 0.75), 50)
bx.light('AREA', (-3, -4, 4), 400, 3.0, (1, 0.92, 0.82), (0, 0, 0.7), 'Key')
bx.light('AREA', (3.5, -1.0, 3.0), 150, 2.0, (0.6, 0.75, 1.0), (0, 0, 0.7), 'Fill')
# reflections for the gold: bundled studio HDRI (EEVEE: Is Camera Ray trick also hid it from reflections)
bx.world_hdri('/app/blender/5.3/datafiles/studiolights/world/studio.exr', 0.6)

bx.setup_render(os.environ.get('ENGINE', 'CYCLES'), (640, 360), 32, look='AgX - Medium High Contrast')   # EEVEE showed a hard band on the cyc curve
sc.render.fps = 24

# bloom for the emissive bar (Ex1 lesson: set Type explicitly, threshold >= 1.5)
cng, cgi, cgo = bx.comp_effect('Bloom')
g = bx.comp_insert(cng, 'CompositorNodeGlare', cgi.outputs['Image'], cgo.inputs['Image'])
g.inputs['Type'].default_value = 'Bloom'
for nm, v in (('Threshold', 1.5), ('Strength', 0.6), ('Size', 0.6)):
    if nm in g.inputs:
        g.inputs[nm].default_value = v

# ---------------------------------------------------------------- verify the motion numerically
for fr in (1, 6, 10, 14, 22, 30, 40, 46, 54, 70):
    sc.frame_set(fr)
    ev = host.evaluated_get(bpy.context.evaluated_depsgraph_get())
    me = ev.to_mesh()
    zs = [v.co.z for v in me.vertices]
    xs = [v.co.x for v in me.vertices]
    print('CHK', fr, 'verts', len(me.vertices), 'zmax %.2f' % max(zs, default=0), 'xspan %.2f' % (max(xs, default=0) - min(xs, default=0)))
    ev.to_mesh_clear()

# centre the finished title on x=0 (Align X Center alone left it off-centre)
sc.frame_set(sc.frame_end)
ev = host.evaluated_get(bpy.context.evaluated_depsgraph_get()); me = ev.to_mesh()
xs = [v.co.x for v in me.vertices]; host.location.x = -(max(xs) + min(xs)) / 2; ev.to_mesh_clear()
print('CENTRE shift', round(host.location.x, 3))

if still is not None:
    sc.frame_set(still)
    bx.render_still(os.path.join(outdir, f'still_{still:03d}.png'))
else:
    bx.render_frames(os.path.join(outdir, 'frames'), 'f_')
    fp = lambda f: os.path.join(outdir, 'frames', f'f_{f:04d}.png')
    bx.contact_sheet([fp(f) for f in (8, 14, 20, 28, 36, 44, 50, 58, 84)], os.path.join(outdir, 'sheet.png'), cols=3)
bx.save_versioned('renders/ex6/kinetic.blend')
