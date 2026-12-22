---
name: film-pipeline
description: End-to-end method and tested scripts for motion films, launch films and video edits made by agents (Blender, AI clips, archive footage, HTML titles) - plan and beat grid, timeline as code, music beat analysis, voice-over alignment (Whisper), restartable GPU renders, kinetic titles rendered in headless Chromium (correct Arabic), mix to -14 LUFS, NVENC encodes, and frame/film QA. Use for any video deliverable, alongside project-workflow, blender-learning and arabic-text.
---

# Film pipeline

Distilled from two finished films: Posta "SIGNAL" (48 Blender shots, 4:26, Arabic voice-over, 25 fps) and the
ANEP Excellence Com Award launch film (AI clips, archive footage, Blender logo passes, Arabic kinetic titles,
24 fps). Scripts are in `scripts/` next to this file (`$S` below = `/opt/agent-hub/skills/film-pipeline/scripts`).
Follow the project-workflow skill for notes, versions, jobs and QA; this skill is the video-specific part.

## 1. The order of work

1. **Brief → PLAN.md**: hard rules (length, size, fps, languages, brand, what must and must not appear), the
   idea, a shot table with times, the music direction and the voice-over table (project-workflow templates).
2. **Sound first**: choose or generate the music, analyse its grid (`beats.py`), place the voice-over. The
   picture is cut to the sound, not the other way round.
3. **Timeline as code** (section 3): one file every other step reads.
4. **Look development on stills**: one approved still per shot before animating anything.
5. **Test renders** across each move, then **final renders** as restartable jobs on the GPU.
6. **Titles** as RGBA sequences, **assembly**, **mix**, **encode**, **QA**, deliver master + share copy.

## 2. Quality bar (from what the clients rejected)

- Photoreal or deliberately stylised, never "PS1": no low-poly primitives, no flat untextured materials.
- Every object is grounded: contact shadows, correct perspective, nothing floating. Motivated, cinematic
  light (practicals, haze, rim light), shallow depth of field, real lens character.
- Cuts and title hits land on beats or downbeats; transitions are short (10–14 frames) and punchy.
- Music is professional and fits the brief: never childish, no chiptune; drops and final hits where planned.
- Titles have designed entrances and exits; text is exactly as supplied, fully inside title-safe on held frames,
  nothing crosses it. Arabic is shaped correctly (arabic-text skill).
- Brand: official assets only, logos never recoloured, stretched or covered; portraits stay unaltered.
- Check these on contact sheets before showing anything.

## 3. Timeline as code

Keep one module (e.g. `edit/timeline.py`) as the single source of truth: fps, beat length, and every shot,
transition, title and sound effect in frames. Renders, title timing, the music edit, voice-over placement and
the mix all read it. When the length changes (a slower human read added 74 beats to Posta), keep the old
lengths (`BEATS0`) and remap old→new times for everything written in absolute times (music edit points, flash
drops). Generated plans (`plan_v12.py` → `TIMING_v12.json`) are versioned and never edited by hand.

## 4. Music and sound

- `python3 $S/audio/beats.py score.wav --fps 25 --json music/BEATS.json`: tempo refined to 0.01 BPM, where the
  beats attack, downbeats, dB per second, drop candidates on the beat. Generated music is usually exactly on a
  grid (all nine OpenArt candidates were 120.00 BPM): snap cuts to `downbeat_frames`. On the ANEP scores it
  finds every documented drop, final hit and pulse within 33 ms; still listen to the downbeat it picks.
- Edit music on bar boundaries; check seams for clicks; keep a natural tail, fade only the last 1–2 s.
- Effects: note each file's peak offset; a whoosh peaking 0.55 s in starts at cut − 0.55 s. Keep an
  `sfx/INDEX.md` (file, length, peak, use).
- `python3 $S/audio/mix.py mix.json final_mix.wav`: music ducked under the voice, effects placed, two-pass
  mastering to **-14 LUFS, true peak -1 dBTP**, measured again and failing loudly if it misses, exactly the
  picture's length. Voice-over alone sits around -16
  LUFS before mixing, about 12 dB over the music.

## 5. Voice-over

- `python3 $S/audio/vo_align.py voice.wav --script vo/script.txt --lang ar --out vo/align.json`: word timings and
  the start/end of every script line, with a match score; every line under 1.0 is marked, so read the words heard but not in the script for each. The Whisper model is cached in
  `$HF_HOME` for every project.
