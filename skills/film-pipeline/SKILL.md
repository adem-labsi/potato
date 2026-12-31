---
name: film-pipeline
description: End-to-end method and tested scripts for motion films, launch films and video edits made by agents (Blender, AI clips, archive footage, titles) - plan and beat grid, every shot a .blend and the edit a FilmCraft project the user can change by hand, music beat analysis, voice-over alignment (Whisper), restartable GPU renders of saved scenes, titles in EffectCraft or Blender, mix in SoundCraft to -14 LUFS, NVENC encodes, and frame/film QA. Use for any video deliverable, alongside project-workflow, blender-learning and arabic-text.
---

# Film pipeline

Distilled from two finished films: Posta "SIGNAL" (48 Blender shots, 4:26, Arabic voice-over, 25 fps) and the
ANEP Excellence Com Award launch film (AI clips, archive footage, Blender logo passes, Arabic kinetic titles,
24 fps). Scripts are in `scripts/` next to this file (`$S` below = `/opt/agent-hub/skills/film-pipeline/scripts`).
Follow the project-workflow skill for notes, versions, jobs and QA; this skill is the video-specific part.

**The user edits films by hand.** Every part of a film lives in a file an app opens, and the renders and the
MP4 are exports of those files:

| Part | Source file | Export |
|---|---|---|
| each 3D shot | `sources/scenes/<shot>.blend` (keyframed, named, live modifiers) | frames in `work/frames/<shot>/`, encoded to `sources/media/shots/<shot>.mp4` for the edit |
| titles, motion graphics | EffectCraft `sources/titles/<name>.ecproj` (or text in the shot's .blend) | RGBA PNG frames or VP9 WebM in `sources/media/titles/` (section 7) |
| the edit | FilmCraft `sources/edit/<film>.fcproj` (or Blender's video editor in `sources/edit/<film>.blend`) | `out/<film>_v07.mp4` |
| music edit and mix | SoundCraft `sources/sound/<film>.scraft` | `sources/media/sound/final_mix.wav` |
| stills, posters, plates | PhotoCraft `sources/images/<name>.psd` with named layers | PNG in `out/` or `sources/media/images/` |

Music, voice-over, footage, AI clips and logos go in `sources/media/` before a project uses them, so the
sources folder opens complete after a download (project-workflow: "Folders"; check with
`python3 $AGENT_HUB_SKILLS/project-workflow/scripts/sources_check.py sources`). The scripts below live in the
skill or in `scripts/`; they analyse, render saved files, encode and check, and none of them is where the film
lives.

## 1. The order of work

1. **Brief → PLAN.md**: hard rules (length, size, fps, languages, brand, what must and must not appear), the
   idea, a shot table with times, the music direction and the voice-over table (project-workflow templates).
2. **Sound first**: choose or generate the music, analyse its grid (`beats.py`), place the voice-over. The
   picture is cut to the sound, not the other way round.
3. **The edit** (section 3): a FilmCraft project with every shot, title and sound in place, from the start.
4. **Look development on stills**: one approved still per shot before animating anything.
5. **Test renders** across each move, then **final renders** as restartable jobs on the GPU.
6. **Titles** in EffectCraft, the **edit** updated with the final renders, the **mix** in SoundCraft, **export**,
   **encode**, **QA**, deliver master + share copy, and list the source files with them.

## 2. Quality bar (from what the clients rejected)

- Photoreal or deliberately stylised, never "PS1": no low-poly primitives, no flat untextured materials.
  Models have real proportions and small parts (bevels, buttons, screws, labels, grilles); materials are PBR
  with roughness and wear variation. Check close-up stills of every model before animating it.
- Render in Cycles (GPU, denoised), never EEVEE, including the test stills you show: "EEVEE makes it feel like
  a video game" (Posta, 2026-12-30). Save time with samples and the adaptive threshold, not the engine.
- Every object is grounded: contact shadows, correct perspective, nothing floating. Motivated, cinematic
  light (practicals, haze, rim light), shallow depth of field, real lens character.
- "Magical" comes from motion and fine particles or glints (graceful eases, light particles that assemble), not
  from bloom, haze or glow blobs: "glow must glow, not burn".
- Cuts and title hits land on beats or downbeats. Match the pace to the client: a launch film takes short,
  punchy transitions (10–14 frames); an institutional film is calm (below).
- Institutional clients (Posta "premium" notes): professional, never cartoonish or YouTube-style. No glitch
  effects on numbers, no bouncy pop-ins, whip pans or dutch angles; dark caption plates, not pastel stickers;
  numbers and key elements get time on screen; fewer, softer sound effects; no camera cut inside a sentence;
  sections feel like one connected space; end on an animated logo. Officials (a president, a director
  general) are each shown alone and big, never side by side.
- Every element in a scene has a purpose: a cable connects two visible things the scene is about, nothing
  runs to the sky, the empty floor or through a wall.
- The client's logo is not pasted into every scene (screens, posters, billboards): it is an accent or a
  transition, and the full official lockup, tagline included, closes the film.
- Music is professional and fits the brief: never childish, no chiptune; drops and final hits where planned.
- Titles have designed entrances and exits; text is exactly as supplied, fully inside title-safe on held frames,
  nothing crosses it. Arabic is shaped correctly (arabic-text skill).
- Brand: official assets only, logos never recoloured, stretched or covered; portraits stay unaltered.
- Check these on contact sheets before showing anything.

## 3. The edit is a project file

The FilmCraft project (`sources/edit/<film>.fcproj`) is the single source of truth for timing: every shot, transition,
title and sound effect sits on its timeline at its frame, cut to the beat grid (`work/BEATS.json`). Put
placeholders (test renders, stills, titles in progress) on the timeline from the first day and swap in final
renders as they come, so the user can open the film at any point and move, trim or replace things by hand.
Each shot's frame range lives in its own .blend (scene start/end, markers), not in a script.

- Read times from the project when you need them (the FilmCraft tools list clips with their in/out frames);
  write a short `TIMING.md` table for people, but the project wins when they differ.
- When the length changes (a slower human read added 74 beats to Posta), change it in the project and the
  .blend files: move clips, lengthen holds, re-render what changed.
- If the user changed the project by hand, their timing wins: read it again before you re-render or re-cut.
- Without FilmCraft, the edit is a Blender video-editor file (`sources/edit/<film>.blend`, blender-learning lessons on
  the VSE), never a Python or ffmpeg assembly script.

## 4. Music and sound

- `python3 $S/audio/beats.py sources/media/sound/score.wav --fps 25 --json work/BEATS.json`: tempo refined to 0.01 BPM, where the
  beats attack, downbeats, dB per second, drop candidates on the beat. Generated music is usually exactly on a
  grid (all nine OpenArt candidates were 120.00 BPM): snap cuts to `downbeat_frames`. On the ANEP scores it
  finds every documented drop, final hit and pulse within 33 ms; still listen to the downbeat it picks.
- Edit music on bar boundaries; check seams for clicks; keep a natural tail, fade only the last 1–2 s.
- Effects: note each file's peak offset; a whoosh peaking 0.55 s in starts at cut − 0.55 s. Keep an
  `sources/media/sfx/INDEX.md` (file, length, peak, use).
- Mix in SoundCraft (`sources/sound/<film>.scraft`): music, voice-over and effects on named tracks, the music ducked
  under the voice with volume keyframes, so every level can be changed by hand; bounce `final_mix.wav`.
  Target **-14 LUFS, true peak -1 dBTP**, exactly the picture's length; voice-over alone sits around -16 LUFS,
  about 12 dB over the music. Measure the bounce with `video_report.py --lufs -14` (section 9).
- `python3 $S/audio/mix.py mix.json final_mix.wav` does the same mix and mastering from a JSON list, for when
  SoundCraft is not installed; keep `mix.json` short and readable, since it is then the source.

## 5. Voice-over

- `python3 $S/audio/vo_align.py sources/media/sound/voice.wav --script work/vo/script.txt --lang ar --out work/vo/align.json`: word timings and
  the start/end of every script line, with a match score; every line under 1.0 is marked, so read the words heard but not in the script for each. The Whisper model is cached in
  `$HF_HOME` for every project.
- For harder Arabic reads use `--model /cache/models/faster-whisper-large-v3-turbo` (cached, used for the Posta
  voice-over); `medium` is the quick default.
- With a human read, extend shot holds to fit the voice and keep music hits on their picture moments.
- With TTS: put the style in the request's metadata, not in the text (Gemini TTS: `POST v1beta/interactions`
  with the style in `annotations:[{type:"speech_metadata",style}]`; in the text it gets read aloud); generate
  the whole script as one take, since voices and models differ in pitch between lines; re-transcribe the final
  take to confirm every word. When the API answers 503/429, the local Whisper above still aligns it.
- The voice drives the edit: each scene shows what the voice says at that moment (split a sentence into
  several shots if needed), each title appears with its spoken phrase, and visual events (a reveal, a wall
  breaking) land on their word. Never cut a voice clip before its last sound.

## 6. Blender renders

- Every shot is a saved `sources/scenes/<shot>.blend` (blender-learning: "The .blend is the work"). Change it in
  place with `bl sources/scenes/shot07.blend scripts/edit_shot07.py` ending in `bx.save_scene()`; never rebuild it from a script over the
  user's hand edits. Run your own headless Blender for shots (thread cap `BL_THREADS`, default 4); keep the
  shared MCP server for short jobs. Enable the GPU in every script: `--factory-startup` forgets it.
- Restartable renders: `job start shot07 gpu-run bl $S/render/render_frames.py --blend sources/scenes/shot07.blend --out work/frames/shot07 --spp 16 --noise .08`
  skips frames on disk, writes each frame to a temporary name, then renames it. Re-run it once alone at the
  end (a sweep) to fill frames lost to out-of-memory errors.
- Test first: `--frames 0,40,80,119` (start, middle, end, held) or `--percent 50`. Opening frames often have a
  different camera from the held ones.
- Numbers from Posta (RTX 4070 laptop, 8 GB): per-frame time is mostly scene evaluation, so 16 samples with
  adaptive threshold .08 instead of 32 saved 15 % at 1.2/255 difference. Two workers fill the GPU (≈4–5 s per
  frame overall); three run out of memory; heavy shots need the GPU alone.
- Encode each finished shot for the edit: `bash $S/video/encode.sh 'work/frames/shot07/%04d.png' sources/media/shots/shot07.mp4 --fps 25 --crf 12`
  (an opaque shot needs no alpha; FilmCraft can't show ffmpeg's alpha ProRes, section 7).
- To re-render a shot, move its frame folder out first (to `work/old/<tag>/`). Before assembling,
  compare frame dates with the scene file's date: frames rendered before a scene change are stale.

## 7. Titles and overlays

- Make titles in EffectCraft (`sources/titles/<name>.ecproj`): text layers with keyframed entrances and exits, so the
  wording, timing and position can be changed by hand. Render RGBA frames and place them in the FilmCraft
  edit as a PNG sequence or a VP9 WebM with alpha (see "Alpha in FilmCraft" below). Titles that belong to a 3D shot are
  text objects in its .blend.
- Arabic must be shaped correctly: check EffectCraft's or Blender's result against the arabic-text skill. Only
  when neither shapes it right, use an HTML/CSS page rendered by headless Chromium
  (`node $S/titles/render.js sources/titles/t_main.html work/titles/t_main --samples 8`, start from
  `titles/example.html`; contract: `window.META`, `window.setTime(frame)`, `window.ready`). Keep that page
  short, with the text and times at the top where the user can change them; it is then the title's source.
  Each Chromium render uses about one core: split it into 5–7 workers by frame range and keep the total
  Chromium count low (project-workflow, section 7).
- **Alpha in FilmCraft (0.21):** it shows ffmpeg-made ProRes 4444 with alpha (what `encode.sh --prores`
  writes) as fully invisible, and can't open qtrle or PNG-in-MOV. For overlays in a FilmCraft edit, import the
  RGBA PNG sequence (set the preference `media.indeterminateTimebase` to the real fps first; the default is
  29.97 drop-frame) or a VP9 WebM with alpha (`ffmpeg -framerate 24 -i %04d.png -c:v libvpx-vp9 -pix_fmt yuva420p -b:v 0 -crf 20 t.webm`).
  An alpha MOV the user will open in FilmCraft is exported from FilmCraft itself (`file.exportMedia`, format
  prores, proresProfile 4444, alpha true) and checked over a background with `render_frame`.
  `encode.sh --prores` stays for other editors (Resolve, Premiere).
- `node $S/titles/safe.js sources/titles/t_main.html` checks an HTML title's held frame is inside title-safe; for
  EffectCraft titles check a rendered held frame on the contact sheet.
- Arabic main text, small Latin line under it, years as digits; Arabic reveals run right to left, never split
  below the word. See the arabic-text skill for fonts and checks.

## 8. Assembly and encodes

- Assemble in the FilmCraft project (or Blender's video editor): shot clips and alpha overlays (PNG sequences or WebM) as clips, the
  mix as the sound track. Grade and add grain or a vignette there at the end, once, over everything, as
  adjustable effects. Export the master from the project.
- `bash $S/video/encode.sh out/film_v07_master.mov out/film_v07.mp4 --fps 25`: H.264 High, BT.709 tags,
  +faststart; NVENC on the GPU when it works, x264 otherwise. Wrap whole-film encodes in `gpu-run`. It also
  takes a frame pattern (`'work/frames/shot07/%04d.png' … --audio sources/media/sound/final_mix.wav`) for previews of a single shot.
- `--share` makes the WhatsApp/e-mail copy (1280×720, small). Deliver both.
- Never encode a frame sequence with `-frames:v N` and an audio input in the same ffmpeg command: it cut the
  AAC track short twice (22.5 s of 24; 1.47 s of 3). Encode the picture with `-an`, then mux the sound in a
  second pass (`-c:v copy`, the WAV with `-af apad -t <duration>`), and check with `video_report.py --lufs`.
- Screens with their own pixel sizes (LED walls, side screens) each get a file at exactly their native size,
  reframed for that shape rather than scaled from the 16:9 master.
- The mix belongs in the FilmCraft edit; to put a mix under an already exported picture: `ffmpeg -i picture.mp4 -i mix.wav -map 0:v -map 1:a -c:v copy -c:a aac -b:a 320k out/film_v07.mp4`.

## 9. QA (before anything is shown)

| Check | Command |
|---|---|
| Every frame present, readable, not tiny | `python3 $S/qa/frame_audit.py work/frames --shots shots.json` |
| One look per shot | `python3 $S/qa/contact_sheet.py work/frames/p07 --n 12` (also works on a video) |
| Pops, snaps, frozen stretches | `python3 $S/qa/jump_scan.py out/film_v07.mp4 --cuts 0,144,288` |
| The delivered file | `python3 $S/qa/video_report.py out/film_v07.mp4 --duration 50 --fps 24 --size 1920x1080 --lufs -14` |

Then watch the whole film with sound: text in frame, logos intact, cuts on the beat, voice against picture,
and every fix of this version really present (sample frames around each revision).

## 10. Footage from outside

- Find footage in the user's browser (project-workflow, section 10): Google Videos and Images, and
  web.archive.org for old local sites and ads.
- Archive clips: `yt-dlp -f 'bv*[height<=720]+ba/b[height<=720]' URL` (`yt-dlp -U` if a site changed); keep the
  source URLs in `sources/media/archive/SOURCES.md`; the clips go in `sources/media/archive/`. Pillarbox 4:3 with a blurred fill; add grain to match.
- AI clips (OpenArt and others): approve a keyframe still first, then image-to-video; keep job ids and credits
  in `STATUS.md`; download into `sources/media/clips/` named by shot and version.
- To lock graphics onto moving footage, track (OpenCV KLT/ECC) and measure the drift in px/frame before you
  show it (≤ 0.6 px RMS was the bar).
