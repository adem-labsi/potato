#!/usr/bin/env python3
"""Will this font draw this text? Lists the characters a font lacks (they would show as boxes, "tofu").

usage:
  font_check.py "TEXT" [--font NAME_OR_PATH …]      check the text against fonts (default: the Arabic fonts installed)
  font_check.py --file titles.txt --font Alexandria   check every line of a file
  font_check.py --list                               the installed fonts that support Arabic

Checks the base characters against each font's character map (shaping then picks the joined forms from the
font's own tables). Exit code 1 when a requested font lacks a character. Run it on the exact strings of the
project before designing with a font; the ANEP badge shipped with boxes because nobody did.
"""
import argparse
import subprocess
import sys
import unicodedata
from pathlib import Path

from fontTools.ttLib import TTFont

sys.path.insert(0, str(Path(__file__).resolve().parent))
from fonts import font_file  # noqa: E402

IGNORE = {" ", "\n", "\t", "‌", "‍", "‎", "‏", "⁦", "⁧", "⁨", "⁩"}


def arabic_fonts():
    out = subprocess.run(["fc-list", ":lang=ar", "family", "file"], capture_output=True, text=True).stdout
    fams = {}
    for line in out.splitlines():
        if ":" in line:
            f, fam = line.split(":", 1)
            fams.setdefault(fam.strip().split(",")[0], f.strip())
    return dict(sorted(fams.items()))


def cmap(path):
    t = TTFont(path, fontNumber=0, lazy=True)
    return set(t.getBestCmap() or {})


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("text", nargs="?")
    ap.add_argument("--file", type=Path)
    ap.add_argument("--font", action="append", help="family name or .ttf path; repeat for several")
    ap.add_argument("--list", action="store_true")
    a = ap.parse_args()
    if a.list:
        for fam, f in arabic_fonts().items():
            print(f"{fam:28} {f}")
        return
    text = a.file.read_text(encoding="utf-8") if a.file else (a.text or "")
    if not text.strip():
        ap.error("give TEXT or --file")
    # format characters (direction marks, joiners) are not drawn, so a font needs no glyph for them
    chars = sorted({c for c in text if c not in IGNORE and unicodedata.category(c) != "Cf"})
    fonts = {f: font_file(f) for f in a.font} if a.font else arabic_fonts()
    bad = 0
    for name, path in fonts.items():
        missing = [c for c in chars if ord(c) not in cmap(path)]
        if missing:
            bad += 1
            shown = ", ".join(f"{c} U+{ord(c):04X} {unicodedata.name(c, '?').title()}" for c in missing[:8])
            print(f"✗ {name}: lacks {len(missing)} — {shown}{' …' if len(missing) > 8 else ''}")
        else:
            print(f"✓ {name}: every character ({len(chars)})")
    sys.exit(1 if bad and a.font else 0)


if __name__ == "__main__":
    main()