- For harder Arabic reads use `--model /cache/models/faster-whisper-large-v3-turbo` (cached, used for the Posta
  voice-over); `medium` is the quick default.
- With a human read, extend shot holds to fit the voice and keep music hits on their picture moments.
- With TTS: put the style in the request's metadata, not in the text; don't mix voices/models between lines
  (they differ in pitch); re-transcribe the final take to confirm every word.

## 6. Blender renders

- Run your own headless Blender for shots (`bl script.py args…`, thread cap `BL_THREADS`, default 4); keep the
  shared MCP server for short jobs. Enable the GPU in every script: `--factory-startup` forgets it.
- Restartable renders: `job start shot07 gpu-run bl $S/render/render_frames.py --blend scenes/shot07.blend --out frames/shot07 --spp 16 --noise .08`
  skips frames on disk, writes each frame to a temporary name, then renames it. Re-run it once alone at the
  end (a sweep) to fill frames lost to out-of-memory errors.
- Test first: `--frames 0,40,80,119` (start, middle, end, held) or `--percent 50`. Opening frames often have a
  different camera from the held ones.
- Numbers from Posta (RTX 4070 laptop, 8 GB): per-frame time is mostly scene evaluation, so 16 samples with
  adaptive threshold .08 instead of 32 saved 15 % at 1.2/255 difference. Two workers fill the GPU (≈4–5 s per
  frame overall); three run out of memory; heavy shots need the GPU alone.
- To re-render a shot, move its frame folder out first (to `team/old_frames/<tag>/`). Before assembling,
  compare frame dates with the scene file's date: frames rendered before a scene change are stale.

## 7. Titles and overlays

- Kinetic titles are HTML/CSS pages rendered by headless Chromium, frame by frame, with real motion blur:
  `node $S/titles/render.js titles/t_main.html titles/render/t_main --samples 8` → RGBA PNGs, then
  `bash $S/video/encode.sh 'titles/render/t_main/t_main_%04d.png' titles/mov/t_main.mov --prores --fps 24`.
  Start from `titles/example.html` (contract: `window.META`, `window.setTime(frame)`, `window.ready`).
- `node $S/titles/safe.js titles/t_main.html` checks the held frame is inside title-safe.
- Arabic main text, small Latin line under it, years as digits; Arabic reveals run right to left, never split
  below the word. See the arabic-text skill for fonts and checks.

## 8. Assembly and encodes

- Assemble from frames and ProRes overlays (Python + ffmpeg, or Blender's VSE). Grade and add grain or a
  vignette at the end, once, over everything.
- `bash $S/video/encode.sh 'frames/%04d.png' out/film_v07.mp4 --fps 25 --audio final_mix.wav`: H.264 High,
  BT.709 tags, +faststart; NVENC on the GPU when it works, x264 otherwise. Wrap whole-film encodes in `gpu-run`.
- `--share` makes the WhatsApp/e-mail copy (1280×720, small). Deliver both.
- Mux a finished picture with a mix: `ffmpeg -i picture.mp4 -i mix.wav -map 0:v -map 1:a -c:v copy -c:a aac -b:a 320k out.mp4`.

## 9. QA (before anything is shown)

| Check | Command |
|---|---|
| Every frame present, readable, not tiny | `python3 $S/qa/frame_audit.py frames --shots shots.json` |
| One look per shot | `python3 $S/qa/contact_sheet.py frames/p07 --n 12` (also works on a video) |
| Pops, snaps, frozen stretches | `python3 $S/qa/jump_scan.py out/film_v07.mp4 --cuts 0,144,288` |
| The delivered file | `python3 $S/qa/video_report.py out/film_v07.mp4 --duration 50 --fps 24 --size 1920x1080 --lufs -14` |

Then watch the whole film with sound: text in frame, logos intact, cuts on the beat, voice against picture,
and every fix of this version really present (sample frames around each revision).

## 10. Footage from outside

- Archive clips: `yt-dlp -f 'bv*[height<=720]+ba/b[height<=720]' URL` (`yt-dlp -U` if a site changed); keep the
  source URLs in `src/archive/SOURCES.md`. Pillarbox 4:3 with a blurred fill; add grain to match.
- AI clips (OpenArt and others): approve a keyframe still first, then image-to-video; keep job ids and credits
  in `STATUS.md`; download into `clips/` named by shot and version.
- To lock graphics onto moving footage, track (OpenCV KLT/ECC) and measure the drift in px/frame before you
  show it (≤ 0.6 px RMS was the bar).
