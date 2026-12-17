# Blender 5.3.0 Python API cheatsheet (verified by introspection)

Build `02f0899d78e3`, Python 3.13, Flatpak `org.blender.Blender`. Raw probe output: `introspection-5.3.txt`.
Sources: 5.0–5.3 Python API release notes (in `~/AI/tmp/docs/*.txt`) + headless introspection.
5.3.1 exists (Dec 8 2026): fixes GN Image Texture ignoring colour space (#166995), Cycles persistent-data black
materials, FBX re-import errors. Not required, but upgrade if those bite.

## Running headless
- `~/AI/bin/bl script.py [args]` = `flatpak run --command=blender org.blender.Blender -b --factory-startup --python-exit-code 1 --python script.py -- args`.
- Flatpak cwd ≠ shell cwd → use absolute paths (`bx.P()`).
- `--factory-startup` ⇒ no user prefs ⇒ Cycles on CPU. Call `bx.enable_gpu()` (OptiX works; HIP warning is noise).
- Background mode HAS `context.window`, `context.object`, `mode_set`, mesh/object ops. Ops needing a 3D View
  (`view3d.*`, many `screen.*`) fail `poll()`. Prefer data API (bpy.data / bmesh) anyway.
- `gpu` module in background needs `gpu.init()` (5.2+).
- Script args: `sys.argv[sys.argv.index('--')+1:]`.

## bpy.data vs bpy.ops
- data: `bpy.data.meshes.new` + `bmesh` + `bpy.data.objects.new` + `collection.objects.link` — no context, fast, deterministic.
- ops: depend on selection/active object/mode; each call is slow and pushes undo. Use only when no data API exists
  (booleans *applied*, `shade_smooth_by_angle`, importers/exporters, `render.render`).
- Apply modifiers without ops: `bpy.data.meshes.new_from_object(obj.evaluated_get(depsgraph))`.

## Mesh / bmesh
- `mesh.use_auto_smooth` removed (4.1). Use `mesh.shade_smooth()` + Smooth-by-Angle (`bpy.ops.object.shade_smooth_by_angle(angle=)`)
  or rely on Bevel modifier `harden_normals`. `Mesh.set_sharp_from_angle(angle=)` DOES exist (verified by
  `scripts/test_bx_promoted.py`; an earlier note here said otherwise).
- bmesh primitives: `bmesh.ops.create_cube(bm,size=)`, `create_cone(bm,cap_ends,segments,radius1,radius2,depth)`,
  `create_uvsphere(bm,u_segments,v_segments,radius)`, `create_grid(bm,x_segments,y_segments,size)` (size = half-extent).
- Boolean solvers: `FLOAT` (was FAST), `EXACT`, `MANIFOLD`.
- New 5.3: `mesh.primitive_quad_sphere_add`, built-in LoopTools ops.

## Modifiers (types verified)
ARRAY BEVEL BOOLEAN BUILD DECIMATE EDGE_SPLIT NODES MASK MIRROR REMESH SCREW SKIN SOLIDIFY SUBSURF TRIANGULATE WELD
WIREFRAME DISPLACE CURVE ARMATURE CAST WEIGHTED_NORMAL …
- Bevel: `width segments limit_method('ANGLE') angle_limit(rad) profile harden_normals`.
- GN modifier inputs (5.2+): `mod.properties.inputs.<identifier>.value`; NOT `mod["Socket_2"]`.
  Find identifier: `[i for i in ng.interface.items_tree if i.in_out=='INPUT']` → `.identifier`.

## Shader nodes
- New materials/worlds already have nodes (Principled+Output / Background+Output); `use_nodes` is deprecated (still works).
- Principled inputs: Base Color, Metallic, Roughness, IOR, Alpha, Normal, Subsurface Weight, Specular IOR Level,
  Transmission Weight, Coat Weight/Roughness/IOR/Tint/Normal, Sheen Weight/Roughness/Tint, Emission Color/Strength,
  Thin Film Thickness/IOR, Thin Wall, Diffuse Roughness, Anisotropic.
- `ShaderNodeTexMusgrave` REMOVED (merged into Noise: `noise_type` FBM/MULTIFRACTAL/RIDGED…, plus Lacunarity/Gain/Offset).
- Noise outputs `Factor`,`Color` (not "Fac"). Voronoi: `Distance Color Position W Radius`, `feature`, `distance`.
- Wave: `wave_type bands_direction wave_profile`, inputs Scale Distortion Detail Detail Scale Phase Offset.
- ColorRamp = `ShaderNodeValToRGB`, input `Factor`, `.color_ramp.elements`.
- Mix = `ShaderNodeMix` (`data_type` FLOAT/VECTOR/RGBA, `blend_type`); sockets duplicated per type → index by
  enabled sockets: `[s for s in n.inputs if s.enabled]`. RGBA uses inputs 6/7 (A,B) and output 2.
- Bump: Strength, Distance, Filter Width, Height, Normal. Bevel node: Radius (Cycles only).
- Gabor texture exists (`ShaderNodeTexGabor`).
- EEVEE transparency: `material.surface_render_method = 'DITHERED'|'BLENDED'`; `blend_method`/`shadow_method` are legacy.
  Glass in EEVEE: `use_raytrace_refraction=True`, `scene.eevee.use_raytracing=True`, thickness_mode.
- 5.3 colour spaces: `colorspace_settings.interop_id = 'data'` (Non-Color) / `'srgb_rec709_scene'`; names still work.

## Geometry Nodes
- Tree sockets: `ng.interface.new_socket(name, in_out='INPUT'|'OUTPUT', socket_type='NodeSocketGeometry')`.
- Random value is `FunctionNodeRandomValue` (not GeometryNode…); `data_type` FLOAT/INT/FLOAT_VECTOR/BOOLEAN…
  Its sockets are duplicated per type → pick enabled `Min`/`Max`/`Value`. Socket identifiers changed in 5.2: use names.
- Distribute Points on Faces: in `Mesh Selection Distance Min Density Max Density Density Factor Seed`, out `Points Normal Rotation`.
- Instance on Points: `Points Selection Instance Pick Instance Instance Index Rotation Scale` → `Instances`.
- Rotation sockets are rotation type (use `FunctionNodeAlignRotationToVector`, Euler→Rotation conversions auto).
- String to Curves → `Curve Instances`; Fill Curve `Curve Group ID Mode Fill Rule`.
  Its options are MENU sockets: `Align X` ('Center'…), `Align Y`, `Pivot Point` ('Bottom Center'…), `Overflow`. Outputs also
  `Line Word Pivot Point(field)`. Fill/Extrude work inside instances (fill each letter before rotating it).
- Instance transforms: Rotate Instances `Rotation Pivot Point Local Space`; Scale Instances `Scale Center Local Space`;
  Translate Instances `Translation Local Space`. Scene Time → `Seconds Frame`. Euler→Rotation: `FunctionNodeEulerToRotation`.
- Map Range: `interpolation_type` LINEAR STEPPED SMOOTHSTEP SMOOTHERSTEP, `clamp`, `data_type` FLOAT/FLOAT_VECTOR.
- Extrude Mesh `mode` VERTICES/EDGES/FACES → outputs `Mesh Top Side`. Mesh Cube `Size Vertices X/Y/Z`. Bounding Box → `Min Max`.
- Noise texture `W` input exists only in 4D mode. Collection Info: `Collection Separate Children Reset Children`, `transform_space`.
- **Instances are invisible to `evaluated.to_mesh()` and give a 0 Bounding Box** → Realize Instances first.
- Set modifier inputs: `bx.gn_set_input(mod, 'Name', v)` (wraps `getattr(mod.properties.inputs, sock.identifier).value`).

## Video Sequence Editor (5.3)
- `sed = scene.sequence_editor_create()`; `sed.strips` (top level), `sed.strips_all` (recursive), `sed.channels`, `meta_stack`.
- `strips.new_movie(name, filepath, channel, frame_start, fit_method=, stream=)`, `new_image(...)` (+ `elements.append`),
  `new_sound(name, filepath, channel, frame_start, stream=)`, `new_scene(name, scene, channel, frame_start)`, `new_meta(name, channel, frame_start)`.
- `new_effect(name, type, channel, frame_start, length=, input1=, input2=)`; types: CROSS ADD SUBTRACT ALPHA_OVER ALPHA_UNDER
  GAMMA_CROSS COMPOSITOR MULTIPLY WIPE GLOW COLOR SPEED MULTICAM ADJUSTMENT GAUSSIAN_BLUR TEXT COLORMIX.
- Strip timing: `left_handle right_handle(exclusive) duration frame_start frame_offset_start/end`; mix: `blend_type blend_alpha`; `transform`.
- Text strip: `text font font_size use_bold use_italic color location anchor_x/y alignment_x wrap_width use_box box_color
  box_margin box_roundness use_shadow use_outline`. Default font is monospace; bundled `Inter.woff2` in datafiles/fonts.
- Meta strips don't auto-extend to their content → set handles. Sound strip `volume` is keyable.
- Display-referred footage: `view_transform='Standard'`. Audio: `ffmpeg.audio_codec` (AAC…), `audio_mixrate`, `audio_channels`, `audio_bitrate`.

## Compositor (5.x)
- `scene.node_tree` REMOVED; `scene.use_nodes` deprecated.
- 5.3 way: `fx = scene.compositor_effects.new(name); fx.node_group = ng` (ng = `CompositorNodeTree` with Image in/out
  interface sockets; Group Input = render). `scene.compositing_node_group` still exists (replaces active effect group):
  use Render Layers → Group Output.
- No `CompositorNodeComposite`; output is `NodeGroupOutput`. MixRGB → `ShaderNodeMix`.
- Glare options are MENU SOCKETS: `g.inputs['Type'].default_value='Bloom'` (Bloom Ghosts Streaks Fog Glow Simple Star
  Sun Beams Kernel), `Quality` High/Medium/Low, Threshold, Strength, Size, Saturation, Tint. Default = Streaks!
- File Output node: `directory`, `file_name`, `file_output_items`.

## Animation
- `Action.fcurves` REMOVED. Layered actions: `anim_utils.animdata_get_channelbag_for_assigned_slot(ob.animation_data).fcurves`
  or `action_ensure_channelbag_for_slot(action, slot)`. `cb.fcurves.new(path, index=, group_name=)`, `.find`, `.ensure`.
- `keyframe_insert(path, index=, frame=)` still the easy path; creates action + slot automatically.
- Keyframe `interpolation`: CONSTANT LINEAR BEZIER SINE QUAD CUBIC QUART QUINT EXPO CIRC BACK BOUNCE ELASTIC;
  `easing`: AUTO EASE_IN EASE_OUT EASE_IN_OUT; handles `handle_left/right_type` (AUTO_CLAMPED VECTOR FREE ALIGNED).
- Loop: F-curve modifier `fc.modifiers.new('CYCLES')`.
- Drivers: `fc = ob.driver_add('location', 2); fc.driver.expression = 'frame*0.1'` (SCRIPTED, `use_self` exists).
  Autoexec of Python expressions works for simple expressions; `frame` is available.
- `constraints.new(type, name=)` (5.3). Constraint types include FOLLOW_PATH TRACK_TO DAMPED_TRACK CLAMP_TO.
- `ob.convert_rotation_mode(...)` new in 5.3.

## Rendering
- Engines: `CYCLES`, `BLENDER_EEVEE` (NOT `BLENDER_EEVEE_NEXT`), `BLENDER_WORKBENCH`.
- Cycles: `samples use_adaptive_sampling adaptive_threshold use_denoising denoiser device`.
- EEVEE: `taa_render_samples use_raytracing use_shadows use_fast_gi fast_gi_method volumetric_*`; `use_gtao`/`use_bloom` gone
  (bloom = compositor Glare).
- View transforms: Standard, ACES 1.3, ACES 2.0, Khronos PBR Neutral, AgX (default), Filmic, Filmic Log, False Color, Raw.
  Looks: `'AgX - Punchy'`, `'AgX - Medium High Contrast'`, … (prefixed with view name). Enum lists are empty on the
  class; only an instance validates.
- Sky texture: `sky_type` SINGLE_SCATTERING (default) / MULTIPLE_SCATTERING / PREETHAM / HOSEK_WILKIE; `sun_elevation sun_rotation
  sun_size sun_intensity altitude air_density ozone_density sun_disc`. 5.3: sun disc lights the scene — set `sun_disc=False`
  if you also have a Sun lamp.
- Video: `image_settings.media_type='VIDEO'` BEFORE `file_format='FFMPEG'`; `ffmpeg.format` MPEG4/MKV/WEBM…,
  `codec` H264/H265/AV1/PRORES…, `constant_rate_factor` HIGH/MEDIUM/…  Safer: render PNG frames, encode with system ffmpeg.
- `render.render(animation=True, frame_start=, frame_end=)` accepts frame range (5.0+).

## Import / export
- `bpy.ops.wm.{obj,stl,ply,usd,alembic,fbx}_import`, `wm.{obj,stl,ply,usd,alembic}_export`, `wm.spz_import` (splats),
  `import_scene.fbx/gltf`, `export_scene.fbx/gltf`.
- glTF 5.3: `export_image_add_compressed_images`, `export_compressed_images_type` WEBP/KTX2; `collection_center_mode`.
- USD export: `export_textures`, `visible_objects_only` removed.

## Pitfalls checklist
1. Never set enums without checking: wrong value raises TypeError listing valid ones — use that to introspect.
2. Duplicate socket names (Mix, Random Value, Math): use enabled sockets or index.
3. Saving: `bpy.ops.wm.save_as_mainfile(filepath=, copy=True)`; version with `bx.save_versioned`.
4. `bpy.ops.wm.read_factory_settings(use_empty=True)` wipes scene but leaves no World → create one.
5. Compare bpy structs with `==`, never `is` (fresh Python wrappers on every access).
6. bmesh primitives have no UVs: `bm.loops.layers.uv.new()` then `calc_uvs=True`. Colour `default_value` needs 4 floats.
7. Area lights are one-sided; nothing behind the emitter plane is lit.
8. Bundled HDRIs: `/app/blender/5.3/datafiles/studiolights/world/*.exr` (`bx.world_hdri_hidden`; Cycles only).
9. Opening a file from a script: `bpy.ops.wm.open_mainfile(filepath=)` works headless; re-fetch `bpy.context.scene` afterwards.
10. Library append: `with bpy.data.libraries.load(path, link=False) as (src, dst): dst.materials = [...]`.
11. Drivers: TRANSFORMS variables + simple expressions (`x / 0.4`) evaluate without Python autoexec.
12. Env vars into the Flatpak need `flatpak run --env=K=V`; system ffmpeg is outside → encode with `bin/encode`.
