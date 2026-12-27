#!/usr/bin/env python3
"""Check that a project's sources folder opens complete on its own, wherever it is copied.

usage:  python3 sources_check.py [sources] [--fix]

Every file a source uses (images, footage, sound, fonts, linked .blends, clips in an edit) must exist and lie
inside the sources folder, reached by a relative path. Checked:
  - .blend files, through headless Blender ($BLENDER_BIN or blender): images, clips, sounds, fonts, libraries,
    caches and video-editor strips;
  - ArtCraft project files that are JSON (FilmCraft .fcproj, EffectCraft .ecproj, SoundCraft .scraft, and any
    other JSON source): every "path"/"file"/"src"/"filepath" value that names a file.
PSD, DOCX, XLSX, PPTX and SVG files carry their content inside and are not checked.

--fix copies every outside file that exists into <sources>/media/<kind>/ and points the source at the copy with
a relative path (.blend through bx.collect_media, JSON files by rewriting the path; the old file is kept in the
project's backups/ first). Files that exist nowhere are listed for you to replace by hand.
Exit code 0 when all is well, 1 when something is missing or outside.
"""
import json
import os
import shutil
import subprocess
import sys
import tempfile
import time

PATH_KEYS = {"path", "file", "filepath", "file_path", "src", "source_path", "media_path"}
JSON_SOURCES = {".fcproj", ".ecproj", ".scraft", ".pcraft", ".deckcraft", ".designcraft", ".figcraft"}
SKIP_DIRS = {"backups", "versions", ".git", "__pycache__"}
KINDS = {
    "images": {".png", ".jpg", ".jpeg", ".webp", ".exr", ".tif", ".tiff", ".bmp", ".tga", ".gif", ".svg", ".psd", ".hdr"},
    "footage": {".mp4", ".mov", ".mkv", ".webm", ".avi", ".m4v", ".mxf"},
    "sound": {".wav", ".mp3", ".flac", ".ogg", ".m4a", ".aac", ".aif", ".aiff"},
    "fonts": {".ttf", ".otf", ".woff", ".woff2"},
}


def kind_of(path):
    ext = os.path.splitext(path)[1].lower()
    return next((k for k, exts in KINDS.items() if ext in exts), "other")


def inside(path, root):
    return (os.path.normpath(path) + os.sep).startswith(root + os.sep)


def backup(path, root):
    project = os.environ.get("AGENT_HUB_PROJECT_DIR") or os.path.dirname(root)
    rel = os.path.relpath(os.path.dirname(path), project)
    dest = os.path.join(project, "backups", rel if not rel.startswith("..") else "")
    os.makedirs(dest, exist_ok=True)
    stem, ext = os.path.splitext(os.path.basename(path))
    shutil.copy2(path, os.path.join(dest, f"{stem}_{time.strftime('%Y%m%d-%H%M%S')}{ext}"))


def copy_in(src, root):
    """The copy of an outside file inside root/media/<kind>/ (made if needed)."""
    dest_dir = os.path.join(root, "media", kind_of(src))
    os.makedirs(dest_dir, exist_ok=True)
    dest = os.path.join(dest_dir, os.path.basename(src))
    if os.path.exists(dest) and os.path.getsize(dest) != os.path.getsize(src):
        stem, ext = os.path.splitext(dest)
        dest = f"{stem}_{abs(hash(src)) % 10000:04d}{ext}"
    if not os.path.exists(dest):
        shutil.copy2(src, dest)
    return dest


# ---------------------------------------------------------------- JSON project files
def json_refs(node, out, trail=()):
    """(json path, value) of every string that names a file."""
    if isinstance(node, dict):
        for k, v in node.items():
            if isinstance(v, str) and k.lower() in PATH_KEYS and os.path.splitext(v)[1] and not v.startswith(("http:", "https:", "data:")):
                out.append((trail + (k,), v))
            else:
                json_refs(v, out, trail + (k,))
    elif isinstance(node, list):
        for i, v in enumerate(node):
            json_refs(v, out, trail + (i,))
    return out


def set_at(node, trail, value):
    for k in trail[:-1]:
        node = node[k]
    node[trail[-1]] = value


def check_json(path, root, fix):
    try:
        with open(path, encoding="utf-8") as f:
            data = json.load(f)
    except (ValueError, UnicodeDecodeError):
        return [], [f"{rel(path, root)}: not JSON, can't be checked here (open it in its app and look for missing media)"]
    here = os.path.dirname(path)
    problems, notes, changed = [], [], False
    for trail, value in json_refs(data, []):
        full = os.path.normpath(value if os.path.isabs(value) else os.path.join(here, value))
        why = "missing" if not os.path.exists(full) else "absolute path" if os.path.isabs(value) else None if inside(full, root) else "outside the sources folder"
        if not why:
            continue
        if fix and why != "missing":
            new = copy_in(full, root)
            set_at(data, trail, os.path.relpath(new, here))
            changed = True
            notes.append(f"{rel(path, root)}: {value} -> {os.path.relpath(new, here)}")
        else:
            problems.append(f"{rel(path, root)}: {why}: {value}")
    if changed:
        backup(path, root)
        tmp = path + ".part"
        with open(tmp, "w", encoding="utf-8") as f:
            json.dump(data, f, ensure_ascii=False, separators=(",", ":"))
        os.replace(tmp, path)
    return problems, notes


