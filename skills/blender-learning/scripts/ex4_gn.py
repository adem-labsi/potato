"""Ex4: Geometry Nodes — procedural terrain patch with masked rock + grass scatter.

One GN tree on an empty mesh object builds everything:
  Grid -> Set Position (noise height) -> terrain
  noise mask -> Poisson rocks (collection of 3 variants, random pick/rot/scale)
             -> random grass blades (cone instances) where the mask is low
Exposed inputs: Seed, Rock Density, Rock Coverage. Renders variants by setting them from Python.
usage: bl ex4_gn.py <outdir> [seed:cov:density ...]
"""
import sys, os, math, random
sys.path.insert(0, os.path.expanduser('~/AI/lib')); import bx, bpy, bmesh
from mathutils import noise as mnoise, Vector

a = bx.args()
outdir = bx.P(a[0] if a else 'renders/ex4/v1')
variants = [tuple(float(x) for x in v.split(':')) for v in a[1:]] or [(1, 0.45, 2.0)]
bx.reset()

# ---------------------------------------------------------------- materials
def mat_random_ramp(name, stops, rough):
    """Colour varies per instance via Object Info > Random (works for GN instances)."""
    m = bx.material(name, roughness=rough); nt = m.node_tree; b = bx.bsdf(m)
    oi = nt.nodes.new('ShaderNodeObjectInfo')
    r = bx.ramp(nt, stops); nt.links.new(oi.outputs['Random'], r.inputs['Factor'])
    nt.links.new(r.outputs['Color'], b.inputs['Base Color'])
    return m

rock_mat = mat_random_ramp('Rock', [(0.0, (0.045, 0.042, 0.04)), (1.0, (0.14, 0.13, 0.115))], 0.75)
nt = rock_mat.node_tree
nt.links.new(bx.bump(nt, bx.noise(nt, bx.coords(nt, 'Object'), 8, 8, 0.6).outputs['Factor'], 0.5, 0.05),
             bx.bsdf(rock_mat).inputs['Normal'])
grass_mat = mat_random_ramp('Grass', [(0.0, (0.03, 0.08, 0.01)), (0.6, (0.08, 0.16, 0.02)), (1.0, (0.20, 0.18, 0.04))], 0.6)
bx.bsdf(grass_mat).inputs['Subsurface Weight'].default_value = 0.0
soil_mat = bx.material('Soil', (0.07, 0.05, 0.035), 0, 0.9)
nt = soil_mat.node_tree
nt.links.new(bx.bump(nt, bx.noise(nt, bx.coords(nt, 'Object'), 30, 6, 0.6).outputs['Factor'], 0.4, 0.02),
             bx.bsdf(soil_mat).inputs['Normal'])

# ---------------------------------------------------------------- rock variants (unlinked collection)
rocks = bpy.data.collections.new('Rocks')          # NOT linked to the scene: only GN instances render


def rock(seed):
    def build(bm):
        bmesh.ops.create_icosphere(bm, subdivisions=4, radius=1.0)
        off = Vector((seed * 3.1, seed * 1.7, seed * 2.3))
        for v in bm.verts:
            d = 1 + 0.35 * mnoise.noise(v.co * 1.2 + off) + 0.12 * mnoise.noise(v.co * 4 + off) + 0.04 * mnoise.noise(v.co * 12 + off)
            v.co *= d
            v.co.z *= 0.6                               # squash: rocks sit, they don't roll
    o = bx.mesh_obj(f'Rock{seed}', build, )
    return o


for s in range(3):
    o = rock(s)
    for c in o.users_collection:
        c.objects.unlink(o)
    rocks.objects.link(o)
    bx.smooth(o); bx.assign(o, rock_mat)

# ---------------------------------------------------------------- GN tree
host = bx.mesh_obj('Patch', lambda bm: None)
ng, gi, go = bx.gn_modifier(host, 'Meadow')
mod = host.modifiers['Meadow']
for name, typ, dflt, lo, hi in (('Seed', 'NodeSocketInt', 1, 0, 9999),
                                ('Rock Density', 'NodeSocketFloat', 2.0, 0.0, 10.0),
                                ('Rock Coverage', 'NodeSocketFloat', 0.45, 0.0, 1.0)):
    s = ng.interface.new_socket(name, in_out='INPUT', socket_type=typ)
    s.default_value, s.min_value, s.max_value = dflt, lo, hi

