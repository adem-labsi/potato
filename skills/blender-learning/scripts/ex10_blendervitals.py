"""Ex10: rebuild techniques read on instagram.com/blendervitals and check them in 5.3. args: test names"""
import os, sys, time, traceback
sys.path.insert(0, os.path.expanduser('~/AI/lib'))
import bpy, bx, math as M
OUT = os.path.expanduser('~/AI/renders/ex10'); sel = bx.args(); R = {}
def L(nt, a, b): nt.links.new(a, b)
def start(res=(480, 480), samples=32, engine='CYCLES', bg=(.01, .01, .012), view='AgX'):
    sc = bx.reset(); bx.setup_render(engine, res, samples, view=view); bx.world_color(bg, 1); return sc
def monkey(subd=2):
    bpy.ops.mesh.primitive_monkey_add(size=2); o = bpy.context.object; m = o.modifiers.new('s', 'SUBSURF'); m.levels = m.render_levels = subd; o.data.shade_smooth(); return o
def shot(n): t = time.time(); bx.render_still(f'{OUT}/{n}.png'); return time.time()-t
def bloom(strength=.6, size=.5, th=1.5, kind='Bloom', tint=None):
    ng, gi, go = bx.comp_effect(kind); g = bx.comp_insert(ng, 'CompositorNodeGlare', gi.outputs['Image'], go.inputs['Image']); bx.menu(g.inputs['Type'], kind)
    g.inputs['Threshold'].default_value = th; g.inputs['Strength'].default_value = strength
    if kind == 'Bloom': g.inputs['Size'].default_value = size
    if tint: g.inputs['Tint'].default_value = (*tint, 1)
    return g

def sunbeam():
    """cone + emissive principled; alpha = noise(Normal) * ramp(Generated Z) * (1-facing); object shadow off"""
    sc = start(bg=(.02, .02, .025)); bx.plane(size=20); bx.cube(size=1, loc=(0, 1, .5)); bx.light('SPOT', (-3, 2, 6), 800, .2, (1, .8, .6), (0, 0, 0))
    bpy.ops.mesh.primitive_cone_add(vertices=64, radius1=1.1, radius2=.35, depth=6, end_fill_type='NOTHING'); o = bpy.context.object; o.data.shade_smooth(); o.location = (-1.5, 1, 3); o.rotation_euler = (0, .45, 0)
    m = bx.material('Beam', (.9, .9, .9)); nt = m.node_tree; b = bx.bsdf(m); tc = nt.nodes.new('ShaderNodeTexCoord'); n = bx.noise(nt, tc.outputs['Normal'], 5, 2); s = nt.nodes.new('ShaderNodeSeparateXYZ'); L(nt, tc.outputs['Generated'], s.inputs[0])
    r = bx.ramp(nt, [(0, (0, 0, 0)), (.48, (1, 1, 1)), (1, (0, 0, 0))]); L(nt, s.outputs['Z'], r.inputs[0]); lw = nt.nodes.new('ShaderNodeLayerWeight'); lw.inputs['Blend'].default_value = .9; inv = bx.math(nt, 'SUBTRACT', 1., lw.outputs['Facing'])
    a = bx.mix(nt, n.outputs['Color'], r.outputs['Color'], 1., blend='MULTIPLY'); a = bx.mix(nt, a, inv, 1., blend='MULTIPLY'); L(nt, a, b.inputs['Alpha']); b.inputs['Emission Color'].default_value = (1, .6, .35, 1); b.inputs['Emission Strength'].default_value = 5
    bx.assign(o, m); o.visible_shadow = False; bx.camera((0, -9, 3), (-.5, 1, 2.2), 40); shot('warm'); R['fake beam render s'] = round(shot('sunbeam_fake'), 2)
    o.hide_render = True; w = sc.world.node_tree; v = w.nodes.new('ShaderNodeVolumePrincipled'); v.inputs['Density'].default_value = .04; v.inputs['Anisotropy'].default_value = .6; L(w, v.outputs[0], next(x for x in w.nodes if x.type == 'OUTPUT_WORLD').inputs['Volume']); R['real volume render s'] = round(shot('sunbeam_volume'), 2)

