"""Ex2: three procedural materials: worn metal, marble, fabric, with bump + roughness variation."""
import sys, os, math; sys.path.insert(0, os.path.expanduser('~/AI/lib')); import bx
out = bx.args()[0] if bx.args() else 'renders/ex2/v1.png'
bx.reset()

def worn_metal():
    m = bx.material('WornMetal'); nt = m.node_tree; b = bx.bsdf(m)
    v = bx.coords(nt, 'Object')
    edge_wear = bx.noise(nt, v, 6, 8, 0.65)
    cluster = bx.noise(nt, v, 1.5, 2, 0.5)          # low-freq: where wear is allowed at all
    wear = bx.math(nt, 'MULTIPLY', edge_wear.outputs['Factor'], bx.math(nt, 'MULTIPLY', cluster.outputs['Factor'], 1.6))
    # mask: 1 = paint, 0 = bare steel; only the lowest values of the product chip
    mask = bx.ramp(nt, [(0.30, (0, 0, 0)), (0.34, (1, 1, 1))]); nt.links.new(wear, mask.inputs['Factor'])
    scratches = nt.nodes.new('ShaderNodeTexWave'); scratches.wave_type = 'BANDS'
    bx.connect(nt, bx.coords(nt, 'Object', 1.0), scratches.inputs['Vector'])
    scratches.inputs['Scale'].default_value = 40; scratches.inputs['Distortion'].default_value = 25
    scratches.inputs['Detail'].default_value = 6
    paint = (0.015, 0.05, 0.12); steel = (0.62, 0.62, 0.64)
    col = bx.mix(nt, steel, paint, mask.outputs['Color'])
    bx.connect(nt, col, b.inputs['Base Color'])
    nt.links.new(bx.math(nt, 'SUBTRACT', 1.0, mask.outputs['Color']), b.inputs['Metallic'])
    grime = bx.noise(nt, v, 25, 6, 0.6)
    rough = bx.ramp(nt, [(0.3, (0.2, 0.2, 0.2)), (0.7, (0.55, 0.55, 0.55))]); nt.links.new(grime.outputs['Factor'], rough.inputs['Factor'])
    nt.links.new(bx.mix(nt, rough.outputs['Color'], (0.45,0.45,0.45,1), mask.outputs['Color']), b.inputs['Roughness'])
    h = bx.math(nt, 'ADD', mask.outputs['Color'], bx.math(nt, 'MULTIPLY', scratches.outputs['Factor'], 0.15))
    nt.links.new(bx.bump(nt, h, 0.4, 0.01), b.inputs['Normal'])
    return m

def marble():
    m = bx.material('Marble'); nt = m.node_tree; b = bx.bsdf(m)
    v = bx.coords(nt, 'Object')
    warp = bx.noise(nt, v, 2.5, 6, 0.55)
    wave = nt.nodes.new('ShaderNodeTexWave'); wave.wave_type = 'BANDS'; wave.bands_direction = 'DIAGONAL'
    wave.wave_profile = 'SIN'
    warped = bx.mix(nt, v, warp.outputs['Color'], 0.35, 'VECTOR')   # domain warp: bend coords by noise
    nt.links.new(warped, wave.inputs['Vector'])
    wave.inputs['Scale'].default_value = 0.8; wave.inputs['Distortion'].default_value = 6
    wave.inputs['Detail'].default_value = 8; wave.inputs['Detail Roughness'].default_value = 0.6
    veins = bx.ramp(nt, [(0.0, (0.38, 0.38, 0.40)), (0.04, (0.80, 0.80, 0.78)), (0.3, (0.90, 0.89, 0.86)), (1.0, (0.93, 0.92, 0.89))])
    nt.links.new(wave.outputs['Factor'], veins.inputs['Factor'])
    bx.connect(nt, veins.outputs['Color'], b.inputs['Base Color'])
    b.inputs['Roughness'].default_value = 0.12
    b.inputs['Subsurface Weight'].default_value = 0.15
    b.inputs['Subsurface Radius'].default_value = (0.4, 0.3, 0.25)
    b.inputs['Coat Weight'].default_value = 0.4
    nt.links.new(bx.bump(nt, wave.outputs['Factor'], 0.05, 0.005), b.inputs['Normal'])
    return m

def fabric():
    m = bx.material('Fabric'); nt = m.node_tree; b = bx.bsdf(m)
    v = bx.coords(nt, 'UV', 1.0)
    weave = []
    for axis, rot in (('X', 0.0), ('Y', math.pi / 2)):
        w = nt.nodes.new('ShaderNodeTexWave'); w.wave_type = 'BANDS'; w.bands_direction = axis
        nt.links.new(v, w.inputs['Vector']); w.inputs['Scale'].default_value = 50
        w.inputs['Distortion'].default_value = 0.5
        weave.append(w.outputs['Factor'])
    checker = nt.nodes.new('ShaderNodeTexChecker'); nt.links.new(v, checker.inputs['Vector']); checker.inputs['Scale'].default_value = 50
    h = bx.mix(nt, weave[0], weave[1], checker.outputs['Factor'], 'FLOAT')
    fuzz = bx.noise(nt, bx.coords(nt, 'Object'), 60, 3, 0.7)
    tone = bx.ramp(nt, [(0.0, (0.08, 0.008, 0.012)), (1.0, (0.24, 0.02, 0.03))]); nt.links.new(h, tone.inputs['Factor'])
    bx.connect(nt, tone.outputs['Color'], b.inputs['Base Color'])
    nt.links.new(bx.math(nt, 'MULTIPLY_ADD', fuzz.outputs['Factor'], 0.2), b.inputs['Roughness'])
    b.inputs['Roughness'].links[0].from_node.inputs[2].default_value = 0.75
    b.inputs['Sheen Weight'].default_value = 0.5; b.inputs['Sheen Roughness'].default_value = 0.4
    b.inputs['Sheen Tint'].default_value = (0.9, 0.3, 0.3, 1)
    nt.links.new(bx.bump(nt, h, 0.5, 0.004), b.inputs['Normal'])
    return m

mats = [worn_metal(), marble(), fabric()]
for i, mat in enumerate(mats):
    o = bx.uv_sphere(mat.name, 0.9, 64, 32, ((i - 1) * 2.1, 0, 0.9))
    # UVs for fabric: uv_sphere via bmesh has no UVs unless calc_uvs
    bx.smooth(o); bx.assign(o, mat)
floor = bx.plane('Floor', 30); bx.assign(floor, bx.material('Floor', (0.12, 0.12, 0.13), 0, 0.7))
bx.camera((0, -10, 2.6), (0, 0, 0.85), 50)
bx.three_point((0, 0, 1), key=400)
bx.world_color((0.05, 0.05, 0.06))
bx.setup_render('CYCLES', (720, 300), 64)
bx.render_still(out)
bx.save_versioned('renders/ex2/materials.blend')
