# Blender 5.3 learning run — report

Headless Blender 5.3.0 (Flatpak, Python 3.13, OptiX), driven entirely from Python scripts.
Everything here is reproducible: `bin/bl scripts/<exercise>.py <outdir>`; videos via `bin/encode`.

## Outcome at a glance

| Phase | Result |
|---|---|
| 1 Install + plugin review | Blender 5.3.0 + two skill plugins, reviewed safe (no hooks/MCP/network) |
| 2 API cheatsheet | `notes/api-cheatsheet.md`: 5.x API changes verified by introspection, corrected during the run |
| 3 Seven exercises | All done; 2–5 iterations each, every render viewed and critiqued |
| 4 Promote lessons | 9 new helpers in `lib/bx.py` + `scripts/test_bx_promoted.py` (7/7 pass) + `bin/encode` |
| 5 Quiz | `scripts/quiz.py`, 10 numerically verified tasks: **9/10 first try**, 10/10 after one fix |
| 6 Report | this file |

## The exercises

| # | Exercise | Final | Iter. | The lesson that mattered most |
|---|---|---|---|---|
| 1 | Hard-surface prop (booleans, bevels, emissive core, bloom) | [v5](../renders/ex1/v5_effects.png) | 5 | Perimeter grooves need a *hollow frame* cutter; a slab cutter slices the body in two |
| 2 | Procedural materials: worn metal, marble, fabric | [v2](../renders/ex2/v2.png) | 2 | Wear = detail noise × low-freq cluster mask; marble veins come from *domain warping*, not more distortion |
| 3 | Lighting: studio / HDRI / golden sky / low-key haze | [sheet](../renders/ex3/v3/sheet.png) | 3 | In a grey cyc, the bounce *is* the fill; light shafts need a backlight aimed at the lens + forward scattering |
| 4 | Geometry Nodes meadow: terrain, masked rocks, 40k grass | [sheet](../renders/ex4/v3/sheet.png) | 3 | Exposed inputs + one process = a parameter sheet in seconds; size = random^2.5 looks natural |
| 5 | Bouncing ball: physics timing, squash & stretch, roll driver | [strobe](../renders/ex5/v3/strobe.png) · [mp4](../renders/ex5/v3/bounce.mp4) | 3 | Print a per-frame numeric table *before* rendering: it caught a stretched apex no still would show |
| 6 | Kinetic type: GN + Scene Time, zero keyframes | [sheet](../renders/ex6/v3/sheet.png) · [mp4](../renders/ex6/v3/kinetic.mp4) | 3 | Instances are invisible to `to_mesh()` and Bounding Box: realize first. EEVEE ≠ Cycles: test a still in both |
| 7 | Seamless turntable of the Ex1 prop + ffmpeg | [quarters](../renders/ex7/v1/quarters.png) · [mp4](../renders/ex7/v1/turntable.mp4) · [gif](../renders/ex7/v1/turntable.gif) | 2 | Key frames 1 and N+1, render 1..N; proved seamless: diff(N→1)=0.0044 ≈ a normal step 0.0045 |

### Extra topics (after the plan)

| # | Topic | Output | Key lesson |
|---|---|---|---|
| 8 | Video Sequence Editor showreel: dissolves, titles, captions, music with fades | [mp4](../renders/ex8/v2/showreel.mp4) | Meta strips don't grow to fit their contents; use the Standard view for display-referred footage (pixel-exact) |
| 9 | Camera tracking in a live window, graded against a synthetic ground truth | [insert](../renders/ex9/insert_v1/insert.mp4) | Solve error ≠ accuracy (best camera: 0.10° / 1.4 cm with the focal given). **Open item:** the insert's shadow comp must be redone in scene-linear |

## What changed in my approach

1. **Verify with numbers, then with eyes.** The most valuable checks were numeric: the frame table (Ex5), vertex and
   span counts (Ex6), loop-seam pixel diffs (Ex7), volume/count/aim assertions (quiz). They caught bugs that look fine in a single still.
2. **Introspect, don't assume ranges or names.** Wrong guesses were never loud: Brightness 0.3 is 0.3 % (quiz),
   Noise `W` only exists in 4D, String to Curves / Glare options are menu sockets, and a "missing" API
   (`Mesh.set_sharp_from_angle`) turned out to exist when tested.
3. **Python-level traps.** A helper named `math` shadowed the module, breaking four helpers at once. `is` on bpy structs is
   always False, which silently deleted a world node. Both are now in the rules.
4. **Light physics explains most "ugly" renders.** AgX desaturating bright colours (Ex1, Ex2), bounce acting as fill (Ex3),
   one-sided area lights drawing terminator lines (Ex5), scatter direction hiding haze (Ex3), overexposure washing rocks white (Ex4).
5. **Test the tests.** A cube looks identical after a 90° turn, PNG pixels read back are display-encoded, and single pixels carry
   dither grain. Three test failures were test bugs, not helper bugs.

## Mistakes worth remembering

| Mistake | Cost | Now |
|---|---|---|
| Blamed heredocs for shell hangs; the real common factor was `cd` (zoxide) | 3 timeouts (~15 min) | No `cd`; absolute paths only |
| Dead code: warp noise created but never wired (Ex2 marble) | 1 iteration | Look at the graph's consumers, not just its nodes |
| Light behind the cyc wall, then a one-sided area light (Ex5) | 2 iterations | Check a light's back half-space |
| Called v1 Ex6 text "off-centre" from partial words | harmless recentre | Judge layout on a finished frame |
| EEVEE world camera-ray trick kills reflections | dull gold (Ex6 v1) | `world_hdri_hidden` is documented Cycles-only |

## Toolkit now in place

- `lib/bx.py`: scene/mesh/cyc/bevel/boolean, camera & lights, Principled + shader-graph helpers (`mix`, `math`, `noise`,
  `bump`, `ramp`, `coords`), F-curves/keys/drivers, compositor effects, GN modifier + `gn_set_input`, `menu`,
  `world_hdri_hidden`, `turntable`, `frame_table`, `image_diff`, `strobe`, `contact_sheet`, render frames/stills, `save_versioned`.
- `bin/bl` (headless runner) · `bin/encode` (MP4 + palette GIF) · `scripts/quiz.py` (regression quiz) ·
  `scripts/test_bx_promoted.py` (helper smoke tests).
- Notes: `notes/lessons.md` (failure → cause → fix → rule, per exercise) · `notes/api-cheatsheet.md` (5.3 API facts).

## Suggested next steps

1. **Rigging + simulation** (untouched so far): an armature with IK on a simple limb, then a cloth drape or rigid-body stack baked and rendered.
2. **Texture baking + export**: bake the Ex2 procedural materials to PBR maps on a low-poly mesh, then do a GLB round trip (the quiz proved the export path).
3. **Compositing passes**: render EXR passes (AO, mist, cryptomatte) and grade them in a compositor effect.
4. **Make the quiz harder**: add tasks from new areas and rerun it after each Blender update (5.3.1 is out and fixes a GN image colour-space bug).
5. **Disk housekeeping**: `renders/` is ~165 MB, mostly PNG frame sequences (ex5/ex6/ex7). The MP4s are kept, so the frames could be pruned if space matters.