def hologram():
    start(); o = monkey(); m = bpy.data.materials.new('Holo'); nt = m.node_tree; nt.nodes.clear(); N = nt.nodes.new; tc = N('ShaderNodeTexCoord'); w = N('ShaderNodeTexWave'); w.bands_direction = 'Z'; w.inputs['Scale'].default_value = 15; L(nt, tc.outputs['Object'], w.inputs['Vector'])
    f = w.inputs['Phase Offset'].driver_add('default_value'); f.driver.expression = 'frame/4'; r = bx.ramp(nt, [(.6, (0, 0, 0)), (.8, (1, 1, 1))]); L(nt, w.outputs['Factor'], r.inputs[0]); lw = N('ShaderNodeLayerWeight'); lw.inputs['Blend'].default_value = .4
    x = bx.math(nt, 'ADD', bx.math(nt, 'MULTIPLY', r.outputs['Color'], .5), bx.math(nt, 'POWER', lw.outputs['Facing'], 2.)); x = bx.math(nt, 'ADD', x, .08); wn = N('ShaderNodeTexWhiteNoise'); wn.noise_dimensions = '1D'; f = wn.inputs['W'].driver_add('default_value'); f.driver.expression = 'frame'
    mr = N('ShaderNodeMapRange'); L(nt, wn.outputs['Value'], mr.inputs['Value']); mr.inputs['To Min'].default_value = .75; x = bx.math(nt, 'MULTIPLY', bx.math(nt, 'MULTIPLY', x, mr.outputs['Result']), 6.)
    e = N('ShaderNodeEmission'); e.inputs['Color'].default_value = (.07, .66, 1, 1); L(nt, x, e.inputs['Strength']); t = N('ShaderNodeBsdfTransparent'); a = N('ShaderNodeAddShader'); L(nt, e.outputs[0], a.inputs[0]); L(nt, t.outputs[0], a.inputs[1]); ou = N('ShaderNodeOutputMaterial'); L(nt, a.outputs[0], ou.inputs['Surface']); bx.assign(o, m)
    bx.camera((2.4, -5, 1), (0, 0, 0), 50); bloom(.4); shot('hologram')

def dissolve():
    sc = start(); o = monkey(); bx.light('AREA', (-4, -4, 4), 400, 3); m = bx.material('Dissolve', (.08, .08, .4), 1., .5); nt = m.node_tree; b = bx.bsdf(m); N = nt.nodes.new; tc = N('ShaderNodeTexCoord'); n = bx.noise(nt, tc.outputs['Object'], 5, 12, .5, .8)
    v = bx.mix(nt, n.outputs['Factor'], tc.outputs['Object'], .561); mp = N('ShaderNodeMapping'); L(nt, v, mp.inputs['Vector']); g = N('ShaderNodeTexGradient'); L(nt, mp.outputs[0], g.inputs[0]); r1 = bx.ramp(nt, [(.07, (0, 0, 0)), (.113, (1, 1, 1))]); L(nt, g.outputs['Factor'], r1.inputs[0])
    r2 = bx.ramp(nt, [(.078, (0, 0, 0)), (.13, (1, .05, 0)), (.18, (.1, .005, 0)), (.23, (0, 0, 0))]); L(nt, g.outputs['Factor'], r2.inputs[0]); L(nt, r2.outputs['Color'], b.inputs['Emission Color']); b.inputs['Emission Strength'].default_value = 20
    ms = N('ShaderNodeMixShader'); tr = N('ShaderNodeBsdfTransparent'); L(nt, r1.outputs['Color'], ms.inputs[0]); L(nt, tr.outputs[0], ms.inputs[1]); L(nt, b.outputs[0], ms.inputs[2]); L(nt, ms.outputs[0], next(x for x in nt.nodes if x.type == 'OUTPUT_MATERIAL').inputs['Surface']); bx.assign(o, m); bx.camera((1.6, -5, .6), (0, 0, 0), 50); bloom(.8)
    for x in (.25, -.1, -.4): mp.inputs['Location'].default_value[0] = x; shot(f'dissolve_{int((x+1)*100):03d}')

