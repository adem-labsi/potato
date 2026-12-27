"""bx: small, verified helpers for headless Blender 5.3 scripting.

Import from a script run with:
  blender -b --factory-startup --python script.py -- [args]
and put the skill's `lib/` directory on sys.path (or copy it next to your script).
Every API used here was introspected on 5.3.0 (see notes/introspection-5.3.txt).
"""
import bpy, bmesh, math, os, sys
import math as _m   # module alias: bx.math() (shader Math node helper) shadows `math` below
from mathutils import Vector

AI = os.environ.get('BLENDER_LEARNING_HOME') or os.path.dirname(os.path.dirname(os.path.abspath(__file__)))


def P(path):
    """Resolve a path: ~ expanded, relative paths are relative to the hub working
    directory (AGENT_HUB_CWD) or the current directory."""
    path = os.path.expanduser(path)
    if os.path.isabs(path):
        return path
    return os.path.join(os.environ.get('AGENT_HUB_CWD') or os.getcwd(), path)


def args():
    """Arguments after `--` on the Blender command line."""
    return sys.argv[sys.argv.index('--') + 1:] if '--' in sys.argv else []


# ---------------------------------------------------------------- scene
def reset():
    """Empty scene (keeps the default Scene + World datablock)."""
    bpy.ops.wm.read_factory_settings(use_empty=True)
    sc = bpy.context.scene
    if sc.world is None:
        sc.world = bpy.data.worlds.new('World')
    return sc


def enable_gpu(kind_order=('OPTIX', 'CUDA', 'HIP', 'ONEAPI', 'METAL')):
    """Turn on Cycles GPU devices. --factory-startup forgets the user's prefs,
    so this must run in every headless script. Returns the backend used or None."""
    prefs = bpy.context.preferences.addons['cycles'].preferences
    for kind in kind_order:
        try:
            prefs.compute_device_type = kind
        except TypeError:
            continue
        prefs.refresh_devices()
        devs = [d for d in prefs.devices if d.type == kind]
        if devs:
            for d in prefs.devices:
                d.use = d.type == kind
            bpy.context.scene.cycles.device = 'GPU'
            return kind
    prefs.compute_device_type = 'NONE'
    bpy.context.scene.cycles.device = 'CPU'
    return None


def setup_render(engine='CYCLES', res=(640, 360), samples=32, pct=100,
                 view='AgX', look=None, film_transparent=False):
    sc = bpy.context.scene
    r = sc.render
    r.engine = engine                      # valid: CYCLES, BLENDER_EEVEE, BLENDER_WORKBENCH
    r.resolution_x, r.resolution_y = res
    r.resolution_percentage = pct
    r.film_transparent = film_transparent
    if engine == 'CYCLES':
        enable_gpu()
        sc.cycles.samples = samples
        sc.cycles.use_adaptive_sampling = True
        sc.cycles.use_denoising = True
    elif engine == 'BLENDER_EEVEE':
        sc.eevee.taa_render_samples = samples
        sc.eevee.use_raytracing = True
        sc.eevee.use_shadows = True
    sc.view_settings.view_transform = view  # enum only lists items on an instance
    if look:
        sc.view_settings.look = look
    return sc


def render_still(path):
    """Render the current frame to a PNG path (directories created)."""
    sc = bpy.context.scene
    path = P(path)
    os.makedirs(os.path.dirname(path), exist_ok=True)
    ims = sc.render.image_settings
    ims.media_type = 'IMAGE'
    ims.file_format = 'PNG'
    sc.render.filepath = path
    bpy.ops.render.render(write_still=True)
    return path


def render_video(path, fps=24, codec='H264', container='MPEG4', crf='MEDIUM'):
    """5.x: FFMPEG is only a valid file_format after media_type='VIDEO'."""
    sc = bpy.context.scene
    path = P(path)
    os.makedirs(os.path.dirname(path), exist_ok=True)
    r = sc.render
    r.fps = fps
    r.image_settings.media_type = 'VIDEO'
    r.image_settings.file_format = 'FFMPEG'
    r.ffmpeg.format = container
    r.ffmpeg.codec = codec
    r.ffmpeg.constant_rate_factor = crf
    r.filepath = path
    bpy.ops.render.render(animation=True)