N = lambda t, **kw: bx.node(ng, t, **kw)
L = lambda a, b: ng.links.new(a, b)


def rand(dtype, lo, hi, seed_off=0):
    r = N('FunctionNodeRandomValue', data_type=dtype)
    ins = bx.en(r.inputs)                               # [Min, Max, ID, Seed] for the active type
    ins[0].default_value, ins[1].default_value = lo, hi
    add = N('ShaderNodeMath', operation='ADD', in_1=seed_off)
    L(gi.outputs['Seed'], add.inputs[0]); L(add.outputs[0], ins[3])
    return bx.en(r.outputs)[0]


# terrain
grid = N('GeometryNodeMeshGrid', Size_X=10.0, Size_Y=10.0, Vertices_X=160, Vertices_Y=160)
hn = N('ShaderNodeTexNoise', Scale=0.25, Detail=5.0, Roughness=0.5)
hm = N('ShaderNodeMath', operation='MULTIPLY_ADD', in_1=1.2, in_2=-0.6)   # height = (n*1.2 - 0.6)
L(hn.outputs['Factor'], hm.inputs[0])
off = N('ShaderNodeCombineXYZ'); L(hm.outputs[0], off.inputs['Z'])
setp = N('GeometryNodeSetPosition'); L(grid.outputs['Mesh'], setp.inputs['Geometry']); L(off.outputs[0], setp.inputs['Offset'])
smooth = N('GeometryNodeSetShadeSmooth'); L(setp.outputs[0], smooth.inputs['Geometry'])
soil = N('GeometryNodeSetMaterial'); soil.inputs['Material'].default_value = soil_mat
L(smooth.outputs[0], soil.inputs['Geometry'])
terrain = soil.outputs[0]

# mask: low-frequency noise, thresholded around (1 - coverage) with a soft edge
mn = N('ShaderNodeTexNoise', Scale=0.35, Detail=2.0, Roughness=0.5)
thr = N('ShaderNodeMath', operation='SUBTRACT', in_0=1.0); L(gi.outputs['Rock Coverage'], thr.inputs[1])
lo = N('ShaderNodeMath', operation='SUBTRACT', in_1=0.06); L(thr.outputs[0], lo.inputs[0])
hi = N('ShaderNodeMath', operation='ADD', in_1=0.06); L(thr.outputs[0], hi.inputs[0])
mr = N('ShaderNodeMapRange', clamp=True)
L(mn.outputs['Factor'], mr.inputs['Value']); L(lo.outputs[0], mr.inputs['From Min']); L(hi.outputs[0], mr.inputs['From Max'])
rock_mask = mr.outputs['Result']
grass_mask = N('ShaderNodeMath', operation='SUBTRACT', in_0=1.0); L(rock_mask, grass_mask.inputs[1])

# rocks
dr = N('GeometryNodeDistributePointsOnFaces', distribute_method='POISSON')
L(terrain, dr.inputs['Mesh']); L(gi.outputs['Rock Density'], dr.inputs['Density Max'])
dr.inputs['Distance Min'].default_value = 0.35
L(rock_mask, dr.inputs['Density Factor']); L(gi.outputs['Seed'], dr.inputs['Seed'])
ci = N('GeometryNodeCollectionInfo', transform_space='ORIGINAL')
ci.inputs['Collection'].default_value = rocks
ci.inputs['Separate Children'].default_value = True; ci.inputs['Reset Children'].default_value = True
ir = N('GeometryNodeInstanceOnPoints')
L(dr.outputs['Points'], ir.inputs['Points']); L(ci.outputs[0], ir.inputs['Instance'])
ir.inputs['Pick Instance'].default_value = True
L(rand('INT', 0, 2, 11), ir.inputs['Instance Index'])
L(rand('FLOAT_VECTOR', (0, 0, 0), (0.4, 0.4, 6.283), 12), ir.inputs['Rotation'])
# size: mostly small, few big: square a 0..1 random, scale into 0.08..0.45
sq = N('ShaderNodeMath', operation='POWER', in_1=2.5); L(rand('FLOAT', 0.0, 1.0, 13), sq.inputs[0])
sz = N('ShaderNodeMath', operation='MULTIPLY_ADD', in_1=0.55, in_2=0.08); L(sq.outputs[0], sz.inputs[0])
L(sz.outputs[0], ir.inputs['Scale'])
# sink rocks slightly into the ground
sink = N('GeometryNodeTranslateInstances'); L(ir.outputs[0], sink.inputs['Instances'])
sink.inputs['Translation'].default_value = (0, 0, -0.05)