def trail():
    """image squeezed to a sliver in U, so only V varies -> long streaks along a ribbon"""
    import numpy as np
    start(); im = bpy.data.images.new('src', 64, 512); rng = np.random.default_rng(3); rows = np.zeros((512, 3))
    for _ in range(26): c = rng.integers(20, 490); w = rng.uniform(1, 7); col = np.array([(1, .62, .12), (.1, .45, 1), (1, .9, .7)][rng.integers(3)])*rng.uniform(.3, 1); rows += np.exp(-((np.arange(512)-c)/w)**2)[:, None]*col
    px = np.ones((512, 64, 4)); px[:, :, :3] = np.clip(rows, 0, 1)[:, None]; px[:, :, :3] *= rng.uniform(.2, 1, (1, 64, 1)); im.pixels.foreach_set(px.astype('f4').ravel()); im.update()
    n = 240; vs = []; fs = []
    for i in range(n+1):
        t = i/n; x = -9+18*t; y = 3*M.sin(t*6); z = 1.2+1.1*M.sin(t*5+1); h = .55; a = 1.2*M.sin(t*4); vs += [(x, y-h*M.sin(a), z-h*M.cos(a)), (x, y+h*M.sin(a), z+h*M.cos(a))]
        if i < n: k = 2*i; fs.append((k, k+2, k+3, k+1))
    for nm, squeeze in (('full', 1.), ('squeezed', .004)):
        me = bpy.data.meshes.new(nm); me.from_pydata(vs, [], fs); uv = me.uv_layers.new()
        for p in me.polygons:
            for li, vi in zip(p.loop_indices, p.vertices): uv.data[li].uv = (.5+(vi//2/n-.5)*squeeze, vi % 2)
        o = bx.link(bpy.data.objects.new(nm, me)); m = bx.material(nm, (0, 0, 0)); nt = m.node_tree; b = bx.bsdf(m); t = nt.nodes.new('ShaderNodeTexImage'); t.image = im; r = bx.ramp(nt, [(.05, (0, 0, 0)), (.695, (1, 1, 1))]); L(nt, t.outputs['Color'], r.inputs[0]); L(nt, r.outputs['Color'], b.inputs['Alpha']); L(nt, t.outputs['Color'], b.inputs['Emission Color']); b.inputs['Emission Strength'].default_value = 20; bx.assign(o, m); o.hide_render = True
    g = bx.plane(size=60); bx.assign(g, bx.material('floor', (.01, .012, .02), 0, .15)); bx.camera((-7, -9, 2.6), (1, 0, 1.2), 30); bloom(.25, th=2)
    for nm in ('full', 'squeezed'): bpy.data.objects[nm].hide_render = False; shot('trail_'+nm); bpy.data.objects[nm].hide_render = True

def flicker(base=10):
    sc = start(); l = bx.light('SPOT', (0, 0, 4), base, .1); l.data.keyframe_insert('energy', frame=1); fc = bx.fcurves(l.data)[0]
    for scale, st in ((1., 200.), (6., 200.)):
        for m in list(fc.modifiers): fc.modifiers.remove(m)
        m = fc.modifiers.new('NOISE'); m.scale = scale; m.strength = st; v = []
        for f in range(1, 121): sc.frame_set(f); v.append(l.data.energy)
        d = sum(abs(a-b) for a, b in zip(v, v[1:]))/119; R[f'flicker key {base} scale {scale} strength {st}'] = dict(min=round(min(v), 1), max=round(max(v), 1), mean_step=round(d, 1), negative_frames=sum(x < 0 for x in v))

def flicker_ok(): flicker(70)

def lightgroups():
    sc = start((320, 320), 64); sc.cycles.use_denoising = False; sc.cycles.use_adaptive_sampling = False; sc.cycles.seed = 1; bx.plane(size=20); monkey().location = (0, 0, 1); a = bx.light('AREA', (-4, -3, 4), 300, 1, (1, .6, .2)); b = bx.light('AREA', (4, -3, 4), 300, 1, (.2, .5, 1)); vl = bpy.context.view_layer
    for nm, o in (('Warm', a), ('Cool', b), ('World', sc.world)): vl.lightgroups.add(name=nm); o.lightgroup = nm
    bx.camera((0, -7, 2.5), (0, 0, 1), 50); shot('lg_combined'); ng, rl, go = bx.compositor(); R['lightgroup passes'] = [s.name for s in rl.outputs if s.enabled]
    ps = [rl.outputs[f'Combined_{k}'] for k in ('Warm', 'Cool', 'World')]
    def add(f): x = bx.mix(ng, ps[0], ps[1], 1., blend='ADD') if f == 1 else bx.mix(ng, ps[0], ps[1], f, blend='ADD'); x = bx.mix(ng, x, ps[2], 1., blend='ADD'); L(ng, x, go.inputs['Image'])
    add(1); shot('lg_sum'); R['sum of groups vs combined, mean diff'] = round(float(bx.image_diff(f'{OUT}/lg_combined.png', f'{OUT}/lg_sum.png')), 5); add(.15); shot('lg_cool_down')

def slices():
    sc = start(bg=(.35, .35, .37)); sc.cycles.transparent_max_bounces = 32; c = bpy.data.curves.new('T', 'FONT'); c.body = 'S'; c.font = bpy.data.fonts.load('/app/blender/5.3/datafiles/fonts/Inter.woff2'); c.align_x = 'CENTER'; c.align_y = 'CENTER'; c.size = 3; o = bx.link(bpy.data.objects.new('T', c)); ng, gi, go = bx.gn_modifier(o)
    N = ng.nodes.new; gi2i = N('GeometryNodeCurveToMesh'); fc = N('GeometryNodeFillCurve'); ln = N('GeometryNodeMeshLine'); ln.inputs['Count'].default_value = 60; ln.inputs['Offset'].default_value = (0, 0, -.014); ip = N('GeometryNodeInstanceOnPoints'); rz = N('GeometryNodeRealizeInstances'); sm = N('GeometryNodeSetMaterial')
    L(ng, gi.outputs[0], fc.inputs['Curve']); L(ng, ln.outputs[0], ip.inputs['Points']); L(ng, fc.outputs[0], ip.inputs['Instance']); L(ng, ip.outputs[0], rz.inputs[0]); L(ng, rz.outputs[0], sm.inputs['Geometry']); L(ng, sm.outputs[0], go.inputs[0])
    m = bx.material('Slice', (.85, .85, .87), 0, .4); nt = m.node_tree; b = bx.bsdf(m); n = bx.noise(nt, bx.coords(nt, 'Object'), 1.6, 2, .4, .6); r = bx.ramp(nt, [(0, (0, 0, 0)), (.47, (1, 1, 1))]); r.color_ramp.interpolation = 'CONSTANT'; L(nt, n.outputs['Factor'], r.inputs[0]); L(nt, r.outputs['Color'], b.inputs['Alpha']); e = bx.ramp(nt, [(0, (0, 0, 0)), (.47, (1, .05, .1)), (.49, (0, 0, 0))]); e.color_ramp.interpolation = 'CONSTANT'; L(nt, n.outputs['Factor'], e.inputs[0]); L(nt, e.outputs['Color'], b.inputs['Emission Color']); b.inputs['Emission Strength'].default_value = 12
    sm.inputs['Material'].default_value = m; bx.light('AREA', (-3, 3, 5), 300, 3); bx.camera((1.6, -2.4, 5.5), (0, 0, -.4), 50); shot('sliced_text')

def dust():
    sc = start(bg=(.004, .004, .006)); o = bx.cube(size=4, loc=(0, 0, 0)); ng, gi, go = bx.gn_modifier(o); N = ng.nodes.new; mv = N('GeometryNodeMeshToVolume'); dp = N('GeometryNodeDistributePointsInVolume'); dp.inputs['Density'].default_value = 60; ic = N('GeometryNodeMeshIcoSphere'); ic.inputs['Radius'].default_value = .5; ip = N('GeometryNodeInstanceOnPoints'); sp = N('GeometryNodeSetPosition'); sm = N('GeometryNodeSetMaterial'); rv = N('FunctionNodeRandomValue')
    s = {x.name: x for x in bx.en(rv.inputs)}; s['Min'].default_value = .01; s['Max'].default_value = .035; nz = N('ShaderNodeTexNoise'); nz.noise_dimensions = '4D'; f = nz.inputs['W'].driver_add('default_value'); f.driver.expression = 'frame/150'; sb = N('ShaderNodeVectorMath'); sb.operation = 'SUBTRACT'; sb.inputs[1].default_value = (.5, .5, .5)
    for a, b in ((gi.outputs[0], mv.inputs['Mesh']), (mv.outputs[0], dp.inputs[0]), (dp.outputs[0], ip.inputs['Points']), (ic.outputs['Mesh'], ip.inputs['Instance']), (bx.en(rv.outputs)[0], ip.inputs['Scale']), (ip.outputs[0], sp.inputs['Geometry']), (nz.outputs['Color'], sb.inputs[0]), (sb.outputs[0], sp.inputs['Offset']), (sp.outputs[0], sm.inputs['Geometry']), (sm.outputs[0], go.inputs[0])): L(ng, a, b)
    sm.inputs['Material'].default_value = bx.material('Dust', (.9, .8, .6)); bx.light('SPOT', (-3, 3, 4), 2500, .1, (1, .75, .4), (0, 0, 0)).data.spot_size = .5; bx.camera((0, -7, .5), (0, 0, 0), 45); shot('dust_f001'); sc.frame_set(60); shot('dust_f060'); R['dust moved between frames, diff'] = round(float(bx.image_diff(f'{OUT}/dust_f001.png', f'{OUT}/dust_f060.png')), 4)

def flare():
    start((640, 360)); o = bx.uv_sphere(r=.12, loc=(-1.6, 0, .9)); bx.assign(o, bx.material('E', (0, 0, 0), **{'Emission Color': (1, .8, .5, 1), 'Emission Strength': 80.})); bx.cube(size=1.2, loc=(.6, 0, 0)); bx.light('AREA', (-3, -3, 3), 60, 1); bx.camera((0, -7, .5), (0, 0, .3), 45); bloom(.1, .5, 20); g = bloom(.08, th=20, kind='Ghosts', tint=(1, .65, .2)); R['ghost inputs'] = [s.name for s in g.inputs if s.enabled]; shot('flare_both')

def proximity():
    """Vertex Weight Proximity -> Displace -> essentials 'Instance on Elements'"""
    src = '/app/blender/5.3/datafiles/assets/nodes/geometry_nodes_essentials.blend'
    sc = start(bg=(.25, .25, .27))
    with bpy.data.libraries.load(src, link=False) as (s, d): R['essentials'] = [n for n in s.node_groups if not n.startswith('.')]; d.node_groups = ['Instance on Elements'] if 'Instance on Elements' in s.node_groups else []
    bpy.ops.mesh.primitive_grid_add(x_subdivisions=40, y_subdivisions=12, size=2); o = bpy.context.object; o.scale = (5, 1.5, 1); bpy.ops.object.transform_apply(scale=True); vg = o.vertex_groups.new(name='Group'); vg.add(list(range(len(o.data.vertices))), 1., 'REPLACE'); em = bx.link(bpy.data.objects.new('E', None)); em.location = (-3, 0, .3); c = bx.cube('C', 1.); c.hide_render = True; bx.assign(c, bx.material('c', (.5, .1, .1)))
    m = o.modifiers.new('p', 'VERTEX_WEIGHT_PROXIMITY'); m.vertex_group = 'Group'; m.target = em; m.proximity_mode = 'GEOMETRY'; m.proximity_geometry = {'VERTEX'}; m.min_dist = 2; m.max_dist = 0; m.falloff_type = 'SMOOTH'; d = o.modifiers.new('d', 'DISPLACE'); d.strength = 1.5; d.mid_level = 0; d.vertex_group = 'Group'
    ng = bpy.data.node_groups.get('Instance on Elements')
    if ng: g = o.modifiers.new('i', 'NODES'); g.node_group = ng; R['IoE sockets'] = [(i.name, i.socket_type) for i in ng.interface.items_tree if getattr(i, 'in_out', '') == 'INPUT']; bx.gn_set_input(g, 'Object', c); bx.gn_set_input(g, 'Scale', (.22, .22, .22))
    bx.light('AREA', (-4, -5, 6), 900, 3); bx.camera((-1, -9, 6), (0, 0, 0), 40); shot('proximity_a'); em.location.x = 3; shot('proximity_b')

T = [sunbeam, hologram, dissolve, trail, flicker, flicker_ok, lightgroups, slices, dust, flare, proximity]
for f in T:
    if sel and f.__name__ not in sel: continue
    try: f(); print('RESULT', f.__name__, 'ok', flush=True)
    except Exception: print('RESULT', f.__name__, 'FAIL', traceback.format_exc()[-700:], flush=True)
for k, v in R.items(): print('VALUE', k, v)