def render_frames(dirpath, prefix='f_'):
    """Render the frame range as numbered PNGs (for an external ffmpeg encode)."""
    sc = bpy.context.scene
    dirpath = P(dirpath)
    os.makedirs(dirpath, exist_ok=True)
    sc.render.image_settings.media_type = 'IMAGE'
    sc.render.image_settings.file_format = 'PNG'
    sc.render.filepath = os.path.join(dirpath, prefix)
    bpy.ops.render.render(animation=True)


def sources_root(path):
    """The project's sources folder a file belongs to: the nearest folder up named 'sources', else its own folder."""
    d = os.path.dirname(os.path.abspath(path))
    while True:
        if os.path.basename(d) == 'sources':
            return d
        up = os.path.dirname(d)
        if up == d:
            return os.path.dirname(os.path.abspath(path))
        d = up


def _media_refs():
    """(datablock, attribute, kind) for every file the open .blend uses."""
    refs = []
    for coll, kind in ((bpy.data.images, 'images'), (bpy.data.movieclips, 'footage'), (bpy.data.sounds, 'sound'),
                       (bpy.data.fonts, 'fonts'), (bpy.data.libraries, 'linked'), (bpy.data.cache_files, 'caches'),
                       (getattr(bpy.data, 'volumes', []), 'volumes')):
        for d in coll:
            if getattr(d, 'packed_file', None) or not getattr(d, 'filepath', '') or d.filepath.startswith('<'):
                continue
            refs.append((d, 'filepath', kind))
    for sc in bpy.data.scenes:
        ed = sc.sequence_editor
        if ed is None:
            continue
        # Blender 5.x calls them strips; 4.x sequences
        strips = ed.strips_all if hasattr(ed, 'strips_all') else ed.sequences_all
        for st in strips:
            if st.type == 'MOVIE' and st.filepath:
                refs.append((st, 'filepath', 'footage'))
            elif st.type == 'IMAGE' and st.directory:
                refs.append((st, 'directory', 'images'))
    return refs


def collect_media(root=None):
    """Make the .blend open complete wherever its sources folder is copied: every image, clip, sound, font, linked
    .blend and cache it uses from outside `root` (default: its sources folder) is copied into root/media/<kind>/
    and relinked with a relative path. Images that exist only in memory (generated, baked) are packed.
    Returns (copied, missing): missing are files that exist nowhere; fix those by hand or in the scene."""
    import shutil
    root = os.path.abspath(root or sources_root(bpy.data.filepath))
    copied, missing = [], []
    for img in bpy.data.images:
        if img.source == 'GENERATED' or (not img.filepath and img.has_data and not img.packed_file):
            if img.has_data and img.type == 'IMAGE':
                img.pack()
    for d, attr, kind in _media_refs():
        src = os.path.normpath(bpy.path.abspath(getattr(d, attr), library=getattr(d, 'library', None)))
        inside = (src + os.sep).startswith(root + os.sep)
        is_dir = attr == 'directory' or getattr(d, 'source', '') == 'SEQUENCE' or getattr(d, 'source', '') == 'TILED'
        if inside and os.path.exists(src if not is_dir else os.path.dirname(src) if not os.path.isdir(src) else src):
            continue
        if not os.path.exists(src) and not (is_dir and os.path.isdir(os.path.dirname(src))):
            missing.append(f'{kind}: {getattr(d, "name", "?")} -> {src}')
            continue
        dest_dir = os.path.join(root, 'media', kind)
        os.makedirs(dest_dir, exist_ok=True)
        if is_dir:
            # image sequences and VSE image strips: the whole folder of frames goes along
            folder = src if os.path.isdir(src) else os.path.dirname(src)
            dest = os.path.join(dest_dir, os.path.basename(folder.rstrip(os.sep)))
            if not os.path.exists(dest):
                shutil.copytree(folder, dest)
            new = dest + os.sep if attr == 'directory' else os.path.join(dest, os.path.basename(src))
        else:
            new = os.path.join(dest_dir, os.path.basename(src))
            if os.path.exists(new) and os.path.getsize(new) != os.path.getsize(src):
                stem, ext = os.path.splitext(new)
                new = f'{stem}_{abs(hash(src)) % 10000:04d}{ext}'
            if not os.path.exists(new):
                shutil.copy2(src, new)
        setattr(d, attr, bpy.path.relpath(new) if bpy.data.filepath else new)
        copied.append(f'{kind}: {src} -> {os.path.relpath(new, root)}')
    return copied, missing


