"""Ex1: hard-surface sci-fi power cell: beveled body, boolean vents/grooves, bolts."""
import sys, os, math; sys.path.insert(0, os.path.expanduser('~/AI/lib')); import bx
from mathutils import Vector
out = bx.args()[0] if bx.args() else os.path.expanduser('~/AI/renders/ex1/v1.png')
bx.reset()

body = bx.cube('Body', 2, (0, 0, 1), (1.2, 0.8, 1.0))
# cutters: vents on front, groove ring, top socket
cutters = []
for i in range(5):
    c = bx.cube(f'Vent{i}', 1, (-0.6 + i * 0.3, -0.8, 1.25), (0.12, 0.3, 0.7)); cutters.append(c)
# perimeter groove: a hollow frame cutter (outer box minus inner box) so it only bites 0.05 deep
groove = bx.cube('Groove', 1, (0, 0, 0.55), (2.6, 1.8, 0.07)); cutters.append(groove)
inner = bx.cube('GrooveInner', 1, (0, 0, 0.55), (2.3, 1.5, 0.2)); bx.boolean(groove, inner)
# shallow recessed side panels
for sx in (-1, 1):
    sp = bx.cube('SidePanel', 1, (sx * 1.2, 0, 1.25), (0.08, 1.0, 0.9)); cutters.append(sp)
sock = bx.cylinder('Socket', 0.35, 0.4, 48, (0, 0, 2.0)); cutters.append(sock)
for c in cutters:
    bx.boolean(body, c)
bx.bevel(body, width=0.04, segments=3, angle=30)
bx.smooth(body, 30)
# inner core in socket + bolts
core = bx.cylinder('Core', 0.25, 0.5, 48, (0, 0, 1.95)); bx.bevel(core, 0.02, 2); bx.smooth(core, 30)
bolts = []
for x in (-1.0, 1.0):
    for y in (-0.6, 0.6):
        b = bx.cylinder('Bolt', 0.1, 0.08, 6, (x, y, 2.02)); bx.bevel(b, 0.015, 2); bx.smooth(b, 30); bolts.append(b)

paint = bx.material('Paint', (0.32, 0.035, 0.02), 0.0, 0.4, **{'Coat Weight': 0.5, 'Coat Roughness': 0.1})
metal = bx.material('Steel', (0.6, 0.6, 0.62), 1.0, 0.3)
glow = bx.material('Glow', (0.0, 0.05, 0.2), 0, 0.2, **{'Emission Color': (0.0, 0.25, 1.0, 1), 'Emission Strength': 4.0})
bx.assign(body, paint); bx.assign(core, glow)
for b in bolts: bx.assign(b, metal)
floor = bx.plane('Floor', 40); bx.assign(floor, bx.material('Floor', (0.18, 0.18, 0.2), 0, 0.6))

bx.camera((5.5, -6.5, 4.2), (0, 0, 1.0), 55)
bx.three_point((0, 0, 1), key=450)
bx.world_color((0.03, 0.03, 0.035))
bx.setup_render('CYCLES', (640, 400), 48, look='AgX - Medium High Contrast')
ng, rl, out_n = bx.comp_effect('Bloom')
g = bx.comp_insert(ng, 'CompositorNodeGlare', rl.outputs['Image'], out_n.inputs['Image'],
                  Type='Bloom', Quality='High', Threshold=1.5, Strength=0.6, Size=0.6)
#print('GLARE inputs', [i.name for i in g.inputs], 'props', [k for k in g.bl_rna.properties.keys() if k not in ('rna_type','name','label','location','width','height','inputs','outputs')][:25])
bx.render_still(out)
bx.save_versioned(os.path.expanduser('~/AI/renders/ex1/hardsurface.blend'))
