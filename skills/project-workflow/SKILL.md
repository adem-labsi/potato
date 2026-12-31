---
name: project-workflow
description: How to run a client project in Agent Hub so it reaches the quality of the best past productions (Posta, ANEP award film) - notes every agent reads (README, AGENTS.md, HANDOFF.md, PLAN.md, STATUS.md), a checklist from the brief, the user's corrections kept as dated rules, versioned changes with backups, test before long runs, detached jobs and the shared GPU, QA before saying done, deliverables, and splitting work between agents. Load it at the start of every project or session and before handing work over.
---

# Project workflow

These rules come from two productions that went well (Posta "SIGNAL", a 4:26 Arabic institutional film in
Blender; the ANEP Excellence Com Award launch film, AI clips plus Blender plus HTML titles) and from what went
wrong first in them. They apply to any project: films, documents, decks, sites, code.

## 1. Start of every session

1. Read `AGENTS.md`, then `HANDOFF.md` (or `PLAN.md`), then any `STATUS.md` in the folders you will touch.
   They say what is finished, what is running and what the user decided. Never redo finished work.
2. `job list` shows long jobs of this project that are still running or have ended (with their exit code).
   `gpu-run --status` shows who is using the GPU.
3. `git status` and `git log --oneline -5`: know what changed since the last notes.
4. If the project has no `AGENTS.md` yet and the work is more than a quick task, create it from
   `templates/AGENTS.md` (and a `CLAUDE.md` containing `@AGENTS.md`) before you start.

## 2. The notes files

| File | What goes in it |
|---|---|
| `README.md` | What the project is, the deliverables (paths), how to rebuild them, the folder map. It must match the version that was shipped: update it with every delivery. |
| `AGENTS.md` | Working rules for every agent: hard rules from the brief and the user, paths, commands, lessons learned (what broke and the fix). Short and current; `CLAUDE.md` is just `@AGENTS.md`. |
| `HANDOFF.md` | Dated log, newest first, times in UTC: what changed and why, the user's words quoted, exact commands to rebuild or resume, what is stale, what is still open. Mark old entries as superseded instead of rewriting them. |
| `PLAN.md` | For productions: hard rules, concept, the table of sections or shots (timing, source, content, text), sound, folder ownership, tools. Corrections are appended as blocks (section 4). |
| `<folder>/STATUS.md` | One per agent or work folder: DONE / RUNNING / NEXT / BLOCKED, credits spent with job ids, which files are old versions. |

Templates for each are in `templates/` next to this file. Write the notes as you go, not at the end: a
session can stop at any time (limits, resets), and the next agent only knows what is written down.

## 2b. Folders: sources, deliverables, scripts

Every project uses the same layout, so the user always knows where to look and can download the sources alone:

```
sources/              what the user opens and edits; download it alone and it opens complete
  scenes/   *.blend           3D, animation, Blender video edits
  edit/     *.fcproj          FilmCraft edits
  titles/   *.ecproj          EffectCraft titles and motion graphics
  sound/    *.scraft          SoundCraft music edits and mixes
  images/   *.psd *.svg       PhotoCraft and VectorCraft
  docs/     *.docx *.xlsx *.pptx, DesignCraft layouts
  media/    every image, texture, footage, sound, font and rendered clip the sources use (by kind)
out/                  deliverables only: versioned exports (film_v07.mp4, poster_v03.png, report_v02.pdf)
scripts/              all code: short bpy edits, analysis, render and export commands
work/                 what can be made again: frames, test renders, contact sheets, caches, old outputs
backups/              earlier copies of the sources (bx.save_scene and sources_check --fix put them here)
README.md AGENTS.md PLAN.md HANDOFF.md   the notes; team/<agent>/STATUS.md for each agent
```

- **The sources folder is self-contained.** Every file a source uses lies inside `sources/` (in `media/`) and
  is reached by a relative path: no links to `out/`, `work/`, uploads, the cache or other projects. A clip the
  edit uses (a rendered shot, a title) is encoded into `sources/media/` (e.g. `media/shots/shot07.mp4`), while
  the raw frames stay in `work/`. Uploaded or downloaded material is copied into `sources/media/` before a
  source uses it.
- `bx.save_scene()` gathers a .blend's outside media into `sources/media/` by itself. Before every delivery,
  and whenever you add media to a FilmCraft, EffectCraft or SoundCraft project, run
  `python3 $AGENT_HUB_SKILLS/project-workflow/scripts/sources_check.py sources`: it lists every missing or outside file;
  `--fix` copies outside files in and relinks them. Deliver only when it says all media is inside and found.
