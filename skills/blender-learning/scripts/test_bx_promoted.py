"""Smoke-test the helpers promoted in Phase 4. Prints PASS/FAIL per helper."""
import sys, os, math
sys.path.insert(0, os.path.expanduser('~/AI/lib')); import bx, bpy

out = bx.P('tmp/test_promoted'); os.makedirs(out, exist_ok=True)
results = {}


def check(name, cond, info=''):
    results[name] = bool(cond)
    print('PASS' if cond else 'FAIL', name, info)


bx.reset()
# menu(): Glare type on a compositor effect
ng, gi, go = bx.comp_effect('T')
g = bx.comp_insert(ng, 'CompositorNodeGlare', gi.outputs['Image'], go.inputs['Image'])
check('menu', bx.menu(g.inputs['Type'], 'NotAType', 'Bloom') == 'Bloom' and g.inputs['Type'].default_value == 'Bloom')

# gn_set_input(): exposed int changes the evaluated result
host = bx.mesh_obj('H', lambda bm: None)
gng, ggi, ggo = bx.gn_modifier(host, 'G')
s = gng.interface.new_socket('Count', in_out='INPUT', socket_type='NodeSocketInt'); s.default_value = 3
line = gng.nodes.new('GeometryNodeMeshLine'); gng.links.new(ggi.outputs['Count'], line.inputs['Count'])
gng.links.new(line.outputs[0], ggo.inputs['Geometry'])
mod = host.modifiers['G']
bx.gn_set_input(mod, 'Count', 7)
ev = host.evaluated_get(bpy.context.evaluated_depsgraph_get())
check('gn_set_input', len(ev.data.vertices) == 7, f'verts={len(ev.data.vertices)}')

# turntable() + frame_table(): rotation at frames 1, 25, 49 (N=48 → 0°, 180°, 360°==0°)
cube = bx.cube('C', 1.0, (0, 0, 0.5))
tt = bx.turntable([cube], 48)
rows = bx.frame_table([1, 25, 49], rotz=lambda: math.degrees(tt.rotation_euler[2]))
check('turntable+frame_table', [r[1] for r in rows] == [0.0, 180.0, 360.0], str(rows))

# world_hdri_hidden() + render + image_diff() + strobe()
bx.world_hdri_hidden('studio', 1.0)
bx.camera((3, -3, 2), (0, 0, 0.5), 50)
bx.setup_render('CYCLES', (160, 90), 8)
p1 = bx.render_still(f'{out}/f1.png')
p1b = bx.render_still(f'{out}/f1b.png')
bpy.context.scene.frame_set(7)                      # 45°: a cube looks identical after 90°
p13 = bx.render_still(f'{out}/f13.png')
d_same, d_diff = bx.image_diff(p1, p1b), bx.image_diff(p1, p13)
check('image_diff', d_same < 1e-4 < d_diff, f'same={d_same:.5f} diff={d_diff:.5f}')
st = bx.strobe([p1, p13], f'{out}/strobe.png')
check('strobe', os.path.getsize(st) > 1000)
sc = bpy.context.scene
for fx in list(sc.compositor_effects):              # the Glare from the menu() test blooms the frame unevenly
    sc.compositor_effects.remove(fx)


def corners(p, n=12):
    """Mean of n×n patches in the top-left / top-right corners (single pixels carry dither + denoise grain)."""
    import numpy as np
    im = bpy.data.images.load(p); W, H = im.size
    px = np.array(im.pixels[:], dtype=np.float32).reshape(H, W, 4)[..., :3]
    return float(px[H - n:, :n].mean()), float(px[H - n:, W - n:].mean())


hid = corners(bx.render_still(f'{out}/hidden.png'))
wnt = sc.world.node_tree                                             # control: wire the HDRI straight to the output
hdr = next(n for n in wnt.nodes if n.type == 'BACKGROUND' and n.inputs['Color'].is_linked)
wnt.links.new(hdr.outputs[0], next(n for n in wnt.nodes if n.type == 'OUTPUT_WORLD').inputs['Surface'])
vis = corners(bx.render_still(f'{out}/visible.png'))
check('world_hdri_hidden', abs(hid[0] - hid[1]) < 0.01 and abs(vis[0] - vis[1]) > 0.01,
      f'hidden corners {hid[0]:.3f}/{hid[1]:.3f}  visible corners {vis[0]:.3f}/{vis[1]:.3f}')
# bx.smooth(angle_deg=…) calls Mesh.set_sharp_from_angle, which the cheatsheet says does not exist
try:
    sm = bx.cube('S', 1.0); bx.smooth(sm, 30)
    check('smooth(angle_deg)', True)
except Exception as e:
    check('smooth(angle_deg)', False, repr(e))
print('SUMMARY', sum(results.values()), '/', len(results))
