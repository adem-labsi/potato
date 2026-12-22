"""Build Blender text objects from text_outline.py JSON: filled, optionally extruded and bevelled.

In a Blender script:
    import sys; sys.path.insert(0, "/opt/agent-hub/skills/arabic-text/scripts")
    from blender_outline import text_object
    ob = text_object("text/title.json", name="Title", size=1.2, extrude=0.03, bevel=0.004)
    ob.location = (0, 0, 1.5)

Standalone test (renders nothing, prints the object):
    bl /opt/agent-hub/skills/arabic-text/scripts/blender_outline.py text/title.json
Blender's own text objects can't shape Arabic (letters come out separate or as boxes): always go through
these outlines, a shaped PNG (shape_png.py) or an HTML title render.
"""
import json
import sys

import bpy


def text_object(json_path, name="Text", size=1.0, extrude=0.0, bevel=0.0, material=None, as_mesh=False):
    with open(json_path, encoding="utf-8") as f:
        d = json.load(f)
    cu = bpy.data.curves.new(name, "CURVE")
    cu.dimensions = "2D"
    cu.fill_mode = "BOTH"          # inner contours become holes
    cu.extrude = extrude
    cu.bevel_depth = bevel
    for poly in d["c"]:
        sp = cu.splines.new("POLY")
        sp.points.add(len(poly) - 1)
        for p, (x, y) in zip(sp.points, poly):
            p.co = (x * size, y * size, 0.0, 1.0)
        sp.use_cyclic_u = True
    ob = bpy.data.objects.new(name, cu)
    bpy.context.scene.collection.objects.link(ob)
    if material is not None:
        ob.data.materials.append(material)
    if as_mesh:
        bpy.context.view_layer.objects.active = ob
        ob.select_set(True)
        bpy.ops.object.convert(target="MESH")
        ob = bpy.context.view_layer.objects.active
    ob["text"] = d.get("text", "")
    bpy.context.view_layer.update()  # so ob.dimensions are those of the built text
    return ob


if __name__ == "__main__" and "--" in sys.argv:
    # bl passes its arguments after "--"; tolerate an extra "--" typed by hand
    for path in [x for x in sys.argv[sys.argv.index("--") + 1:] if x != "--"]:
        o = text_object(path, extrude=0.02)
        print(f"{path}: object {o.name}, {len(o.data.splines)} splines, dimensions {tuple(round(v, 3) for v in o.dimensions)}")