def save_scene(path=None, keep=10, collect=True):
    """Save the scene in place: the .blend stays the one file the user opens and edits by hand.

    - The file as it was goes to the project's backups/ folder first (the newest `keep` copies stay), so the
      sources folder holds only the working files.
    - collect=True: every image, clip, sound, font and linked .blend from outside the sources folder is copied
      into sources/media/ and relinked (collect_media), and all paths are saved relative: the sources folder
      opens complete on another computer. Missing files are printed as warnings.
    With no path, saves the file that was opened (`bl sources/scenes/shot07.blend edit.py`).
    """
    import glob
    import shutil
    import time
    path = P(path) if path else bpy.data.filepath
    if not path:
        raise RuntimeError("save_scene: this scene has no file yet; give a path, e.g. save_scene('sources/scenes/shot07.blend')")
    folder, name = os.path.split(path)
    base = os.path.splitext(name)[0]
    os.makedirs(folder, exist_ok=True)
    if os.path.exists(path):
        root = sources_root(path)
        project = os.environ.get('AGENT_HUB_PROJECT_DIR') or (os.path.dirname(root) if os.path.basename(root) == 'sources' else '')
        rel = os.path.relpath(folder, project) if project and (folder + os.sep).startswith(project + os.sep) else ''
        versions = os.path.join(project, 'backups', rel) if rel else os.path.join(folder, 'versions')
        os.makedirs(versions, exist_ok=True)
        shutil.copy2(path, os.path.join(versions, f'{base}_{time.strftime("%Y%m%d-%H%M%S")}.blend'))
        old = sorted(glob.glob(os.path.join(versions, f'{base}_2*.blend')))
        for f in old[:-keep] if keep else []:
            os.remove(f)
    # backups/ replaces Blender's own .blend1 copies
    bpy.context.preferences.filepaths.save_version = 0
    # saved once first, so relative paths have a place to be relative to
    if bpy.data.filepath != path:
        bpy.ops.wm.save_as_mainfile(filepath=path, relative_remap=True)
    if collect:
        copied, missing = collect_media(sources_root(path))
        for c in copied:
            print('collected', c)
        for m in missing:
            print('WARNING missing', m)
    bpy.ops.wm.save_as_mainfile(filepath=path, relative_remap=True)
    return path


def save_versioned(path):
    """Never overwrite a .blend: writes name_v001.blend, name_v002.blend, ..."""
    path = P(path)
    base, ext = os.path.splitext(path)
    os.makedirs(os.path.dirname(path), exist_ok=True)
    n = 1
    while os.path.exists(f'{base}_v{n:03d}{ext or ".blend"}'):
        n += 1
    out = f'{base}_v{n:03d}{ext or ".blend"}'
    bpy.ops.wm.save_as_mainfile(filepath=out, copy=True)
    return out


# ---------------------------------------------------------------- objects
def link(obj, coll=None):
    (coll or bpy.context.scene.collection).objects.link(obj)
    return obj


def mesh_obj(name, build):
    """build(bm) fills a bmesh; returns a linked object. No bpy.ops, no context."""
    me = bpy.data.meshes.new(name)
    bm = bmesh.new()
    build(bm)
    bm.to_mesh(me)
    bm.free()
    return link(bpy.data.objects.new(name, me))


def cube(name='Cube', size=2.0, loc=(0, 0, 0), scale=(1, 1, 1)):
    o = mesh_obj(name, lambda bm: bmesh.ops.create_cube(bm, size=size))
    o.location, o.scale = loc, scale
    return o


def cylinder(name='Cyl', r=1.0, depth=2.0, segs=32, loc=(0, 0, 0)):
    o = mesh_obj(name, lambda bm: bmesh.ops.create_cone(
        bm, cap_ends=True, segments=segs, radius1=r, radius2=r, depth=depth))
    o.location = loc
    return o


