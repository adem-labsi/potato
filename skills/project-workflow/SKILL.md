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

## 3. Brief first

- Turn every brief into text before you plan: `python3 scripts/brief_text.py <file.docx|pptx|pdf|xlsx>…`
  (also extracts the images of a deck so you can see them). Keep the text in the project.
- Write `brief-checklist.md` from `templates/brief-checklist.md`: every figure, name, date, wording, logo
  and legal mention the brief asks for, then **Conflicts** (brief vs. current work), **Missing** (asked for, not
  in the work) and **Confirm with the client** (unclear or not supplied).
- Check figures and wording against the source document, never from memory. Exact supplied text stays
  exactly as supplied (spelling, diacritics, digits).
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

- Before you change a working file, keep the original: `team/orig/<name>_before_<change>.<ext>`.
- Superseded outputs (frames, renders, exports) move to `team/old_frames/<tag>/` or an `old/` folder until
  the new version passes QA; delete them only after that, and only with the user's OK for anything large or
  not in git (ask with `agent-hub ask`).
- Version deliverables and the scripts that make them: `out/<name>_v07.mp4`, `edit/plan_v07.py`,
  `render_v07.sh`. Never edit generated files by hand; change the generator and run it again.
- Scripts, notes and small assets go in git. Large media (frames, footage, renders) stay out of git (list
  their folders in `.gitignore`), so say in `README.md` where they are.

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

## 10. Online services and credits

- Check prices before generating (OpenArt, Magnific) and keep a running total with job ids in `STATUS.md`.
- Download everything generated into the project right away, named by shot or section and version.
- For video generation: approve keyframe stills first, then animate them.

## 11. Resuming after a limit or a reset

`HANDOFF.md` ends with a "Where it stopped" section: the running jobs (`job list`), the last good output, and
the exact next commands. The next agent reads it, checks the jobs, and carries on without asking again for
what the user already decided.
