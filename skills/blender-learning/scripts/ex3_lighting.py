"""Ex3: one subject (the Ex2 material spheres), four lighting setups, one contact sheet.

setups: studio (3-point on a cyc), hdri (bundled courtyard + shadow catcher),
        golden (procedural sky, low sun), lowkey (single spot + rim + volumetric haze).
usage:  bl ex3_lighting.py <outdir> [setup ...]
"""
import sys, os, math
sys.path.insert(0, os.path.expanduser('~/AI/lib')); import bx, bpy, bmesh

a = bx.args()
outdir = bx.P(a[0] if a else 'renders/ex3/v1')
which = a[1:] or ['studio', 'hdri', 'golden', 'lowkey']
HDRI_DIR = '/app/blender/5.3/datafiles/studiolights/world'   # bundled in the Flatpak
bx.reset()

# ---- subject: append Ex2 materials from the saved blend (library load, link=False = append)
with bpy.data.libraries.load(bx.P('renders/ex2/materials_v002.blend'), link=False) as (src, dst):
    dst.materials = ['WornMetal', 'Marble', 'Fabric']
for i, mat in enumerate(dst.materials):
    o = bx.uv_sphere(mat.name, 0.9, 64, 32, ((i - 1) * 2.1, 0, 0.9))
    bx.smooth(o); bx.assign(o, mat)


# ---- cyclorama: floor that curves up into a back wall (no horizon line)
def cyc(name='Cyc', half_w=9.0, front=-14.0, back=3.0, r=2.0, top=9.0, arc_segs=12):
    prof = [(front, 0.0), (back - r, 0.0)]
    for k in range(1, arc_segs):
        t = (math.pi / 2) * k / arc_segs
        prof.append((back - r + r * math.sin(t), r - r * math.cos(t)))
    prof += [(back, r), (back, top)]

    def build(bm):
        rows = [[bm.verts.new((x, y, z)) for (y, z) in prof] for x in (-half_w, half_w)]
        for j in range(len(prof) - 1):
            bm.faces.new((rows[0][j], rows[1][j], rows[1][j + 1], rows[0][j + 1]))
    return bx.mesh_obj(name, build)


backdrop = cyc(); bx.smooth(backdrop)
bx.assign(backdrop, bx.material('Backdrop', (0.06, 0.06, 0.065), 0, 0.8))
ground = bx.plane('Ground', 80)
bx.assign(ground, bx.material('Ground', (0.16, 0.15, 0.14), 0, 0.85))

bx.camera((0, -10, 2.6), (0, 0, 0.85), 50)
bx.setup_render('CYCLES', (640, 270), 48)
sc = bpy.context.scene


# ---- reset helpers between setups
def clear_lights():
    for o in [o for o in bpy.data.objects if o.type == 'LIGHT']:
        bpy.data.objects.remove(o)


def reset_world():
    nt = sc.world.node_tree
    bgs = [n for n in nt.nodes if n.type == 'BACKGROUND']
    for n in [n for n in nt.nodes if n.type != 'OUTPUT_WORLD'] :
        if n != bgs[0]:   # never 'is': bpy hands out fresh wrappers
            nt.nodes.remove(n)
    out = next(n for n in nt.nodes if n.type == 'OUTPUT_WORLD')
    for l in list(out.inputs['Volume'].links):
        nt.links.remove(l)
    nt.links.new(bgs[0].outputs[0], out.inputs['Surface'])
    return nt, out


def show(obj, on):
    obj.hide_render = not on


# ---- the four setups
def studio():
    show(backdrop, True); show(ground, False); ground.is_shadow_catcher = False
    bx.world_color((0.02, 0.02, 0.025), 1.0)
    k, f, r = bx.three_point((0, 0, 0.9), key=600); f.data.energy = 60   # 10:1 key:fill
    sc.view_settings.look = 'None'


def hdri():
    # HDRI lights the scene, but camera rays see a plain backdrop (bundled HDRIs are low-res)
    show(backdrop, False); show(ground, True); ground.is_shadow_catcher = False
    bx.world_hdri(os.path.join(HDRI_DIR, 'courtyard.exr'), 1.0, rot_deg=60)
    nt = sc.world.node_tree
    out = next(n for n in nt.nodes if n.type == 'OUTPUT_WORLD')
    hdr_bg = next(n for n in nt.nodes if n.type == 'BACKGROUND')
    plain = nt.nodes.new('ShaderNodeBackground')
    plain.inputs['Color'].default_value = (0.03, 0.03, 0.035, 1)
    lp = nt.nodes.new('ShaderNodeLightPath')
    mx = nt.nodes.new('ShaderNodeMixShader')
    nt.links.new(lp.outputs['Is Camera Ray'], mx.inputs['Fac'])
    nt.links.new(hdr_bg.outputs[0], mx.inputs[1])      # fac 0: everything else sees the HDRI
    nt.links.new(plain.outputs[0], mx.inputs[2])       # fac 1: camera sees the plain colour
    nt.links.new(mx.outputs[0], out.inputs['Surface'])
    sc.view_settings.look = 'None'


def golden():
    show(backdrop, False); show(ground, True); ground.is_shadow_catcher = False
    sky = bx.world_sky(strength=0.25, sun_elev_deg=8, sun_rot_deg=120)
    print('sky_type', sky.sky_type)
    sc.view_settings.look = 'AgX - Punchy'


def lowkey():
    show(backdrop, True); show(ground, False); ground.is_shadow_catcher = False
    bx.world_color((0, 0, 0), 0.0)
    # backlight spot shining *toward* the camera: forward scattering makes the shaft visible
    spot = bx.light('SPOT', (-1.5, 2.2, 6.0), 4000, 0.1, (1, 0.88, 0.7), (0.3, -1.0, 0.0), 'Spot')
    spot.data.spot_size = math.radians(45); spot.data.spot_blend = 0.3
    bx.light('AREA', (-4.0, -4.0, 2.0), 60, 1.5, (0.5, 0.7, 1.0), (0, 0, 0.9), 'KeyCool')   # weak front key
    nt, out = reset_world()
    vol = nt.nodes.new('ShaderNodeVolumePrincipled')
    vol.inputs['Density'].default_value = float(os.environ.get('HAZE', 0.06))
    vol.inputs['Anisotropy'].default_value = 0.6
    nt.links.new(vol.outputs[0], out.inputs['Volume'])
    sc.view_settings.look = 'AgX - Medium High Contrast'


SETUPS = dict(studio=studio, hdri=hdri, golden=golden, lowkey=lowkey)
paths = []
for name in which:
    clear_lights(); reset_world()
    SETUPS[name]()
    paths.append(bx.render_still(os.path.join(outdir, f'{name}.png')))
    print('RENDERED', name)

if len(paths) == 4:
    bx.contact_sheet(paths, os.path.join(outdir, 'sheet.png'), cols=2)
bx.save_versioned('renders/ex3/lighting.blend')