# grass
dg = N('GeometryNodeDistributePointsOnFaces', distribute_method='RANDOM')
L(terrain, dg.inputs['Mesh']); dg.inputs['Density'].default_value = 450.0
gsel = N('FunctionNodeCompare', data_type='FLOAT', operation='GREATER_THAN')
L(grass_mask.outputs[0], bx.en(gsel.inputs)[0]); bx.en(gsel.inputs)[1].default_value = 0.0
gsel_rand = N('FunctionNodeCompare', data_type='FLOAT', operation='LESS_THAN')     # thin out at the mask edge
L(rand('FLOAT', 0.0, 1.0, 14), bx.en(gsel_rand.inputs)[0]); L(grass_mask.outputs[0], bx.en(gsel_rand.inputs)[1])
L(bx.en(gsel_rand.outputs)[0], dg.inputs['Selection'])
L(gi.outputs['Seed'], dg.inputs['Seed'])
cone = N('GeometryNodeMeshCone', Vertices=3, Radius_Top=0.0, Radius_Bottom=0.012, Depth=0.28)
lift = N('GeometryNodeTransform'); L(cone.outputs['Mesh'], lift.inputs['Geometry'])
lift.inputs['Translation'].default_value = (0, 0, 0.14)
gm = N('GeometryNodeSetMaterial'); gm.inputs['Material'].default_value = grass_mat; L(lift.outputs[0], gm.inputs['Geometry'])
ig = N('GeometryNodeInstanceOnPoints')
L(dg.outputs['Points'], ig.inputs['Points']); L(gm.outputs[0], ig.inputs['Instance'])
L(rand('FLOAT_VECTOR', (-0.35, -0.35, 0), (0.35, 0.35, 6.283), 15), ig.inputs['Rotation'])
gs = rand('FLOAT_VECTOR', (0.7, 0.7, 0.5), (1.3, 1.3, 1.1), 16)
clump = N('ShaderNodeTexNoise', Scale=1.5, Detail=1.0)          # height clumps
ch = N('ShaderNodeMapRange', clamp=True); L(clump.outputs['Factor'], ch.inputs['Value'])
ch.inputs['From Min'].default_value, ch.inputs['From Max'].default_value = 0.35, 0.65
ch.inputs['To Min'].default_value, ch.inputs['To Max'].default_value = 0.35, 1.4
hz = N('ShaderNodeCombineXYZ', X=1.0, Y=1.0); L(ch.outputs['Result'], hz.inputs['Z'])
gsc = N('ShaderNodeVectorMath', operation='MULTIPLY'); L(gs, gsc.inputs[0]); L(hz.outputs[0], gsc.inputs[1])
L(gsc.outputs[0], ig.inputs['Scale'])

join = N('GeometryNodeJoinGeometry')
for g in (terrain, sink.outputs[0], ig.outputs[0]):
    L(g, join.inputs[0])
L(join.outputs[0], go.inputs['Geometry'])

# ---------------------------------------------------------------- scene
bx.camera((0, -6.0, 4.4), (0, 0.4, -0.7), 35)
sun = bx.light('SUN', (0, 0, 10), 2.5, 0, (1, 0.93, 0.82), (2, 3, 0), 'Sun')
sun.data.angle = math.radians(2)
bx.world_sky(strength=0.3, sun_elev_deg=35, sun_rot_deg=0).sun_disc = False
bx.setup_render('CYCLES', (640, 360), 32)


def set_input(name, value):
    sock = next(s for s in ng.interface.items_tree if getattr(s, 'in_out', '') == 'INPUT' and s.name == name)
    getattr(mod.properties.inputs, sock.identifier).value = value


paths = []
for seed, cov, dens in variants:
    set_input('Seed', int(seed)); set_input('Rock Coverage', cov); set_input('Rock Density', dens)
    dg_eval = host.evaluated_get(bpy.context.evaluated_depsgraph_get())
    print(f'VARIANT seed={int(seed)} cov={cov} dens={dens} -> terrain verts {len(dg_eval.data.vertices)}')
    paths.append(bx.render_still(os.path.join(outdir, f's{int(seed)}_c{cov}_d{dens}.png')))
if len(paths) > 1:
    bx.contact_sheet(paths, os.path.join(outdir, 'sheet.png'), cols=2)
bx.save_versioned('renders/ex4/meadow.blend')
