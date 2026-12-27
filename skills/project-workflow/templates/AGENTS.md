# {{name}}: notes for every agent

{{description}}

Read this file first, then `HANDOFF.md` (state and history) and `README.md` (overview). Keep all three
current: a session can end at any time, and the next agent knows only what is written here. The
project-workflow skill explains the method; this file holds what is specific to this project.

## State
- Nothing delivered yet. (Replace this with the current state: what is finished, where, and what is open.)

## Rules from the brief and the user
- (Every hard rule, with its source. Quote corrections with their date:
  `⚠ CORRECTION (YYYY-MM-DD): «the user's words» → what it overrides`.)

## Paths and commands
- Folders (project-workflow skill, "Folders"): `sources/` = the files the user opens and edits (.blend, .fcproj,
  .ecproj, .scraft, .psd, .svg, .docx…) plus `sources/media/` with every file they use, by relative path, so the
  folder opens complete after a download; `out/` = versioned deliverables only (`<name>_v01.<ext>`);
  `scripts/` = all code; `work/` = frames, tests and anything that can be made again; `backups/` = earlier
  copies of sources. Check with `python3 $AGENT_HUB_SKILLS/project-workflow/scripts/sources_check.py sources`
  before each delivery.
- Long commands: `job start <name> -- <command>`, then `job list` / `job log <name>`. The hub tells you in the chat when a job ends; `job list` says whether one still runs, the end of a log doesn't.
- GPU-heavy work: `gpu-run <command>` (one heavy GPU job at a time across all projects).

## Lessons learned
- (What broke, why, and the fix, so nobody pays for it twice.)

## Team
- Each agent writes only in its own folder (`team/<agent>/` or the part it owns) and keeps a `STATUS.md` there.
