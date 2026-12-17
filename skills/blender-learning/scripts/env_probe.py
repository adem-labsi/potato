import bpy, sys
print("VERSION", bpy.app.version_string, "py", sys.version.split()[0])
print("ENGINES", [i.identifier for i in bpy.types.RenderSettings.bl_rna.properties["engine"].enum_items])
print("FILEFMT", [i.identifier for i in bpy.types.ImageFormatSettings.bl_rna.properties["file_format"].enum_items])
print("OPS_IMPORT", sorted(n for n in dir(bpy.ops.wm) if 'import' in n or 'export' in n))
print("CYCLES_DEV", bpy.context.preferences.addons.get('cycles') is not None)
print("COMPOSITOR scene.node_tree?", hasattr(bpy.types.Scene,'node_tree'), "compositing_node_group?", 'compositing_node_group' in bpy.types.Scene.bl_rna.properties)
print("EEVEE id", [e for e in [i.identifier for i in bpy.types.RenderSettings.bl_rna.properties["engine"].enum_items] if 'EEVEE' in e])
print("BSDF inputs", [s.name for s in bpy.data.materials.new('t').node_tree.nodes.new('ShaderNodeBsdfPrincipled').inputs] if True else '')
