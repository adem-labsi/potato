"""Phase 5 quiz: 10 small tasks, each verified by a numeric assertion. Written from memory (no lookups),
run once for a first-try score; failures get fixed afterwards and recorded in notes/lessons.md.
usage: bl quiz.py [task numbers...]
"""
import sys, os, math, traceback
sys.path.insert(0, os.path.expanduser('~/AI/lib')); import bx, bpy, bmesh
from mathutils import Vector

TMP = bx.P('tmp/quiz'); os.makedirs(TMP, exist_ok=True)
tasks = {}


def task(n):
    def deco(f):
        tasks[n] = f
        return f
    return deco


def evaluated(obj):
    return obj.evaluated_get(bpy.context.evaluated_depsgraph_get())


# 1 -------------------------------------------------------------------------------------------- modifiers
@task(1)
def array_chain():
    """Array modifier: 12 cubes in a row, relative offset 1.5 → 96 verts, length 1 + 11*1.5 = 17.5."""
    c = bx.cube('A', 1.0)
    m = c.modifiers.new('Arr', 'ARRAY'); m.count = 12; m.relative_offset_displace = (1.5, 0, 0)
    me = evaluated(c).to_mesh()
    xs = [v.co.x for v in me.vertices]
    n, length = len(me.vertices), max(xs) - min(xs)
    evaluated(c).to_mesh_clear()
    assert n == 96 and abs(length - 17.5) < 1e-4, (n, length)
    return f'verts={n} length={length:.2f}'


# 2 -------------------------------------------------------------------------------------------- booleans
@task(2)
def boolean_hole():
    """Cylinder (r 0.3) through a 2 m cube: volume drops by π·0.3²·2 ≈ 0.565."""
    c = bx.cube('B', 2.0)
    cyl = bx.cylinder('Cut', 0.3, 3.0, 64)
    bx.boolean(c, cyl, 'DIFFERENCE', 'EXACT')
    bm = bmesh.new(); bm.from_mesh(evaluated(c).to_mesh()); vol = bm.calc_volume(); bm.free()
    expect = 8 - math.pi * 0.09 * 2 * (math.sin(2 * math.pi / 64) * 64 / (2 * math.pi))  # 64-gon area correction
    assert abs(vol - expect) < 0.01, (vol, expect)
    return f'volume={vol:.4f} expected≈{expect:.4f}'


# 3 -------------------------------------------------------------------------------------------- keyframes
@task(3)
def eased_move():
    """x 0→5 over frames 1..25, BEZIER EASE_IN_OUT (auto handles): midpoint exact, quarter point lags linear."""
    sc = bpy.context.scene
    o = bx.cube('K', 0.5)
    bx.key(o, 'location', 1, 0.0, index=0); bx.key(o, 'location', 25, 5.0, index=0)
    sc.frame_set(13); mid = o.location.x
    sc.frame_set(7); quarter = o.location.x
    assert abs(mid - 2.5) < 1e-3 and quarter < 1.25 - 0.1, (mid, quarter)
    return f'mid={mid:.3f} quarter={quarter:.3f} (<1.25 = eased)'


# 4 -------------------------------------------------------------------------------------------- drivers
@task(4)
def driver_link():
    """B.z = 2 * A.x via a TRANSFORMS variable (headless, no autoexec)."""
    a = bx.cube('DrvA', 0.5); b = bx.cube('DrvB', 0.5)
    fc = b.driver_add('location', 2); d = fc.driver; d.type = 'SCRIPTED'
    v = d.variables.new(); v.name = 'ax'; v.type = 'TRANSFORMS'
    v.targets[0].id = a; v.targets[0].transform_type = 'LOC_X'; v.targets[0].transform_space = 'WORLD_SPACE'
    d.expression = 'ax * 2'
    a.location.x = 1.7
    bpy.context.view_layer.update(); bpy.context.scene.frame_set(bpy.context.scene.frame_current)
    z = b.matrix_world.translation.z
    assert abs(z - 3.4) < 1e-4, z
    return f'B.z={z:.3f}'


# 5 -------------------------------------------------------------------------------------------- geometry nodes
@task(5)
def gn_instances():
    """GN: 5×5 grid vertices, instance an icosphere (12 verts) on each, realize → 300 verts."""
    host = bx.mesh_obj('GNHost', lambda bm: None)
    ng, gi, go = bx.gn_modifier(host, 'Q5')
    grid = ng.nodes.new('GeometryNodeMeshGrid')
    grid.inputs['Vertices X'].default_value = 5; grid.inputs['Vertices Y'].default_value = 5
    ico = ng.nodes.new('GeometryNodeMeshIcoSphere'); ico.inputs['Subdivisions'].default_value = 1
    iop = ng.nodes.new('GeometryNodeInstanceOnPoints')
    real = ng.nodes.new('GeometryNodeRealizeInstances')
    ng.links.new(grid.outputs['Mesh'], iop.inputs['Points'])
    ng.links.new(ico.outputs['Mesh'], iop.inputs['Instance'])
    ng.links.new(iop.outputs['Instances'], real.inputs['Geometry'])
    ng.links.new(real.outputs['Geometry'], go.inputs['Geometry'])
    n = len(evaluated(host).data.vertices)
    assert n == 300, n
    return f'verts={n}'


