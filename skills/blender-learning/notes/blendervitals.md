# BlenderVitals techniques (instagram.com/blendervitals), read 2026-12-16

Source: slides of 38 carousel posts chosen from the newest 132 covers, read while the user was logged in. Values are copied
from the slides unless marked **ours**. Reels and the rest of the page were not studied. Only the sunbeam, hologram and dissolve node graphs were
read at full size; other small numbers came from reduced sheets, so check them against `tmp/blendervitals/slides/NNN_<id>_KK.jpg` before relying on them.
Video slides were not captured (product platforms, product ring spin, grid motion graphics), so those recipes may be incomplete. Captions mostly sell an ebook.
Tests: Blender 5.3.0, `scripts/ex10_blendervitals.py [name]`, renders in `renders/ex10/` (`sheet.jpg`; the two proximity tiles there are the failed first run, see `proximity_a/b.png`).
Links: `https://www.instagram.com/blendervitals/p/<id>/`.

## Tested here
| Technique | Recipe | Result (ours) | Post |
|---|---|---|---|
| Fake sunbeam | Open cone, object **Shadow ray visibility off**. Alpha = Noise(Normal coords, scale 5) x ramp(Generated Z: black-white-black) x inverted Layer Weight Facing (blend .9). Emission 5, warm | Works. Not faster than a world volume in our tiny scene (1.34 s vs 1.36 s), so the speed claim is unconfirmed; the gain is an art-directable beam | DcjIftkIMno |
| Hologram | Wave bands Z scale 15 -> ramp .6-.8, x.5 + (Facing, blend .4)^2 + .08, x white-noise flicker (.75-1), x6 -> Emission, **Add Shader** with Transparent | Works. x6 + bloom clips to near white under AgX: lower it for a stronger colour | DgFtByVkcw_ |
| Dissolve, glowing edge | Mix(Noise scale 5 detail 12 dist .8, Object coords, .561) -> Mapping -> Gradient -> ramp A = Mix Shader factor (Transparent/Principled), ramp B = narrow orange emission band, 20. Animate Mapping X | Works; Mapping X .25 -> -.4 swept the monkey | DfsLDZAoJgp |
| Light trails | Image as emission (20) + ramp -> alpha; in UV, **scale the island to a sliver on X** so each image row becomes one long streak | Works; same ribbon unsqueezed shows broken dashes | DdJoN3ZkcAZ |
| Light groups | View Layer > Light Groups, assign lights / world / emissive objects, Add the `Combined_<name>` passes in the compositor; change one factor to relight without rendering | Works. Sum matches the normal render within 1/255. API: `view_layer.lightgroups.add(name=)`, `obj.lightgroup=` | DdB5z3EEVhv |
| Drifting dust | Cube -> Mesh to Volume -> Distribute Points in Volume -> Instance ico spheres (random scale) -> Set Position offset = 4D Noise - .5, W driver `#frame/1500` (we used /150) | Works; only visible inside a spot beam | DdWwKb4oDui, DfLLw0zmxZ0 |
| Cube wave without GN | Vertex Weight Proximity (vertex group, target Empty, Geometry/Vertex, lowest 2 m, highest 0, Smooth) -> Displace 1.5 with that group -> Essentials *Instance on Elements* (Keep Surface and Align Rotation off) | Works. **Proximity mode must be GEOMETRY**: OBJECT gives one weight for the whole mesh and nothing moves. We used Displace mid level 0 and left Align Rotation on. The asset is in `datafiles/assets/nodes/geometry_nodes_essentials.blend` | DfpWXiiEarl |
| Lens flare | Two Glare nodes: Bloom (threshold 20, strength .1) then Ghosts (threshold 20, strength .08, 2 iterations, warm tint) | Works; keep the threshold high so only the lamp flares | DgnUudAlCZm |
| Sliced 3D letter | Stack of thin copies of the text (Array, constant offset, 50), noise ramp -> alpha, second ramp -> emission on the cut edge; raise Transparent bounces to 32 | Works (stack built in GN, 60 copies). Too few Transparent bounces shows black patches; one remained at 32 | Dg781ycGwDu |
| Flickering light | Keyframe Power, add a **Noise F-curve modifier**; higher scale = slower, higher strength = brighter | Works, **but their example (key 10, strength 200) swings -50..70 W, negative in 41 % of frames**. Noise is centred on the key: set the key to at least .33 x strength (70/200 gave 10..130) | DgkqdLtjpri |