- Deliverables in `out/` are exports only: never something a source points at.
- Code goes in `scripts/`, never next to the sources or deliverables. Notes stay at the top.
- A project that started before this layout: move things into it when you next work on it, fix the links with
  `sources_check.py --fix`, and write the new map in `README.md`.

## 3. Brief first

- Turn every brief into text before you plan: `python3 scripts/brief_text.py <file.docx|pptx|pdf|xlsx>…`
  (also extracts the images of a deck so you can see them). Keep the text in the project.
- Write `brief-checklist.md` from `templates/brief-checklist.md`: every figure, name, date, wording, logo
  and legal mention the brief asks for, then **Conflicts** (brief vs. current work), **Missing** (asked for, not
  in the work) and **Confirm with the client** (unclear or not supplied).
- Check figures and wording against the source document, never from memory. Exact supplied text stays
  exactly as supplied (spelling, diacritics, digits). A supplied script (a voice-over, a speech) is used
  verbatim: weave titles or new lines around it, never rewrite it (ANEP rejected two versions for this).
- Never invent official things the client does not have: no made-up trophy, emblem, mascot or seal standing
  for an award or an institution (ANEP rejected a modelled trophy twice). Use the real logo, name and slogan.
- Don't put facts in the work that the brief doesn't confirm (dates, venues, figures); leave them out and list
  them under **Confirm with the client**.
- Make it local: props, newspapers, vehicles, signs and screens belong to the client's country and era (real
  Algerian titles such as El Khabar or Echorouk, Algérie Poste vans), in the language the brief asks for.
- Ask for the native pixel size of every screen a piece will play on (LED walls, side screens, a cylinder) and
  deliver one file per size at exactly those pixels; don't scale one master to all of them.
- Settle conflicts before the long work (renders, full builds), because every fix afterwards costs a re-run.

## 4. The user's corrections are rules

- Quote the user's words, with the date, at the top of `PLAN.md` or `AGENTS.md`:
  `⚠ CORRECTION (2026-12-21): «I want the ARROWS of the logo to move between clips, not the logo everywhere» → overrides the logo rules above.`
- Turn each rejection into a standing quality rule (the ANEP film's early rejections became: grounded objects
  with contact shadows, motivated cinematic lighting, cuts on the beat, professional music, lively title
  entrances). Re-read these rules before you show the next version.
- Fix the cause, not the symptom, then test, then re-run what depends on it.
- When you send a preview, say exactly which fixes it includes and which it doesn't. Previews go stale as
  soon as a source changes.

## 5. Change safely

- Before you change a source, keep the original in `backups/` (bx.save_scene does it for .blend files;
  otherwise `backups/<path>/<name>_before_<change>.<ext>`).
- The user edits the sources by hand: open them as they are now and keep their changes. Never write a
  source over from a script or an older copy.
- Superseded outputs (frames, renders, exports) move to `work/old/<tag>/` until the new version passes QA;
  delete them only after that, and only with the user's OK for anything large or not in git (ask with
  `agent-hub ask`).
- Version deliverables: `out/<name>_v07.mp4`. Sources keep one working name (`sources/scenes/shot07.blend`);
  their history is in `backups/` and git.
- "The source" of a deliverable means the files that make it again from scratch (.blend, .py, project files,
  assets), not copies of the output. When asked to rebuild lost sources, recover or recreate the generators,
  prove them by rendering and comparing frames and sound with the delivered file, and change nothing creative
  (Posta, 23 Dec: shot-split copies of the MP4 and a redesign were both rejected).
- A folder that is not in git loses every deletion for good. Superseded frames, test renders and drafts may
  go; ask before deleting sources, tools or anything whose scope is unclear, and don't offer again what the
  user chose to keep.
- Scripts, notes, sources and small media go in git. Large media (`work/`, big footage, `out/`) stay out of git
  (list them in `.gitignore`), so say in `README.md` where they are.

## 6. Test before long runs

- Make a small, fast version first: a few frames across the whole move (start, middle, end and held frames,
  not just the first), a 5-second excerpt, one page, one section.
- Measure when you change a setting (time per frame, file size, mean pixel difference) instead of guessing.
  Posta measured 32 vs 16 samples: 1.2/255 mean difference for a 15 % saving, so 16 it was.
- Estimate the full run from the test and tell the user the estimate.

## 7. Long jobs and the shared machine

- Start anything longer than a few minutes with `job start <name> -- <command>`: it survives the end of your
  turn, logs to `.agent-hub/jobs/<name>.log` and records its exit code. Poll with `job list` / `job log`.
  Long foreground commands get killed when a session ends; this lost renders in both productions.
- Make jobs restartable: skip outputs that already exist, write to a temporary name and rename when done,
  retry failures, and run a final sweep that fills gaps. Then a stopped job is simply started again.
