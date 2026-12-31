---
name: blender-learning
description: "Hard-won Blender 5.3 headless scripting lessons, a verified bpy helper library (bx.py), API cheatsheet, example scenes and the Blender Vitals workflow. Use for any Blender script, scene, render, animation, geometry-nodes, material, lighting or video edit in Agent Hub."
---

# Blender learning kit

This kit packages the learnings from a full Blender 5.3 headless learning project: what failed, the root cause, the fix, and working code. Use it before writing Blender Python so you do not repeat known API traps.

## Kit layout

- `lib/bx.py` — verified helpers: scene setup, bmesh primitives, `cyc`, bevel/boolean, camera/lights, materials and shader graph helpers, 5.x F-curves, compositor effects, geometry-nodes helpers, `menu`, `world_hdri_hidden`, `turntable`, `frame_table`, `image_diff`, `strobe`, render/video, `save_versioned`.
- `notes/lessons.md` — every hard-won lesson by topic (setup, materials, lighting, GN, animation, turntable, VSE, tracking).
- `notes/api-cheatsheet.md` — Blender 5.3 API cheat sheet.
- `notes/introspection-5.3.txt` — introspected API facts for 5.3.
- `notes/blendervitals.md` — reusable Blender Vitals scene/render audit workflow.
- `notes/report.md` — the learning project report and ideas.
- `scripts/` — exercise scripts (hard-surface, materials, lighting, GN meadow, bouncing ball, kinetic type, turntable, VSE showreel, tracking, quiz, `test_bx_promoted.py`).
- `bin/bl` — `bl [scene.blend] script.py [args]` runs a script in headless Blender (with a `.blend` first, it opens that file before the script: the way to change a saved scene) with factory settings and at most `BL_THREADS` CPU threads (default 4; `BL_THREADS=0` uses every core). It is on PATH as `bl`. For long renders start it with `job start` and wrap it in `gpu-run` (toolbox skill); restartable frame renders: film-pipeline's `render/render_frames.py`.
- `bx.save_scene(path=None)` — saves the scene in place: backup in the project's `backups/`, outside media gathered into `sources/media/`, relative paths; see "The .blend is the work". `bx.collect_media()` does the gathering alone.
- `bin/encode` — frames folder → H.264 MP4 + GIF with ffmpeg.
- `references-original-CLAUDE.md` — the original workspace notes (mentions the author's Flatpak setup; paths here are adapted for the hub container).

## The .blend is the work

The user opens the scenes in Blender and edits them by hand, so a saved `.blend` is the source of every shot,
model and animation, not the script that first built it:

- Build a scene once, save it with `bx.save_scene('sources/scenes/shot07.blend')`, and from then on change that file:
  `bl sources/scenes/shot07.blend scripts/edit_shot07.py` opens it and runs a few lines that end in `bx.save_scene()` (the old file
  goes to `backups/` first). Never rebuild a scene from a script over a file the user may have edited.
- The scene must open complete when the user downloads the `sources/` folder: every texture, HDRI, clip,
  sound, font and linked .blend lives in `sources/media/` with a relative path. `bx.save_scene()` copies in
  whatever is outside and prints `WARNING missing` for files that exist nowhere: fix those before you stop.
- Make it pleasant to edit by hand: name objects, collections, materials, cameras and lights; animate with real
  keyframes (no drivers, frame handlers or Python expressions that need a script running); leave modifiers and
  node trees live; mark shots with timeline markers; keep textures and media in the project with relative paths.
- Render from the saved file (film-pipeline's `render_frames.py --blend …`), so the render is what the user
  sees when they open it.

## How to use

1. Read the relevant section of `notes/lessons.md` and the cheat sheet before writing code.
2. Use `lib/bx.py` instead of re-deriving helpers. In a script run by headless Blender:

   ```python
   import sys, os
   sys.path.insert(0, os.path.join(os.environ.get('BLENDER_LEARNING_HOME', '/opt/agent-hub/skills/blender-learning'), 'lib'))
   import bx
   bx.enable_gpu()   # --factory-startup uses CPU unless you enable the GPU
   ```

3. Work in the user's project directory (the hub sets `AGENT_HUB_CWD`); `bx.P()` resolves relative paths there. Save scenes with `bx.save_scene()`: one working file per scene in `sources/scenes/`, the previous state kept in `backups/`. `bx.save_versioned()` makes a separate numbered copy (a snapshot to show or hand over).
4. Never guess API names: introspect (`dir()`, enums raise TypeError with valid values). Render small previews (≤640 px, low samples) and inspect them before final renders.
5. Print a per-frame numeric table with `bx.frame_table` before rendering animation; check loops with `bx.image_diff`.

## Key rules (full detail in notes/lessons.md)

- `--factory-startup` drops prefs → Cycles runs on CPU; call `bx.enable_gpu()` in every headless Cycles script.
- Blender 5.3: engine `BLENDER_EEVEE`; `Action.fcurves` gone → channelbag via `bx.fcurves(obj)`; `scene.node_tree` gone → `scene.compositor_effects` (`bx.comp_effect`); Glare/Menu options are menu input sockets (`bx.menu`).
- Saturated colours under AgX: dark linear base (≤0.35) + saturated emission + bloom.
- Client work renders in Cycles (GPU, denoised), test stills included; EEVEE "feels like a video game". Cut time with samples (16 + adaptive .08 matched 32 at 1.2/255) and parallel workers, not the engine or the resolution.
- Realism over primitives: real proportions, bevels, small parts (buttons, screws, labels, grilles), PBR roughness/wear variation, objects grounded with contact shadows; check a close-up still of each model before animating. Glow should glow, not burn: magic comes from motion and fine particles, not bloom blobs.
- bmesh primitives need an explicit UV layer + `calc_uvs=True`; colour sockets need RGBA 4-tuples.
- Compare bpy objects with `==`, never `is`; don't shadow module names (`import math as _m`).
- Geometry Nodes: realize instances before BoundBox / `to_mesh()` checks; Noise `W` exists only in 4D; inspect enabled sockets.
- Area lights are one-sided; visible light shafts need light toward the camera + forward-scattering volume.
- Seamless loops: key frame 1 and N+1, render 1..N; verify with `bx.image_diff`.
- Media: `media_type='VIDEO'` before `file_format='FFMPEG'`; VSE meta strips need explicit `right_handle`; use Standard view transform for display-referred footage.
- Always pass absolute paths into Blender; scratch files go in `$TMPDIR` (the hub scratchpad), not `/tmp`.