def uv_sphere(name='Sphere', r=1.0, segs=48, rings=24, loc=(0, 0, 0)):
    def build(bm):
        bm.loops.layers.uv.new('UVMap')          # calc_uvs writes into an existing UV layer
        bmesh.ops.create_uvsphere(bm, u_segments=segs, v_segments=rings, radius=r, calc_uvs=True)
    o = mesh_obj(name, build)
    o.location = loc
    return o


def plane(name='Plane', size=20.0, loc=(0, 0, 0)):
    o = mesh_obj(name, lambda bm: bmesh.ops.create_grid(
        bm, x_segments=1, y_segments=1, size=size / 2))
    o.location = loc
    return o


def cyc(name='Cyc', half_w=9.0, front=-14.0, back=3.0, r=2.0, top=9.0, arc_segs=12):
    """Studio cyclorama: floor (y front..back) curving up into a back wall. No horizon line."""
    prof = [(front, 0.0), (back - r, 0.0)]
    for k in range(1, arc_segs):
        t = (_m.pi / 2) * k / arc_segs
        prof.append((back - r + r * _m.sin(t), r - r * _m.cos(t)))
    prof += [(back, r), (back, top)]

    def build(bm):
        rows = [[bm.verts.new((x, y, z)) for (y, z) in prof] for x in (-half_w, half_w)]
        for j in range(len(prof) - 1):
            bm.faces.new((rows[0][j], rows[1][j], rows[1][j + 1], rows[0][j + 1]))
    o = mesh_obj(name, build)
    smooth(o)
    return o


def smooth(obj, angle_deg=None):
    """Per-face smooth flag via data API. With angle_deg, also mark sharp edges
    by angle (replacement for the removed mesh.use_auto_smooth)."""
    me = obj.data
    me.shade_smooth()
    if angle_deg is not None:
        me.set_sharp_from_angle(angle=_m.radians(angle_deg))
    return obj


def bevel(obj, width=0.03, segments=3, angle=30, harden=True):
    m = obj.modifiers.new('Bevel', 'BEVEL')
    m.width, m.segments = width, segments
    m.limit_method = 'ANGLE'
    m.angle_limit = _m.radians(angle)
    m.harden_normals = harden
    return m


def boolean(obj, cutter, op='DIFFERENCE', solver='EXACT', hide=True):
    m = obj.modifiers.new(f'Bool_{cutter.name}', 'BOOLEAN')
    m.operation, m.object, m.solver = op, cutter, solver   # solvers: FLOAT EXACT MANIFOLD
    if hide:
        cutter.hide_render = True
        cutter.display_type = 'WIRE'
    return m


def apply_modifiers(obj):
    """Bake the evaluated mesh (all modifiers) into obj without bpy.ops."""
    dg = bpy.context.evaluated_depsgraph_get()
    me = bpy.data.meshes.new_from_object(obj.evaluated_get(dg))
    obj.modifiers.clear()
    old, obj.data = obj.data, me
    if old.users == 0:
        bpy.data.meshes.remove(old)
    return obj


# ---------------------------------------------------------------- camera / lights
def look_at(obj, target):
    d = Vector(target) - obj.location
    obj.rotation_euler = d.to_track_quat('-Z', 'Y').to_euler()


def camera(loc=(7, -7, 5), target=(0, 0, 0.8), lens=50, name='Camera'):
    cam = link(bpy.data.objects.new(name, bpy.data.cameras.new(name)))
    cam.location = loc
    cam.data.lens = lens
    look_at(cam, target)
    bpy.context.scene.camera = cam
    return cam


def light(kind='AREA', loc=(4, -4, 6), energy=500, size=2.0, color=(1, 1, 1),
          target=(0, 0, 0), name=None):
    ld = bpy.data.lights.new(name or kind.title(), kind)
    ld.energy, ld.color = energy, color
    if kind == 'AREA':
        ld.size = size
    elif kind in ('POINT', 'SPOT'):
        ld.shadow_soft_size = size
    o = link(bpy.data.objects.new(ld.name, ld))
    o.location = loc
    look_at(o, target)
    return o


def three_point(target=(0, 0, 1), scale=1.0, key=800):
    k = light('AREA', (4 * scale, -4 * scale, 5 * scale), key, 2.5 * scale, target=target, name='Key')
    f = light('AREA', (-5 * scale, -3 * scale, 3 * scale), key * 0.3, 4 * scale, (0.85, 0.9, 1), target, 'Fill')
    r = light('AREA', (-1 * scale, 5 * scale, 5 * scale), key * 0.9, 1.5 * scale, (1, 0.95, 0.9), target, 'Rim')
    return k, f, r


