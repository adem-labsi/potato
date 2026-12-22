#!/usr/bin/env python3
"""Turn client documents into Markdown text you can read, quote and check against: .docx, .pptx, .pdf, .xlsx.

usage: brief_text.py FILE… [--out DIR] [--images]

Writes <DIR>/<file name>.md (default: next to each file) and prints its path. With --images, also saves the
pictures embedded in .docx/.pptx files to <DIR>/<file name>_media/ so you can look at them (logos, mood boards,
storyboards). Text is kept as written: nothing is translated or reworded.
"""
import argparse
import re
import unicodedata
import shutil
import subprocess
import sys
import zipfile
from pathlib import Path


def docx_md(path):
    import docx

    d = docx.Document(str(path))
    out = []
    for block in d.element.body.iterchildren():
        tag = block.tag.rsplit("}", 1)[-1]
        if tag == "p":
            p = docx.text.paragraph.Paragraph(block, d)
            t = p.text.strip()
            if not t:
                continue
            style = (p.style.name or "").lower() if p.style is not None else ""
            m = re.match(r"heading (\d)", style)
            out.append(("#" * int(m.group(1)) + " " + t) if m else ("- " + t if "list" in style else t))
        elif tag == "tbl":
            out.append(table_md([[c.text.strip() for c in r.cells] for r in docx.table.Table(block, d).rows]))
    return "\n\n".join(out)


def pptx_md(path):
    from pptx import Presentation

    prs = Presentation(str(path))
    out = []
    for i, slide in enumerate(prs.slides, 1):
        out.append(f"## Slide {i}")
        for sh in slide.shapes:
            if sh.has_text_frame and sh.text_frame.text.strip():
                out.append(sh.text_frame.text.strip())
            if getattr(sh, "has_table", False) and sh.has_table:
                out.append(table_md([[c.text.strip() for c in r.cells] for r in sh.table.rows]))
        if slide.has_notes_slide and slide.notes_slide.notes_text_frame.text.strip():
            out.append("> Notes: " + slide.notes_slide.notes_text_frame.text.strip().replace("\n", "\n> "))
    return "\n\n".join(out)


def pdf_md(path):
    if shutil.which("pdftotext"):
        r = subprocess.run(["pdftotext", "-layout", str(path), "-"], capture_output=True, text=True)
        if r.returncode == 0 and r.stdout.strip():
            pages = r.stdout.split("\f")
            return "\n\n".join(f"## Page {i}\n\n```\n{p.rstrip()}\n```" for i, p in enumerate(pages, 1) if p.strip())
    from pypdf import PdfReader

    return "\n\n".join(f"## Page {i}\n\n{(pg.extract_text() or '').strip()}" for i, pg in enumerate(PdfReader(str(path)).pages, 1))


def xlsx_md(path):
    import openpyxl

    wb = openpyxl.load_workbook(str(path), data_only=True, read_only=True)
    out = []
    for ws in wb.worksheets:
        rows = [["" if v is None else str(v) for v in r] for r in ws.iter_rows(values_only=True)]
        rows = [r for r in rows if any(c.strip() for c in r)]
        out.append(f"## Sheet {ws.title}\n\n" + (table_md(rows) if rows else "(empty)"))
    return "\n\n".join(out)


def table_md(rows):
    if not rows:
        return ""
    w = max(len(r) for r in rows)
    rows = [[c.replace("\n", " ").replace("|", "\\|") for c in r] + [""] * (w - len(r)) for r in rows]
    lines = ["| " + " | ".join(rows[0]) + " |", "|" + "---|" * w]
    lines += ["| " + " | ".join(r) + " |" for r in rows[1:]]
    return "\n".join(lines)


# Invisible direction marks and embeddings (PDF text is full of them): they would travel with text copied
# "exactly as supplied" and break shaping checks. Joiners (ZWJ/ZWNJ) carry meaning and are kept.
BIDI = dict.fromkeys(map(ord, "\u200e\u200f\u061c\u202a\u202b\u202c\u202d\u202e\u2066\u2067\u2068\u2069\ufeff"))


def clean(text):
    return unicodedata.normalize("NFC", text.translate(BIDI))


def media(path, dest):
    """Embedded pictures of an Office file (they are plain files inside the zip)."""
    n = 0
    with zipfile.ZipFile(path) as z:
        for name in z.namelist():
            if re.match(r"(word|ppt|xl)/media/", name):
                dest.mkdir(parents=True, exist_ok=True)
                (dest / Path(name).name).write_bytes(z.read(name))
                n += 1
    return n


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("files", nargs="+", type=Path)
    ap.add_argument("--out", type=Path, help="folder for the .md files (default: next to each input)")
    ap.add_argument("--images", action="store_true", help="also extract embedded pictures (.docx, .pptx, .xlsx)")
    a = ap.parse_args()
    conv = {".docx": docx_md, ".pptx": pptx_md, ".pdf": pdf_md, ".xlsx": xlsx_md}
    bad = 0
    for f in a.files:
        fn = conv.get(f.suffix.lower())
        if not fn:
            print(f"skip {f}: only {', '.join(conv)}", file=sys.stderr)
            bad += 1
            continue
        out_dir = a.out or f.parent
        out_dir.mkdir(parents=True, exist_ok=True)
        md = out_dir / (f.name + ".md")
        md.write_text(f"# {f.name}\n\n" + clean(fn(f)) + "\n", encoding="utf-8")
        extra = ""
        if a.images and f.suffix.lower() in (".docx", ".pptx", ".xlsx"):
            n = media(f, out_dir / (f.name + "_media"))
            extra = f" (+{n} pictures in {out_dir / (f.name + '_media')})" if n else ""
        print(f"{md}{extra}")
    sys.exit(1 if bad else 0)


if __name__ == "__main__":
    main()
