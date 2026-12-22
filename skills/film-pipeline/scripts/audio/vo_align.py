#!/usr/bin/env python3
"""Transcribe a voice-over with word timings, and find where each line of the script is spoken.

usage: vo_align.py VOICE.wav [--script script.txt] [--lang ar] [--model medium] [--out vo.json] [--device cpu]

Uses faster-whisper (model cached in $HF_HOME, shared by every project: the first run downloads it once).
--script: one sentence per line, in the order read; each line gets its start and end time (up to where the
next line starts, so the times can be used as cut points) and a match score (1.0 = every word heard as
written; one wrong word in a 7-word line still scores about 0.86, so every line under 1.0 is marked "check" and
under 0.8 "listen"; "extra" lists the words heard that aren't in the script). Arabic is compared without diacritics, tatweel or alef/ya/ta-marbuta variants, so the score measures
the words, not the spelling.
Prints a table and writes everything (words, lines) as JSON. Use it to cut shots to a human read, to place a
TTS take, and afterwards to check that every line was said.
"""
import argparse
import difflib
import json
import re
import subprocess
import sys

import numpy as np

AR_DIAC = re.compile(r"[ؐ-ًؚ-ٰٟۖ-ۭـ]")


def norm(w):
    w = AR_DIAC.sub("", w.lower())
    w = re.sub("[إأآٱ]", "ا", w).replace("ى", "ي").replace("ة", "ه").replace("ؤ", "و").replace("ئ", "ي")
    return re.sub(r"[^\w]", "", w)


def load16k(path):
    """Decode with ffmpeg into 16 kHz mono float32 (avoids PyAV file-input problems seen before)."""
    raw = subprocess.run(["ffmpeg", "-v", "error", "-i", path, "-ac", "1", "-ar", "16000", "-f", "f32le", "-"],
                         capture_output=True, check=True).stdout
    return np.frombuffer(raw, np.float32)


def transcribe(path, model, lang, device):
    from faster_whisper import WhisperModel

    m = WhisperModel(model, device=device, compute_type="int8" if device == "cpu" else "float16")
    segs, info = m.transcribe(load16k(path), language=lang, word_timestamps=True, vad_filter=True, beam_size=5)
    words = []
    for s in segs:
        for w in s.words or []:
            words.append({"word": w.word.strip(), "start": round(w.start, 3), "end": round(w.end, 3), "p": round(w.probability, 3)})
    return words, info.language


def align(lines, words):
    toks = [norm(w["word"]) for w in words]
    pos, out = 0, []
    for line in lines:
        want = [norm(t) for t in line.split() if norm(t)]
        if not want:
            continue
        best = (0.0, pos, pos)
        n = len(want)
        for i in range(pos, min(len(toks), pos + 40 + 3 * n)):
            for L in range(max(1, n // 2), n * 3 // 2 + 2):
                if i + L > len(toks):
                    break
                r = difflib.SequenceMatcher(None, want, toks[i:i + L], autojunk=False).ratio()
                if r > best[0]:
                    best = (r, i, i + L)
        r, i, j = best
        out.append({"line": line, "score": round(r, 2), "_i": i, "_j": j} if j > i else {"line": line, "score": 0.0})
        if j > i:
            pos = j
    # each line runs until the next one starts: words heard in between belong to it (a take that differs from
    # the script, an ad-lib); they are listed as "extra"
    found = [o for o in out if "_i" in o]
    for k, o in enumerate(found):
        end = found[k + 1]["_i"] if k + 1 < len(found) else len(words)
        o.update(start=words[o["_i"]]["start"], end=words[end - 1]["end"],
                 heard=" ".join(w["word"] for w in words[o["_i"]:end]),
                 extra=" ".join(w["word"] for w in words[o["_j"]:end]))
    for o in out:
        o.setdefault("start", None), o.setdefault("end", None), o.setdefault("heard", ""), o.setdefault("extra", "")
        o.pop("_i", None), o.pop("_j", None)
    return out


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("voice")
    ap.add_argument("--script", help="text file: one sentence per line, in reading order")
    ap.add_argument("--lang", help="language code (ar, fr, en…); detected when omitted")
    ap.add_argument("--model", default="medium", help="Whisper model (default medium; large-v3 is slower and better)")
    ap.add_argument("--device", default="cpu", help="cpu (int8, the tested path, about half real time) or cuda "
                    "(needs cuBLAS 12 and cuDNN 9: see the toolbox skill)")
    ap.add_argument("--out", help="JSON file for the words and the aligned lines")
    a = ap.parse_args()
    words, lang = transcribe(a.voice, a.model, a.lang, a.device)
    res = {"voice": a.voice, "language": lang, "words": words}
    print(f"{a.voice}: {len(words)} words, language {lang}, {words[-1]['end'] if words else 0:.2f} s of speech")
    if a.script:
        lines = [l.strip() for l in open(a.script, encoding="utf-8") if l.strip()]
        res["lines"] = align(lines, words)
        for k, r in enumerate(res["lines"], 1):
            t = "   —  " if r["start"] is None else f"{r['start']:7.2f}–{r['end']:.2f}"
            flag = "" if r["score"] >= 0.999 else "  <- check" if r["score"] >= 0.8 else "  <- listen"
            print(f"{k:3d} {t}  {r['score']:.2f}  {r['line'][:70]}{flag}")
            if r["extra"]:
                print(f"              heard but not in the script: {r['extra']}")
    else:
        print(" ".join(w["word"] for w in words))
    if a.out:
        with open(a.out, "w", encoding="utf-8") as f:
            json.dump(res, f, ensure_ascii=False, indent=1)
        print(f"-> {a.out}")
    sys.exit(0)


if __name__ == "__main__":
    main()