def world_color(color=(0.05, 0.05, 0.06), strength=1.0):
    w = bpy.context.scene.world
    nt = w.node_tree
    bg = next(n for n in nt.nodes if n.type == 'BACKGROUND')
    bg.inputs['Color'].default_value = (*color, 1)
    bg.inputs['Strength'].default_value = strength
    return bg


def world_sky(strength=1.0, sun_elev_deg=25, sun_rot_deg=40):
    """Procedural sky as an HDRI stand-in (no download needed)."""
    w = bpy.context.scene.world
    nt = w.node_tree
    bg = next(n for n in nt.nodes if n.type == 'BACKGROUND')
    sky = nt.nodes.new('ShaderNodeTexSky')
    for attr, val in (('sun_elevation', _m.radians(sun_elev_deg)),
                      ('sun_rotation', _m.radians(sun_rot_deg))):
        if hasattr(sky, attr):
            setattr(sky, attr, val)
    nt.links.new(sky.outputs['Color'], bg.inputs['Color'])
    bg.inputs['Strength'].default_value = strength
    return sky


def world_hdri(path, strength=1.0, rot_deg=0):
    w = bpy.context.scene.world
    nt = w.node_tree
    bg = next(n for n in nt.nodes if n.type == 'BACKGROUND')
    env = nt.nodes.new('ShaderNodeTexEnvironment')
    env.image = bpy.data.images.load(path, check_existing=True)
    tc = nt.nodes.new('ShaderNodeTexCoord')
    mp = nt.nodes.new('ShaderNodeMapping')
    mp.inputs['Rotation'].default_value[2] = _m.radians(rot_deg)
    nt.links.new(tc.outputs['Generated'], mp.inputs['Vector'])
    nt.links.new(mp.outputs['Vector'], env.inputs['Vector'])
    nt.links.new(env.outputs['Color'], bg.inputs['Color'])
    bg.inputs['Strength'].default_value = strength
    return env


# ---------------------------------------------------------------- materials
def material(name, color=(0.8, 0.8, 0.8), metallic=0.0, roughness=0.5, **inputs):
    """Principled material. Extra inputs by socket name, e.g. **{'Coat Weight': .5}."""
    m = bpy.data.materials.new(name)
    m.use_nodes = True
    b = bsdf(m)
    b.inputs['Base Color'].default_value = (*color[:3], 1)
    b.inputs['Metallic'].default_value = metallic
    b.inputs['Roughness'].default_value = roughness
    for k, v in inputs.items():
        b.inputs[k.replace('_', ' ')].default_value = v
    return m


def bsdf(mat):
    return next(n for n in mat.node_tree.nodes if n.type == 'BSDF_PRINCIPLED')


def assign(obj, mat):
    obj.data.materials.clear()
    obj.data.materials.append(mat)
    return obj


def ramp(nt, stops):
    """ColorRamp node with [(pos, (r,g,b)), ...]."""
    n = nt.nodes.new('ShaderNodeValToRGB')
    el = n.color_ramp.elements
    for i, (pos, col) in enumerate(stops):
        e = el[i] if i < len(el) else el.new(pos)
        e.position = pos
        e.color = (*col[:3], 1)
    return n


# ---------------------------------------------------------------- animation (5.x layered actions)
def fcurves(obj_or_id):
    """5.x: Action.fcurves is gone. F-curves live in a channelbag per slot."""
    from bpy_extras import anim_utils
    ad = obj_or_id.animation_data
    if not ad or not ad.action:
        return []
    cb = anim_utils.animdata_get_channelbag_for_assigned_slot(ad)
    return list(cb.fcurves) if cb else []


