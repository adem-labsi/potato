import bpy
def p(k,v): print(f"## {k}: {v}")
sc=bpy.context.scene; r=sc.render; ims=r.image_settings
p('image_settings props',list(ims.bl_rna.properties.keys()))
for k in ims.bl_rna.properties.keys():
    pr=ims.bl_rna.properties[k]
    if pr.type=='ENUM' and k in('media_type',): p('enum '+k,[i.identifier for i in pr.enum_items])
try:
    ims.media_type='VIDEO'; p('after media_type VIDEO, file_format',[i.identifier for i in ims.bl_rna.properties['file_format'].enum_items]); ims.file_format='FFMPEG'; p('ffmpeg set','ok')
except Exception as x: p('video ERR',x)
f=r.ffmpeg
p('ffmpeg format',[i.identifier for i in f.bl_rna.properties['format'].enum_items])
p('ffmpeg codec',[i.identifier for i in f.bl_rna.properties['codec'].enum_items])
p('ffmpeg crf',[i.identifier for i in f.bl_rna.properties['constant_rate_factor'].enum_items])
p('eevee props',[k for k in sc.eevee.bl_rna.properties.keys() if any(s in k for s in ('sample','raytr','shadow','gtao','bloom','volum','fast_gi'))])
p('cycles sample/denoise',[k for k in sc.cycles.bl_rna.properties.keys() if 'sampl' in k or 'denois' in k or k=='device'])
p('view transform enum',[i.identifier for i in sc.view_settings.bl_rna.properties['view_transform'].enum_items])
p('look enum sample',[i.identifier for i in sc.view_settings.bl_rna.properties['look'].enum_items][:12])
p('material blend props',[k for k in bpy.types.Material.bl_rna.properties.keys() if any(s in k for s in ('blend','surface_render','thickness','refraction','transparent','raytrace'))])
p('surface_render_method',[i.identifier for i in bpy.types.Material.bl_rna.properties['surface_render_method'].enum_items])
p('text props',[k for k in bpy.types.TextCurve.bl_rna.properties.keys() if k in ('body','extrude','bevel_depth','align_x','align_y','size','offset')])
p('compositor nodes key',[t for t in dir(bpy.types) if t.startswith('CompositorNode') and any(s in t for s in ('Glare','Lens','Vignette','Group','Composite','Viewer','RLayers','Output','Curve','Exposure'))])
p('node group interface types',[i.identifier for i in bpy.types.NodeTreeInterfaceSocket.bl_rna.properties['in_out'].enum_items])
p('modifier types',[i.identifier for i in bpy.types.Modifier.bl_rna.properties['type'].enum_items])
p('bevel mod props',[k for k in bpy.types.BevelModifier.bl_rna.properties.keys() if k in('width','segments','limit_method','angle_limit','harden_normals','profile')])
p('boolean solvers',[i.identifier for i in bpy.types.BooleanModifier.bl_rna.properties['solver'].enum_items])
p('shade smooth by angle op',[n for n in dir(bpy.ops.object) if 'shade' in n])
p('world props',[k for k in bpy.types.World.bl_rna.properties.keys() if 'node' in k])
p('gn RandomValue data types',[i.identifier for i in bpy.types.FunctionNodeRandomValue.bl_rna.properties['data_type'].enum_items])
p('follow path / track',[i.identifier for i in bpy.types.Constraint.bl_rna.properties['type'].enum_items if i.identifier in('FOLLOW_PATH','TRACK_TO','DAMPED_TRACK','CLAMP_TO')])
p('cycles hidden props', [k for k in ('use_denoising','samples','preview_samples','adaptive_threshold','device','denoiser') if k in sc.cycles.bl_rna.properties.keys()])
