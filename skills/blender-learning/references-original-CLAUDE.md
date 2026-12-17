# Blender learning workspace (~/AI)

Blender **5.3.0** (Flatpak `org.blender.Blender`, Python 3.13). GPU: OptiX.
Plugins installed: `blender-agent-skills` (32 skills, targets 5.2 LTS/5.3 — matches) and `video-to-blender`
(`procedural-blender-nodes` skill, needs 5.2+ — matches). Both reviewed: no hooks/MCP/network; safe.

## Layout
- `bin/bl script.py [args]` — run headless (factory settings). `~/.local/bin/blender` wraps the Flatpak.
- `bin/encode frames_dir out [fps]` — system ffmpeg (outside the Flatpak): f_%04d.png → out.mp4 (H.264) + out.gif (palette, loop).
- `lib/bx.py` — verified helpers (scene, bmesh prims, `cyc`, bevel/boolean, camera/lights, materials + shader-graph
  helpers, 5.x F-curves, compositor effects, GN modifier + `gn_set_input`, `menu`, `world_hdri_hidden`, `turntable`,
  `frame_table`, `image_diff`, `strobe`, render/video, `save_versioned`). Import: `sys.path.insert(0, os.path.expanduser('~/AI/lib'))`.
  New helpers get a check in `scripts/test_bx_promoted.py` (7/7 pass).
- `scripts/` exercise scripts · `renders/exN/` previews + versioned .blend · `notes/api-cheatsheet.md` · `notes/lessons.md`
- Scratch: `~/AI/tmp` (session /tmp scratchpad gets wiped).
- PNG frame folders were deleted on 2026-12-14 (MP4/GIF, stills, sheets and .blend files kept). Re-render the sources before
  rerunning `ex8_sequencer.py` (needs ex5/v3 + ex6/v3 frames) or `ex9_track.py` / `ex9_insert.py` (need ex9/plate/frames).

## Rules
- Never guess API names: introspect (setting a bad enum raises TypeError listing valid values).
- Never overwrite .blend files: `bx.save_versioned()` → `name_v001.blend`, …
- Learning renders: ≤640px wide, 16–48 samples. View every render and critique it before moving on.
- Shell: `export _ZO_DOCTOR=0;` and **no `cd`**: every Bash call that hung began with `cd` (zoxide). Use absolute paths;
  edit files with Edit/Write or `sed -i`.
- Use absolute paths into Blender (Flatpak cwd differs); `bx.P()` resolves relative paths against ~/AI.
- Animation: print a per-frame numeric table (`bx.frame_table`) before rendering; check loops with `bx.image_diff`.

## Progress (learning plan)
- Phase 1 install/review ✅ · Phase 2 cheatsheet ✅ · Phase 3 exercises ✅: Ex1 hard-surface (v4) · Ex2 materials (v2) ·
  Ex3 lighting (v3) · Ex4 GN meadow (v3) · Ex5 bounce (v3) · Ex6 kinetic type (v3) · Ex7 turntable (v1) ·
  Phase 4 promote lessons ✅ (bx helpers + tests, cheatsheet, this file)
  Phase 5 quiz ✅ (9/10 first try → 10/10; `scripts/quiz.py`)
  Phase 6 report ✅ (`notes/report.md`)
- Learning plan complete. Extra topics: Ex8 VSE showreel ✅ (v2, `renders/ex8/v2/showreel.mp4`) · Ex9 camera tracking (GUI) ✅ solve graded; insert shadow comp needs a scene-linear redo. More ideas at the end of notes/report.md.

## Hard-won lessons (5.3)
- `--factory-startup` ⇒ Cycles on CPU: call `bx.enable_gpu()` every script.
- Engine id `BLENDER_EEVEE` (not `_NEXT`). Video: `media_type='VIDEO'` before `file_format='FFMPEG'`.
- `Action.fcurves` gone → channelbag (`bx.fcurves(obj)`). `scene.node_tree` gone → `scene.compositor_effects` (`bx.comp_effect`).
- Menu sockets (Glare Type, String to Curves Align/Pivot) via `bx.menu`. Glare defaults to Streaks: Bloom + Threshold ≥1.5.
- Perimeter grooves: cut with a hollow frame cutter, never a full slab. Turntables must spin the hidden cutters too.
- Saturated colours under AgX: dark linear base (≤0.35), saturated emission + bloom rather than more strength.
- Musgrave texture removed (use Noise `noise_type`); Noise output is `Factor` not `Fac`; Noise `W` only in 4D.
- Mix / Random Value have duplicate socket names per data type: select enabled sockets.
- bmesh prims have no UVs: add a UV layer + `calc_uvs=True`. Colour default_values need 4 components.
- Wear = detail noise × low-freq cluster noise, low threshold. Marble veins = domain-warped Wave (Mix VECTOR → noise).
- Compare bpy objects with `==`, never `is`. Don't name helpers after modules (bx uses `_m` for math).
- Bundled HDRIs in `bx.HDRI_DIR` (low-res): `bx.world_hdri_hidden` hides them from camera rays, Cycles only.
- Visible light shafts: backlight toward camera + volume Anisotropy ~0.6, world density 0.03–0.08.
- Area lights are one-sided (terminator line on walls behind them).
- GN: realize before BoundBox / to_mesh() checks (instances are invisible to both). Fill letters before rotating them.
- EEVEE vs Cycles: test one still in both (EEVEE banding on cyc; camera-ray world trick breaks EEVEE reflections).
- Drivers: TRANSFORMS variables + simple expressions work headless (no autoexec).
- Seamless loop: key frame 1 and N+1, render 1..N; verify diff(N+1,1)≈0 and diff(N,1)≈diff(2,1).
- Tracking: GUI via `--python` + `bpy.app.timers` + quit_blender. Solve error ≠ accuracy; grade vs ground truth with orientation-based alignment.
- VSE: meta strips don't grow to fit their contents (set handles). Standard view for display-referred footage. Text strips need a real font (Inter).