- End a chain with the assembly step, so the deliverable is rebuilt automatically when the job finishes.
- The GPU (an 8 GB RTX 4070 laptop GPU) and the CPU are shared by every project: wrap GPU-heavy work in
  `gpu-run`, keep one heavy GPU job at a time, cap Blender threads (`BL_THREADS`, `bl` defaults to 4, because
  two unbounded Blender workers held the CPU at 97–100 °C).
- Never stop, suspend or renice a process that isn't yours: check `ps -o pid,args` for your project's path
  first. Keep the shared Blender MCP server for short jobs.
- Never block the chat on a long wait (`sleep`, `job wait`, `agent-hub wait` with a long timeout): the user
  sees nothing happen and has interrupted it in both productions ("optimize your flow to work faster"). Start
  the job, keep working on something else, and let the hub's notice or a background Bash wait tell you when
  it ends. Report progress instead of sleeping.
- Everything render-related runs on the GPU, never the CPU: Cycles with OptiX/CUDA (CPU device off), image
  compositing with CuPy rather than numpy/cv2, encodes with NVENC. Check `nvidia-smi` while a render runs,
  and say it in every brief to a subagent.
- Single-threaded renderers (headless Chromium frames, Pillow loops) use about one core each: split them into
  5–7 workers by frame range instead of one long serial run. The sandbox allows 2048 processes
  (`/sys/fs/cgroup/pids.max`) and each Chromium takes about 100, so keep at most ~10 Chromium processes across
  all jobs; past that, launches fail with `pthread_create: Resource temporarily unavailable` or `socket hang up`.
- After a fix, render only what changed (the shots or frames it touches) and reuse the unchanged parts.

## 8. QA before you say done

- Look at the real output yourself: open the frames or pages, make contact sheets, probe the final file
  (duration, frame count, fps, resolution, audio length, loudness), and compare it with the brief checklist.
- Check for stale outputs: compare output dates with the sources they come from before you assemble.
- Say what you checked and how, with numbers, and what you could not check.
- Then deliver: the final file paths, a small copy for sharing when it is a video (720p for WhatsApp), what
  changed, what is open. Update `README.md` and `HANDOFF.md`, and commit the scripts and notes.

## 9. Working as a team

The lead splits the request and gives each agent a part that suits it:

| Agent | Good at | Give it |
|---|---|---|
| Lead (Claude) | Integration, rendering, assembly, judgement | The plan, the final build, review of every part |
| deepseek (OpenCode) | Code and geometry analysis from source, without running Blender | Patched copies of scripts plus `CHANGES.md`, checked with `python3 -m py_compile`; camera and clearance calculations |
| freebuff | Read-only QA | Contact sheets, frame audits, difference scans, a QA report |

- Brief each member with the exact files, the hard rules, the budget (credits, GPU: "one heavy GPU job at a
  time, through gpu-run") and where to write: its own folder (`team/<agent>/` or `<part>/`) with a `STATUS.md`.
- Members never overwrite the lead's working files; the lead reviews and integrates, and says who did what.
- When an agent stops (limits, user stop), the lead finishes its part from its folder and STATUS.
- When the user wants speed ("run as many agents as you want", "work as fast as possible"), split the request
  at once, one subagent or fork per shot or topic, with a shared brief in `team/<version>/BRIEF.md`, and overlap
  the work (encode finished shots while the GPU renders the rest). Speed never lowers quality or the agreed
  render settings.
- Decide sensible defaults yourself and keep working until the result is really good; the user reviews the
  result, not the process. Ask (with `agent-hub ask`) only before deleting something unclear, or when a fact
  only the client has is missing, and keep working on the rest meanwhile.

## 10. Online services, credits and research

- Check prices before generating (OpenArt, Magnific) and keep a running total with job ids in `STATUS.md`.
- Download everything generated into the project right away, named by shot or section and version.
- For video generation: approve keyframe stills first, then animate them. OpenArt generations go to the
  "Personal Project" unless the user names another.
- Research and footage hunting happen in the user's own browser through the `browser` MCP (Zen, also Brave):
  open your own tab, search with Google (web, Images, Videos) and dig old material out of web.archive.org.
  Don't search with WebSearch or `yt-dlp ytsearch`; once a URL is found, downloading it with `yt-dlp` is fine.
  Stay read-only there (no sign-ins, posts or setting changes) and tell every subagent that searches the same.
  Gemini Pro is open in Zen when a second opinion or a TTS voice is needed.

## 11. Resuming after a limit or a reset

`HANDOFF.md` ends with a "Where it stopped" section: the running jobs (`job list`), the last good output, and
the exact next commands. The next agent reads it, checks the jobs, and carries on without asking again for
what the user already decided.