# ---------------------------------------------------------------- .blend files
BLEND_SCRIPT = r'''
import bpy, json, os, sys
root, fix, out = sys.argv[-3], sys.argv[-2] == "1", sys.argv[-1]
notes = []
if fix:
    sys.path.insert(0, os.path.join(os.environ.get("BLENDER_LEARNING_HOME", "/opt/agent-hub/skills/blender-learning"), "lib"))
    import bx
    copied, _ = bx.collect_media(root)
    if copied:
        bpy.context.preferences.filepaths.save_version = 0
        bpy.ops.wm.save_as_mainfile(filepath=bpy.data.filepath, relative_remap=True)
    notes = copied
refs = []
for coll, kind in ((bpy.data.images, "image"), (bpy.data.movieclips, "clip"), (bpy.data.sounds, "sound"),
                   (bpy.data.fonts, "font"), (bpy.data.libraries, "linked .blend"), (bpy.data.cache_files, "cache")):
    for d in coll:
        if getattr(d, "packed_file", None) or not d.filepath or d.filepath.startswith("<"):
            continue
        refs.append((kind, d.name, d.filepath, bpy.path.abspath(d.filepath, library=d.library)))
for sc in bpy.data.scenes:
    ed = sc.sequence_editor
    if ed is None:
        continue
    for st in (ed.strips_all if hasattr(ed, "strips_all") else ed.sequences_all):
        if st.type == "MOVIE":
            refs.append(("strip", st.name, st.filepath, bpy.path.abspath(st.filepath)))
        elif st.type == "IMAGE":
            refs.append(("strip", st.name, st.directory, bpy.path.abspath(st.directory)))
json.dump({"refs": refs, "notes": notes}, open(out, "w"))
'''


def check_blend(path, root, fix, script):
    blender = os.environ.get("BLENDER_BIN") or shutil.which("blender")
    if not blender:
        return [], [f"{rel(path, root)}: Blender not found, not checked"]
    with tempfile.NamedTemporaryFile(suffix=".json", delete=False) as t:
        out = t.name
    if fix:
        backup(path, root)
    r = subprocess.run([blender, "-b", path, "--factory-startup", "--python-exit-code", "1", "--python", script, "--", root, "1" if fix else "0", out],
                       capture_output=True, text=True, timeout=600)
    try:
        with open(out) as f:
            got = json.load(f)
    except ValueError:
        return [f"{rel(path, root)}: Blender could not read it: {r.stderr.strip()[-300:]}"], []
    finally:
        os.remove(out)
    problems = []
    for kind, name, raw, full in got["refs"]:
        full = os.path.normpath(full)
        exists = os.path.exists(full) or os.path.isdir(os.path.dirname(full)) and kind == "strip"
        why = "missing" if not exists else "absolute path" if not raw.startswith("//") else None if inside(full, root) else "outside the sources folder"
        if why:
            problems.append(f"{rel(path, root)}: {kind} {name}: {why}: {raw}")
    return problems, [f"{rel(path, root)}: {n}" for n in got["notes"]]


def rel(path, root):
    return os.path.relpath(path, os.path.dirname(root))


def main():
    a = [x for x in sys.argv[1:] if not x.startswith("--")]
    fix = "--fix" in sys.argv
    root = os.path.abspath(a[0] if a else "sources")
    if not os.path.isdir(root):
        sys.exit(f"no sources folder at {root}")
    with tempfile.NamedTemporaryFile("w", suffix=".py", delete=False) as t:
        t.write(BLEND_SCRIPT)
        script = t.name
    problems, notes, n = [], [], 0
    try:
        for d, dirs, files in os.walk(root):
            dirs[:] = [x for x in dirs if x not in SKIP_DIRS]
            for name in sorted(files):
                path, ext = os.path.join(d, name), os.path.splitext(name)[1].lower()
                if ext == ".blend":
                    p, m = check_blend(path, root, fix, script)
                elif ext in JSON_SOURCES or (ext == ".json" and "media" not in d):
                    p, m = check_json(path, root, fix)
                else:
                    continue
                n += 1
                problems += p
                notes += m
    finally:
        os.remove(script)
    for m in notes:
        print("fixed  ", m)
    for p in problems:
        print("PROBLEM", p)
    print(f"{n} source file(s) checked in {root}: " + ("all media inside and found." if not problems else f"{len(problems)} problem(s)" + ("" if fix else "; --fix copies outside files in")))
    sys.exit(1 if problems else 0)


if __name__ == "__main__":
    main()
