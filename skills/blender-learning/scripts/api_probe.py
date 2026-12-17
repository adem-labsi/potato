import bpy
def p(k,v): print(f"## {k}: {v}")
sc=bpy.context.scene
# render engines
for e in ('CYCLES','BLENDER_EEVEE','BLENDER_EEVEE_NEXT','BLENDER_WORKBENCH'):
    try: sc.render.engine=e; p('engine ok',e)
    except TypeError as x: p('engine bad',f"{e}: {x}")
# compositor
p('Scene comp props',[n for n in bpy.types.Scene.bl_rna.properties.keys() if 'compos' in n or 'node' in n])
ng=bpy.data.node_groups.new('C','CompositorNodeTree'); sc.compositing_node_group=ng
p('comp node types',sorted(t for t in dir(bpy.types) if t.startswith('CompositorNode'))[:80])
p('comp tree interface',hasattr(ng,'interface'))
# geometry nodes
gn=bpy.data.node_groups.new('G','GeometryNodeTree')
p('gn interface new_socket',hasattr(gn.interface,'new_socket'))
for t in ('GeometryNodeDistributePointsOnFaces','GeometryNodeInstanceOnPoints','GeometryNodeRandomValue','GeometryNodeSetPosition','GeometryNodeMeshGrid','GeometryNodeRealizeInstances','FunctionNodeRandomValue','ShaderNodeMath','ShaderNodeVectorMath','ShaderNodeTexNoise','GeometryNodeInputPosition','GeometryNodeRotateInstances','GeometryNodeScaleInstances','FunctionNodeAlignRotationToVector','GeometryNodeSetMaterial','GeometryNodeStringToCurves','GeometryNodeFillCurve','GeometryNodeMeshToPoints','GeometryNodeMeshIcoSphere','GeometryNodeMeshCube'):
    try:
        n=gn.nodes.new(t); p(t,f"IN {[s.name for s in n.inputs]} OUT {[s.name for s in n.outputs]}")
    except Exception as x: p('MISSING',t)
# shader nodes
m=bpy.data.materials.new('m'); 
p('mat.use_nodes exists',hasattr(m,'use_nodes')); m.use_nodes=True; nt=m.node_tree
for t in ('ShaderNodeTexNoise','ShaderNodeTexVoronoi','ShaderNodeTexWave','ShaderNodeBump','ShaderNodeValToRGB','ShaderNodeMix','ShaderNodeTexMusgrave','ShaderNodeTexCoord','ShaderNodeMapping','ShaderNodeAmbientOcclusion','ShaderNodeBevel','ShaderNodeTexGabor'):
    try: n=nt.nodes.new(t); p(t,f"IN {[s.name for s in n.inputs]} OUT {[s.name for s in n.outputs]} props {[q for q in n.bl_rna.properties.keys() if q not in bpy.types.ShaderNode.bl_rna.properties.keys()]}")
    except Exception: p('MISSING',t)
# animation: layered actions
ob=bpy.data.objects.new('o',None); sc.collection.objects.link(ob)
ob.location.z=1; ob.keyframe_insert('location',index=2,frame=1)
a=ob.animation_data.action
p('action attrs',[k for k in ('fcurves','layers','slots') if hasattr(a,k)])
try: p('action.fcurves len',len(a.fcurves))
except Exception as x: p('action.fcurves ERR',x)
from bpy_extras import anim_utils
p('anim_utils',[n for n in dir(anim_utils) if not n.startswith('_')])
p('kf interp enum',[i.identifier for i in bpy.types.Keyframe.bl_rna.properties['interpolation'].enum_items])
p('kf easing',[i.identifier for i in bpy.types.Keyframe.bl_rna.properties['easing'].enum_items])
# ffmpeg
r=sc.render; r.image_settings.file_format='FFMPEG'
p('image_settings props',[k for k in r.image_settings.bl_rna.properties.keys()])
p('ffmpeg format',[i.identifier for i in bpy.types.FFmpegSettings.bl_rna.properties['format'].enum_items])
p('ffmpeg codec',[i.identifier for i in bpy.types.FFmpegSettings.bl_rna.properties['codec'].enum_items])
# eevee settings
p('eevee props',[k for k in sc.eevee.bl_rna.properties.keys() if any(s in k for s in ('sample','raytr','shadow','gtao','bloom','volum'))])
p('cycles props sample',[k for k in sc.cycles.bl_rna.properties.keys() if 'sampl' in k or 'denois' in k][:30])
p('view transforms',[i.identifier for i in bpy.types.ColorManagedViewSettings.bl_rna.properties['view_transform'].enum_items] if False else 'see scene')
p('looks list',[l for l in ('AgX','Filmic','Standard','Khronos PBR Neutral')])
p('material blend props',[k for k in bpy.types.Material.bl_rna.properties.keys() if any(s in k for s in ('blend','surface_render','thickness','refraction','transparent','raytrace'))])
p('mesh primitive ops',[n for n in dir(bpy.ops.mesh) if n.startswith('primitive')])
p('text body ext',[k for k in bpy.types.TextCurve.bl_rna.properties.keys() if k in ('body','extrude','bevel_depth','align_x','align_y','size','offset')])
