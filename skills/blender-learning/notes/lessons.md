# Lessons (Blender 5.3.0, headless via Flatpak)

Format: what failed / root cause → fix → rule.

## Setup
- **Relative output path → `OSError: Read-only file system: 'renders'`.** The Flatpak's cwd is not the shell's
  cwd. → `bx.P()` resolves relative paths against `~/AI`. **Rule:** always pass absolute paths into Blender, or go through `bx.P`.
- **`--factory-startup` drops user prefs, so Cycles renders on CPU.** → `bx.enable_gpu()` sets
  `prefs.compute_device_type='OPTIX'`, `refresh_devices()`, enables devices, `scene.cycles.device='GPU'`.
  **Rule:** call enable_gpu in every headless Cycles script. OptiX works here (HIP warning is harmless).
- **The cleanup wiped `/tmp/claude-1000` (session scratchpad).** **Rule:** scratch files go in `~/AI/tmp`.

## Ex1 — hard surface (4 iterations)
- **v1: a slab cutter larger than the body sliced it into two floating blocks.** → frame cutter = outer box with its own
  boolean DIFFERENCE of an inner box (Boolean modifiers use the cutter's *evaluated* mesh).
  **Rule:** for a perimeter groove/inset ring, cut with a hollow frame, never a full slab.
- **v1: paint looked pastel/salmon.** Root cause: base colour too bright (0.55) + hot key under AgX.
  → base ≈0.3 linear, key 450 W, `look='AgX - Medium High Contrast'`, coat 0.5.
  **Rule:** saturated paint needs a dark-ish linear base colour (≤0.35 max channel); AgX desaturates highlights.
- **v2: emissive core rendered white-cyan.** AgX desaturates bright emission. → saturated emission colour (0,0.25,1),
  dark base, strength 4, plus compositor Bloom. **Rule:** for coloured glow use a pure, saturated emission colour + bloom, not more strength.
- **v3: Glare node defaulted to *Streaks* → vertical beam + starbursts.** In 5.x glare options are **menu input
  sockets**, not properties: `g.inputs['Type'].default_value='Bloom'` (choices: Bloom, Ghosts, Streaks, Fog Glow,
  Simple Star, Sun Beams, Kernel). **Rule:** always set Glare Type explicitly; threshold ≥1.5 so only emitters bloom.

## Ex2 — procedural materials (2 iterations)
- **`bmesh.ops.create_uvsphere` makes no UVs** → UV-mapped textures silently get constant coords. → create
  `bm.loops.layers.uv.new()` first, then `calc_uvs=True` (now in `bx.uv_sphere`). **Rule:** bmesh prims need an explicit UV layer.
- **Colour sockets reject 3-tuples** (`sequences ... should contain 4 items`). → `bx.mix` pads alpha. **Rule:** RGBA = 4 values.
- **v1 wear read as camo**: one noise thresholded at ~0.5 chips half the surface evenly. → multiply a high-freq noise by a
  low-freq "cluster" noise and threshold low (~0.3). **Rule:** wear mask = detail noise × placement mask, aim for 10–20 % coverage.
- **v1 marble = zebra stripes**: the warp noise was created but never wired. → domain warp: `Mix(VECTOR)` coords toward
  noise Color at 0.35, feed into the Wave. **Rule:** organic veins come from warping coordinates, not from raising Distortion.
- **Fabric went salmon** (same AgX issue as Ex1) → base ≤0.24 linear red, coloured (not white) sheen tint, weave scale ~50 on a 1.8 m sphere.
- **Shell: some commands hang the Bash tool** until timeout, writing nothing. First blamed on heredocs; a third hang
  (Ex7, no heredoc) never reached its first `sed`, so it stalled at `cd ~/AI`. All three hung commands began with `cd`,
  which zoxide wraps. Commands using absolute paths have never hung.
  **Rule:** no `cd` in Bash calls, use absolute paths; edit files with Edit/Write or `sed -i`.

## Ex3 — lighting (3 iterations, 4 setups: studio / HDRI / golden sky / low-key haze)
- **`bx.math()` shadowed the `math` module** → `world_hdri`, `world_sky`, `bevel`, `contact_sheet` raised
  `'function' object has no attribute 'radians'`. → `import math as _m` inside bx. **Rule:** never name a helper after a module you use.
- **`n is not bgs[0]` deleted the Background node**: bpy returns a fresh Python wrapper on every access, so `is` is
  always False. **Rule:** compare bpy objects with `==`/`!=`, never `is`.
- **Bundled HDRIs** live at `/app/blender/5.3/datafiles/studiolights/world/*.exr` (courtyard, forest, city, interior,
  night, studio, sunrise, sunset). They're low-res → pixelated background. → Light Path *Is Camera Ray* → Mix Shader between the HDRI
  Background and a plain Background: HDRI lights and reflects, camera sees the plain colour. Shadow catcher only matters for plate comps.
- **Studio fill change did nothing**: in a mid-grey cyc the backdrop bounce *is* the fill. → darken the backdrop (0.06) for contrast. **Rule:** control fill through bounce surfaces as well as lamps.
- **Golden hour (sky texture, 5.3 default MULTIPLE_SCATTERING)**: strength 0.25, sun elevation 8°. `sun_rotation` sets the azimuth; −60° backlit the
  subject (dark fronts), 120° gave front-side light. Check the shadow direction on the first render, then rotate.
- **Volumetric haze invisible** with a front spot: light scattering away from the camera. Density 0.4 in a world volume = black frame (extinction over 25 m).
  → backlight spot aimed toward the camera, Principled Volume `Anisotropy` 0.6, density 0.06, weak front key.
  **Rule:** visible beams need light shining *toward* the lens + forward scattering; world volume density ~0.03–0.08 at this scale.
- Library append: `with bpy.data.libraries.load(path, link=False) as (src, dst): dst.materials = [...]` → reuse assets across exercises.
- Env vars into the Flatpak: `flatpak run --env=NAME=val ...` (the shell env doesn't pass through).

## Ex4 — Geometry Nodes meadow (3 iterations; ~40k grass + rock instances render in ~1.5 s each)
- Whole graph built from Python in one tree: Grid → Set Position(noise Z) → Set Material; a low-freq noise →
  Map Range (soft threshold at 1−coverage) = rock mask; grass mask = 1 − mask.
- **Noise `W` input only exists in 4D mode** → KeyError. Inspect enabled sockets after setting the mode.
- Rocks: Poisson Distribute (`distribute_method='POISSON'`, Distance Min) × Density Factor = mask; Collection Info
  (`Separate Children`, `Reset Children`) + Instance on Points `Pick Instance` + random INT index = pick among variants.
  Source collection **not linked to the scene** → only the instances render (no hiding needed).
- Size distribution: random^2.5 → many small, few big. Natural-looking. Random FLOAT_VECTOR into Rotation (Euler auto-converts).
- Grass: thinning at the mask edge via Compare(random < mask) as Selection; height clumps = noise → Map Range → Z scale
  (Vector Math MULTIPLY with the random scale). The uniform lawn of v1 became clumpy in v2.
- Per-instance colour: shader Object Info > Random works for GN instances in Cycles.
- Exposed inputs: `ng.interface.new_socket(...)`, then `getattr(mod.properties.inputs, sock.identifier).value = v`.
  Re-rendering per variant in one process = a parameter sheet in seconds.
- v1 rocks rendered white: sun 4 + sky 0.3 overexposed a 0.1–0.28 albedo. Sun 2.5 + albedo ≤0.14 → reads as stone.

## Ex5 — bouncing ball (3 iterations, 84 frames, ~80 s render + ffmpeg)
- Rig: Empty at the **contact point** carries location + squash/stretch scale (world-aligned, scales from the floor);
  child ball at (0,0,r) carries rotation. Scale on the same object as rotation would squash along the spinning axes.
- Roll without slipping = driver `rot_y = x / r` using a **TRANSFORMS variable** (LOC_X, WORLD_SPACE) → simple
  expression, works with factory-startup (no Python autoexec).
- Timing from physics: fall frames = √(2h/g)·fps, heights × 0.36 per bounce, rounded to whole frames so the squash key lands on a rendered frame.
- Handles: contact keys `VECTOR` (sharp V), apex keys `AUTO_CLAMPED` (flat ease). The last x key gets `QUAD`/`EASE_OUT` → roll to rest.
  `kp.interpolation` controls the segment *after* that key. Call `fc.update()` after editing handles.
- **Verify numerically before rendering**: a per-frame table (frame_set → x, z, scale, rot) caught that scale stayed stretched
  (1.07) at the apex because only contact keys existed → key scale 1 at every apex.
- Stroboscope check image: numpy `max` over every 2nd frame (`image.pixels.foreach_get`) shows arcs and spacing in one still.
- **Area lights are one-sided**: a surface behind the emitter plane gets nothing → hard diagonal terminator line on the cyc.
  Put lights so their back half-space only contains off-screen geometry.
- Motion blur: `render.use_motion_blur=True`, `motion_blur_shutter=0.5`. Encode: `ffmpeg -framerate 24 -i f_%04d.png -c:v libx264 -pix_fmt yuv420p -crf 18`.

## Ex6 — kinetic type, GN + Scene Time, no keyframes (3 iterations)
- String to Curves options are **menu sockets** in 5.3 (`Align X`='Center', `Pivot Point`='Bottom Center', `Overflow`…);
  outputs `Curve Instances` (one instance per char) + `Pivot Point` field. Default font = built-in.
- Fill Curve / Extrude Mesh operate *inside* instances → fill+extrude each letter **before** rotating it (Fill Curve
  triangulates in its local XY, so a rotated curve fills wrong). Extrude `Top` output → Set Material selection for face vs sides.
- Stagger: Index·STAGGER+START → Map Range (`interpolation_type='SMOOTHERSTEP'`, clamp) of Scene Time `Frame` = per-letter 0..1 ease.
  Pop: `e + 0.18·sin(πe)`. Rotate/Scale Instances about the `Pivot Point` field.
- **Bounding Box of raw instances returned 0** → Realize Instances first. **`evaluated.to_mesh()` ignores instances** → realize
  before the Group Output if you want to measure/verify numerically.
- Hide a zero-width object properly (scale all axes by the ease), or a min-clamped cube leaves a glowing dot.
- **EEVEE world + Is Camera Ray trick hid the HDRI from reflections too** (dull gold) → in EEVEE, just use the HDRI when a backdrop fills the frame.
- **EEVEE drew a hard band on the cyc curve**; Cycles didn't. → compare a single still in both engines before committing to a long render.
- Specular glints passing the bloom threshold during flips = free motion-graphics sparkle.

## Ex7 — seamless turntable of the Ex1 prop (2 iterations, 96 frames, MP4 240 KB + GIF 1.7 MB)
- `bpy.ops.wm.open_mainfile()` inside the script reuses a finished scene (materials, lights, bloom effect survive).
- **Parent the hidden boolean cutters too**; otherwise vents/grooves slide across the spinning body.
- Seamless loop: key 0 at frame 1 and 2π at frame N+1 (LINEAR), render 1..N. Verified numerically:
  diff(N+1, 1)=0.00001 (≈ identical) and diff(N, 1)=0.0044 ≈ a normal step diff(2, 1)=0.0045 → no hitch at the wrap.
- Turntable framing must fit the widest silhouette over the whole spin; the Ex1 hero camera cropped the top → pulled back 25%.
- Encoding is outside the Flatpak: `bin/encode frames_dir out` → H.264 MP4 + palettegen/paletteuse GIF (fps 12, 480 w, `-loop 0`).
- Test bugs are bugs too: a cube is identical after 90° (use 45° to prove a diff); PNG pixels read back are display-encoded, not linear.

## Ex8 — Video Sequence Editor showreel (2 iterations; whole 11.5 s edit renders in ~3 s)
- 5.3 API: `scene.sequence_editor_create().strips` → `new_movie/new_image/new_sound(name, filepath, channel, frame_start)`,
  `new_effect(name, type, channel, frame_start, length=, input1=, input2=)`. Handles: `left_handle`, `right_handle` (exclusive), `duration`.
  Probing function params: `coll.bl_rna.functions['new_effect'].parameters` (a bound method has no `bl_rna`).
- Image sequence = `new_image(first_file)` + `strip.elements.append(basename)` for the rest.
- **A meta strip does not grow to fit strips created via `meta.strips.new_effect`**: it stayed 1 frame long, shifted the
  whole cut and even swapped the first dissolve's inputs. → set `meta.right_handle` explicitly.
- CROSS dissolve: `new_effect('X','CROSS', ch_above, frame_start=incoming.left_handle, input1=outgoing, input2=incoming)`; length comes from the overlap.
- Check the program arithmetic: Σclips − overlaps (48+84+84+96−36 = 276) must equal the scene range.
- **Use the Standard view transform for display-referred footage** (AgX already baked in): verified pixel-exact,
  top-half diff 0.00000 vs the source PNG (captions sit in the bottom half, so compare regions, not whole frames).
- Text strips default to a monospace font → `bpy.data.fonts.load('/app/blender/5.3/datafiles/fonts/Inter.woff2')`;
  set `wrap_width`, `anchor_x/y`, `use_box`, `box_color`. Fades = `blend_alpha` keyframes; audio fades = `volume` keyframes (keys go to the scene action).
- Audio out: `ffmpeg.audio_codec='AAC'`, `audio_mixrate=48000`, `audio_channels='STEREO'`. Verify with ffprobe (streams, frames)
  and `volumedetect` per time window: −44 dB → −21.8 dB fade-in, −45 dB at the tail. Music synthesized with `ffmpeg -f lavfi aevalsrc`.

## Ex9 — camera tracking in a live window, graded against a synthetic ground truth
- GUI run: `flatpak run --command=blender org.blender.Blender --factory-startup --python s.py -- args` (no `-b`).
  The script registers `bpy.app.timers.register(main, first_interval=2.0)` so the window exists, writes JSON,
  then `bpy.ops.wm.quit_blender()`. The skill's `track_camera.run()` borrows the largest area as a Clip Editor.
- Synthetic plate (`ex9_plate.py`): textured blocks at many depths, 35 mm / 36 mm sensor, dolly + pan, truth.json per frame.
- **Grading trap: a position-only similarity fit can't fix roll about a near-straight dolly path** → constant 47° "error".
  Fit the alignment rotation from camera *orientations* (SVD of Σ Rg·Rsᵀ), then scale/translation from positions.
- Results (72 frames, 6.2 m path):
  | solve | tracks | solve err | focal | pos RMS | rot mean |
  |---|---|---|---|---|---|
  | focal given | 18 | 0.74 px | 35.00 | 1.4 cm | 0.10° |
  | focal unknown | 18 | 0.74 px | 36.98 | 2.1 cm | 0.31° |
  | unknown + dense (thr 0.05, 30 px) | 99 | 0.41 px | 36.09 | 3.2 cm | 0.23° |
  **The solve error is not a quality metric**: a wrong focal barely moved it, and the lowest error had the worst path.
  Give the real focal/sensor when known.
- Sliding, measured: world points projected through solved vs true camera: 1.0 px RMS, 3.9 px max on the nearest point
  in the last frames, where tracks leave frame. Above the ~0.5 px sliding threshold near the end.
- **Insert comp: shadow far too dark** (black blob vs the plate's blue-grey shadows). Alpha-over was done on tone-mapped
  (AgX) PNGs; shadow-catcher alpha is a *linear* light ratio. → composite in scene-linear (EXR plate + EXR render) or let the
  compositor do it before the view transform.

## Phase 5 — 10-task quiz (`scripts/quiz.py`, numeric assertions): first try 9/10, 10/10 after one fix
Passed first try: Array modifier counts/length · EXACT boolean volume (matches the 64-gon prism to 4 decimals) ·
Bezier ease (frame 7 at 0.78 vs linear 1.25) · TRANSFORMS driver · GN instance+realize counts · TRACK_TO aim (0.00000°) ·
shape key at 0.5 · Layer Weight→Ramp→Emission wiring · GLB export/import round trip (108 tris, dims exact).
- **FAIL → fixed: Compositor Brightness/Contrast `Brightness` is a percent (−100..100)**, like the legacy node. 0.3 moved
  the mean by 0.008; 30 moved it 0.25 → 0.61. Sockets don't expose min/max, so **measure the effect**, don't assume 0–1.