def key(obj, path, frame, value=None, index=-1, interp=None, easing=None):
    """Set (optionally) and keyframe a property; returns keyframe points set."""
    if value is not None:
        prop = obj.path_resolve(path)
        if index >= 0:
            prop[index] = value
        elif hasattr(prop, '__len__'):
            prop[:] = value
        else:
            setattr(obj, path, value)
    obj.keyframe_insert(path, index=index, frame=frame)
    if interp or easing:
        for fc in fcurves(obj):
            if fc.data_path == path and (index < 0 or fc.array_index == index):
                for kp in fc.keyframe_points:
                    if abs(kp.co.x - frame) < 1e-3:
                        if interp:
                            kp.interpolation = interp   # CONSTANT LINEAR BEZIER SINE ... BOUNCE ELASTIC
                        if easing:
                            kp.easing = easing          # AUTO EASE_IN EASE_OUT EASE_IN_OUT


def cyclic(obj):
    """Make every F-curve loop (Cycles modifier)."""
    for fc in fcurves(obj):
        if not any(m.type == 'CYCLES' for m in fc.modifiers):
            fc.modifiers.new('CYCLES')


def linear_all(obj):
    for fc in fcurves(obj):
        for kp in fc.keyframe_points:
            kp.interpolation = 'LINEAR'


# ---------------------------------------------------------------- compositor (5.x)
def compositor():
    """5.x: scene.node_tree is gone. The compositor is a node group assigned to
    scene.compositing_node_group, and its output is a Group Output node
    (there is no CompositorNodeComposite any more). Returns (tree, rlayers, out)."""
    sc = bpy.context.scene
    ng = bpy.data.node_groups.new('Compositor', 'CompositorNodeTree')
    ng.interface.new_socket('Image', in_out='OUTPUT', socket_type='NodeSocketColor')
    rl = ng.nodes.new('CompositorNodeRLayers')
    out = ng.nodes.new('NodeGroupOutput')
    ng.links.new(rl.outputs['Image'], out.inputs['Image'])
    sc.compositing_node_group = ng
    return ng, rl, out


def comp_insert(ng, node_type, src, dst, in_name='Image', out_name='Image', **props):
    """Insert a node between socket src and dst; sets node properties/inputs."""
    n = ng.nodes.new(node_type)
    for k, v in props.items():
        if k in n.inputs:
            n.inputs[k].default_value = v
        else:
            setattr(n, k, v)
    ng.links.new(src, n.inputs[in_name])
    ng.links.new(n.outputs[out_name], dst)
    return n


def comp_effect(name='Grade'):
    """5.3 preferred: a compositor *effect* (scene.compositor_effects). Its Group Input
    receives the render (or previous effect); Group Output is the result.
    Returns (tree, group_in, group_out); insert nodes with comp_insert(ng, T, gi.outputs['Image'], go.inputs['Image'])."""
    sc = bpy.context.scene
    ng = bpy.data.node_groups.new(name, 'CompositorNodeTree')
    ng.interface.new_socket('Image', in_out='INPUT', socket_type='NodeSocketColor')
    ng.interface.new_socket('Image', in_out='OUTPUT', socket_type='NodeSocketColor')
    gi = ng.nodes.new('NodeGroupInput')
    go = ng.nodes.new('NodeGroupOutput')
    ng.links.new(gi.outputs['Image'], go.inputs['Image'])
    fx = sc.compositor_effects.new(name)
    fx.node_group = ng
    return ng, gi, go


# ---------------------------------------------------------------- geometry nodes
def gn_modifier(obj, name='GN'):
    """New GN tree with Geometry in/out sockets, attached as a modifier.
    Returns (tree, group_in, group_out)."""
    ng = bpy.data.node_groups.new(name, 'GeometryNodeTree')
    ng.interface.new_socket('Geometry', in_out='INPUT', socket_type='NodeSocketGeometry')
    ng.interface.new_socket('Geometry', in_out='OUTPUT', socket_type='NodeSocketGeometry')
    gi = ng.nodes.new('NodeGroupInput')
    go = ng.nodes.new('NodeGroupOutput')
    mod = obj.modifiers.new(name, 'NODES')
    mod.node_group = ng
    return ng, gi, go


def node(nt, t, **kw):
    """Create node; kwargs set inputs by name (or index via in_0=...) else attributes."""
    n = nt.nodes.new(t)
    for k, v in kw.items():
        if k.startswith('in_'):
            n.inputs[int(k[3:])].default_value = v
        elif k.replace('_', ' ') in n.inputs:
            n.inputs[k.replace('_', ' ')].default_value = v
        else:
            setattr(n, k, v)
    return n