## Read, not tested
- **Gobo**: Cycles: image texture in the light's own nodes -> Emission. EEVEE: no light nodes, so put an image plane in front, image colour -> Alpha. DgIoJp3iQuh
- **Window light**: glass blocks light; turn off Shadow ray visibility on the panes (Alt-click applies to all selected). Dgz96TmobIb
- **Fog**: scene-sized cube, Display As Bounds, Principled Volume density .002, anisotropy .5. DgfwAnHCdhO
- **IES**: IES Texture -> Emission strength, Blackbody -> colour. DgiNyufoYcp
- **Camera cuts**: select camera, playhead on the frame, Ctrl+B in the timeline binds it to a marker. DgAyBq-FEeq
- **Change background without re-rendering**: Film Transparent, RGBA PNG, Alpha Over in the compositor. Dg23zGtiR2n
- **Lens dirt**: Mix (colour) of render and dirt image scaled to render size, factor .35. Dgibgc5oPmx
- **X-ray**: Solidify -.001 m, Volume bounces 3, Principled Volume density 750, anisotropy .97. Df225oVoH2d
- **Dispersion glass**: three Glass BSDFs (cyan, magenta, yellow) with different IOR, added together. DfplsY3CY7z
- **Two HDRIs**: Light Path camera ray mixes a lighting HDRI and a background HDRI (ours: breaks EEVEE reflections, see lessons). DfXrduvnUdt
- **Fake caustics**: area light just under the water projecting a caustics image distorted by 4D noise; `#frame/500` drivers; water alpha driven by Light Path. DfVFfLHlPuZ
- **Hide tiling**: Voronoi colour -> Mapping rotation, or blend a second texture with noise. DfutfGnFukV
- **Word made of objects**: String to Curves -> Fill -> Extrude -> Mesh to Volume -> Distribute Points in Volume -> Merge by Distance -> Instance. Df-N92XlsRm
- **Product platforms**: points on a plane, cube instances with heights from moving noise, product instanced on top faces (Normal Z), shader Bevel node for soft edges. Dgs1aZ1jcy0
- **Product ring spin**: points in a circle, keyframe the angle 0 -> 360, Bezier ease. DgqhojLjsbv
- **Wireframe render**: Freestyle .3 px, Edge Mark only, mark all edges. Df-1fMiFP3F
- **Clay render**: View Layer > Override > Material Override. Dfmcde_EdQg
- **Draw on a surface**: curve Draw tool, Depth = Surface, then bevel depth. DfSes1oGiA5
- **Crevice dirt**: Ambient Occlusion node -> ramp -> Mix factor. DemQ1_BlTSW
- **Surface imperfections**: fingerprints -> roughness, scratches -> normal map. DehHqswEaeC
- **Compositor nodes to know**: Color Correction, Tune Image, Color Balance, RGB Curves, Lens Distortion dispersion, Film Grain (tick Animated). De_9mfXkZjb
- **GPU memory**: Render Region + Crop, purge unused data, Decimate, noise threshold .05-.1, Simplify texture limit 2048, tile size 512, Persistent Data for animation. DfsBJ1klWTx
- **Droplets**: Poisson points on the object, flattened UV spheres with random scale, Glass roughness .005, IOR 1.5 (ours: real water is 1.33). Dg_DaLZG1Fl
- **Common faults**: uneven bevel = apply scale; mirror follows the origin; flipped normals = Face Orientation overlay. DgLlOZUmoLX
- Also read: cracked ice (Voronoi Distance to Edge, two Bumps) DfvGzRKo1-V; depth of field Dg0RQpvFABS; grid motion graphics DgGVv4cG0yd (video; the setup was not shown on its still slides).