# 6 -------------------------------------------------------------------------------------------- constraints
@task(6)
def track_to():
    """Camera TRACK_TO an empty: camera's -Z axis points at the target."""
    tgt = bx.link(bpy.data.objects.new('Tgt', None)); tgt.location = (2, 3, 1)
    cam = bx.camera((-4, -5, 6), (0, 0, 0), 50, 'QuizCam')
    con = cam.constraints.new('TRACK_TO'); con.target = tgt
    con.track_axis = 'TRACK_NEGATIVE_Z'; con.up_axis = 'UP_Y'
    bpy.context.view_layer.update()
    fwd = -(cam.matrix_world.to_3x3() @ Vector((0, 0, 1)))
    want = (tgt.location - cam.matrix_world.translation).normalized()
    ang = math.degrees(fwd.angle(want))
    assert ang < 0.01, ang
    return f'aim error={ang:.5f}°'


# 7 -------------------------------------------------------------------------------------------- shape keys
@task(7)
def shape_key_half():
    """Shape key moves the cube's top up by 1; value 0.5 → evaluated max z = 0.5 + 0.5."""
    c = bx.cube('SK', 1.0)
    c.shape_key_add(name='Basis')
    up = c.shape_key_add(name='Up', from_mix=False)
    for i, v in enumerate(c.data.vertices):
        if v.co.z > 0:
            up.data[i].co.z += 1.0
    up.value = 0.5
    me = evaluated(c).to_mesh(); zmax = max(v.co.z for v in me.vertices); evaluated(c).to_mesh_clear()
    assert abs(zmax - 1.0) < 1e-5, zmax
    return f'zmax={zmax:.3f}'


# 8 -------------------------------------------------------------------------------------------- materials
@task(8)
def facing_ramp():
    """Rim material: Layer Weight Facing → ColorRamp → Emission colour; check wiring end-to-end."""
    m = bx.material('Rim'); nt = m.node_tree; b = bx.bsdf(m)
    lw = nt.nodes.new('ShaderNodeLayerWeight'); lw.inputs['Blend'].default_value = 0.3
    r = bx.ramp(nt, [(0.0, (0, 0, 0)), (1.0, (0.0, 0.4, 1.0))])
    nt.links.new(lw.outputs['Facing'], r.inputs['Factor'])
    nt.links.new(r.outputs['Color'], b.inputs['Emission Color'])
    b.inputs['Emission Strength'].default_value = 3
    src = b.inputs['Emission Color'].links[0].from_node
    up = src.inputs['Factor'].links[0].from_socket
    assert src.type == 'VALTORGB' and up.name == 'Facing', (src.type, up.name)
    return 'LayerWeight.Facing → ColorRamp → Emission Color'


# 9 -------------------------------------------------------------------------------------------- compositor
@task(9)
def compositor_brighten():
    """A Brightness/Contrast compositor effect raises the mean of a tiny render."""
    sc = bpy.context.scene
    for o in list(bpy.data.objects):
        bpy.data.objects.remove(o)
    bx.cube('CC', 1.0); bx.camera((3, -3, 2), (0, 0, 0), 50); bx.light('SUN', (0, 0, 5), 3.0, 0)
    bx.world_color((0.05, 0.05, 0.05))
    bx.setup_render('CYCLES', (96, 54), 4)
    base = bx.render_still(f'{TMP}/q9_base.png')
    ng, gi, go = bx.comp_effect('Bright')
    bc = bx.comp_insert(ng, 'CompositorNodeBrightContrast', gi.outputs['Image'], go.inputs['Image'])
    bc.inputs['Brightness'].default_value = 30    # percent scale (-100..100), like the legacy node: 0.3 = +0.3 %
    lit = bx.render_still(f'{TMP}/q9_bright.png')
    import numpy as np
    m0, m1 = (float(bx._pixels(p)[0].reshape(-1, 4)[:, :3].mean()) for p in (base, lit))
    assert m1 > m0 + 0.05, (m0, m1)
    return f'mean {m0:.3f} → {m1:.3f}'


# 10 ------------------------------------------------------------------------------------------- export round trip
@task(10)
def glb_roundtrip():
    """Bevelled cube → GLB → re-import in a clean scene: triangle count and dimensions survive."""
    bx.reset()
    c = bx.cube('Export', 2.0); bx.bevel(c, 0.1, 2)
    bx.apply_modifiers(c)
    tris_src = sum(len(p.vertices) - 2 for p in c.data.polygons)
    dims_src = tuple(c.dimensions)
    path = f'{TMP}/q10.glb'
    bpy.ops.export_scene.gltf(filepath=path, export_format='GLB', use_selection=False)
    bx.reset()
    bpy.ops.import_scene.gltf(filepath=path)
    imp = next(o for o in bpy.data.objects if o.type == 'MESH')
    tris_imp = sum(len(p.vertices) - 2 for p in imp.data.polygons)
    dims_imp = tuple(imp.dimensions)
    assert tris_imp == tris_src and all(abs(x - y) < 1e-4 for x, y in zip(dims_src, dims_imp)), \
        (tris_src, tris_imp, dims_src, dims_imp)
    return f'tris {tris_src}={tris_imp}, dims {tuple(round(d, 3) for d in dims_imp)}'


# ------------------------------------------------------------------------------------------------ run
pick = [int(x) for x in bx.args()] or sorted(tasks)
score = 0
for n in pick:
    bx.reset()
    try:
        info = tasks[n]()
        score += 1
        print(f'QUIZ {n:2d} PASS {tasks[n].__name__}: {info}')
    except Exception as e:
        tb = traceback.extract_tb(e.__traceback__)[-1]
        print(f'QUIZ {n:2d} FAIL {tasks[n].__name__}: {type(e).__name__}: {e} (line {tb.lineno})')
print(f'QUIZ SCORE {score}/{len(pick)}')