def contact_sheet(paths, out, cols=3):
    """Tile PNGs into one image with Blender's own image API (no PIL needed)."""
    out = P(out)
    imgs = [bpy.data.images.load(P(p)) for p in paths]
    w, h = imgs[0].size
    rows = _m.ceil(len(imgs) / cols)
    sheet = bpy.data.images.new('sheet', w * cols, h * rows, alpha=False)
    import array
    buf = array.array('f', [0.0]) * (w * cols * h * rows * 4)
    for i, im in enumerate(imgs):
        px = array.array('f', [0.0]) * (w * h * 4)
        im.pixels.foreach_get(px)
        cx, cy = i % cols, rows - 1 - i // cols
        for y in range(h):
            dst = ((cy * h + y) * w * cols + cx * w) * 4
            buf[dst:dst + w * 4] = px[y * w * 4:(y + 1) * w * 4]
    sheet.pixels.foreach_set(buf)
    sheet.filepath_raw = out
    sheet.file_format = 'PNG'
    sheet.save()
    return out


# ---------------------------------------------------------------- shader graph helpers
def en(sockets):
    """Enabled sockets only (Mix/Math/RandomValue duplicate names per data type)."""
    return [s for s in sockets if s.enabled]


def mix(nt, a, b, fac, data_type='RGBA', blend='MIX'):
    """ShaderNodeMix wired by *enabled* sockets. a/b/fac: socket or value. Returns output socket."""
    n = nt.nodes.new('ShaderNodeMix')
    n.data_type = data_type
    if data_type == 'RGBA':
        n.blend_type = blend
    ins = en(n.inputs)               # [Factor, A, B]
    for s, v in zip(ins, (fac, a, b)):
        if hasattr(v, 'is_output'):
            nt.links.new(v, s)
        else:
            if isinstance(v, (tuple, list)) and len(v) == 3 and s.type == 'RGBA':
                v = (*v, 1.0)            # colour sockets are RGBA: pad alpha
            s.default_value = v
    return en(n.outputs)[0]


def math(nt, op, a, b=0.0):
    n = nt.nodes.new('ShaderNodeMath'); n.operation = op
    for s, v in zip(n.inputs, (a, b)):
        if hasattr(v, 'is_output'):
            nt.links.new(v, s)
        else:
            s.default_value = v
    return n.outputs[0]


def connect(nt, src, dst):
    """Link if src is a socket, else set default_value."""
    if hasattr(src, 'is_output'):
        nt.links.new(src, dst)
    else:
        dst.default_value = src


def coords(nt, kind='Object', scale=1.0):
    tc = nt.nodes.new('ShaderNodeTexCoord')
    mp = nt.nodes.new('ShaderNodeMapping')
    mp.inputs['Scale'].default_value = (scale, scale, scale)
    nt.links.new(tc.outputs[kind], mp.inputs['Vector'])
    return mp.outputs['Vector']


def noise(nt, vec, scale=5, detail=4, rough=0.5, distortion=0.0, ntype=None):
    n = nt.nodes.new('ShaderNodeTexNoise')
    if ntype:
        n.noise_type = ntype
    connect(nt, vec, n.inputs['Vector'])
    n.inputs['Scale'].default_value = scale
    n.inputs['Detail'].default_value = detail
    n.inputs['Roughness'].default_value = rough
    n.inputs['Distortion'].default_value = distortion
    return n


def bump(nt, height, strength=0.3, distance=0.02, normal=None):
    b = nt.nodes.new('ShaderNodeBump')
    b.inputs['Strength'].default_value = strength
    b.inputs['Distance'].default_value = distance
    nt.links.new(height, b.inputs['Height'])
    if normal is not None:
        nt.links.new(normal, b.inputs['Normal'])
    return b.outputs['Normal']


# ---------------------------------------------------------------- promoted from Ex3–Ex7
def _hdri_dir():
    try:
        d = os.path.join(bpy.utils.resource_path('LOCAL'), 'datafiles', 'studiolights', 'world')
        if os.path.isdir(d):
            return d
    except Exception:
        pass
    return '/app/blender/5.3/datafiles/studiolights/world'


HDRI_DIR = _hdri_dir()   # courtyard forest city interior night studio sunrise sunset


def world_hdri_hidden(name='courtyard', strength=1.0, rot_deg=0, bg=(0.03, 0.03, 0.035)):
    """Bundled HDRI lights + reflects; camera rays see a plain colour (the bundled HDRIs are low-res).
    CYCLES ONLY: in EEVEE the world probe counts as a camera ray, so reflections lose the HDRI too (Ex6)."""
    path = name if os.path.isabs(name) else os.path.join(HDRI_DIR, f'{name}.exr')
    world_hdri(path, strength, rot_deg)
    nt = bpy.context.scene.world.node_tree
    out = next(n for n in nt.nodes if n.type == 'OUTPUT_WORLD')
    hdr = next(n for n in nt.nodes if n.type == 'BACKGROUND')
    plain = nt.nodes.new('ShaderNodeBackground'); plain.inputs['Color'].default_value = (*bg, 1)
    lp = nt.nodes.new('ShaderNodeLightPath'); mx = nt.nodes.new('ShaderNodeMixShader')
    nt.links.new(lp.outputs['Is Camera Ray'], mx.inputs['Fac'])
    nt.links.new(hdr.outputs[0], mx.inputs[1]); nt.links.new(plain.outputs[0], mx.inputs[2])
    nt.links.new(mx.outputs[0], out.inputs['Surface'])
    return mx


def menu(sock, *choices):
    """Set a 5.x menu socket (Glare Type, String to Curves Align/Pivot…), trying candidate spellings."""
    err = None
    for c in choices:
        try:
            sock.default_value = c
            return c
        except TypeError as e:
            err = e
    raise err


def gn_set_input(mod, name, value):
    """Set an exposed GN modifier input by its interface *name* (5.2+ properties API, not mod['Socket_2'])."""
    ng = mod.node_group
    sock = next(s for s in ng.interface.items_tree
                if getattr(s, 'in_out', '') == 'INPUT' and s.name == name)
    getattr(mod.properties.inputs, sock.identifier).value = value


def frame_table(frames, **probes):
    """Numeric animation check before rendering. probes: label=lambda: value. Prints 'ROW frame v1 v2 …'."""
    sc = bpy.context.scene
    print('ROW frame', *probes.keys())
    rows = []
    for f in frames:
        sc.frame_set(f)
        row = [f] + [round(p(), 3) for p in probes.values()]
        rows.append(row)
        print('ROW', *row)
    return rows


def _pixels(path):
    import numpy as np
    im = bpy.data.images.load(P(path))
    px = np.empty(len(im.pixels), dtype=np.float32); im.pixels.foreach_get(px)
    size = tuple(im.size)
    bpy.data.images.remove(im)
    return px, size


def image_diff(a, b):
    """Mean absolute pixel difference of two renders (loop seams, regressions)."""
    import numpy as np
    return float(np.abs(_pixels(a)[0] - _pixels(b)[0]).mean())


def strobe(paths, out, mode='max'):
    """Stroboscopic still: per-pixel max (bright subject on dark bg) or min over frames, to judge arcs/spacing."""
    import numpy as np
    acc, size = None, None
    for p in paths:
        px, size = _pixels(p)
        acc = px if acc is None else (np.maximum(acc, px) if mode == 'max' else np.minimum(acc, px))
    im = bpy.data.images.new('strobe', *size, alpha=False)
    im.pixels.foreach_set(acc)
    im.filepath_raw = P(out); im.file_format = 'PNG'; im.save()
    return P(out)


def turntable(objs, frames=96, axis=2):
    """Parent objs (include hidden boolean cutters!) to a spinning Empty: 0 at frame 1 → 2π at frames+1, LINEAR.
    Render 1..frames → seamless loop with no duplicated frame."""
    sc = bpy.context.scene
    tt = link(bpy.data.objects.new('Turntable', None))
    for o in objs:
        mw = o.matrix_world.copy(); o.parent = tt; o.matrix_world = mw
    sc.frame_start, sc.frame_end = 1, frames
    tt.rotation_euler[axis] = 0; tt.keyframe_insert('rotation_euler', index=axis, frame=1)
    tt.rotation_euler[axis] = 2 * _m.pi; tt.keyframe_insert('rotation_euler', index=axis, frame=frames + 1)
    linear_all(tt)
    return tt
