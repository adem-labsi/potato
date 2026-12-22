---
name: arabic-text
description: Correct Arabic (and mixed Arabic/Latin) text in video, 3D, images and documents - which route shapes it right (HTML in Chromium for titles, Pillow+Raqm for PNGs, traced outlines for Blender; never Blender's own text), the Arabic fonts installed, glyph-coverage checks against tofu boxes, and the rules from the Posta and ANEP films (exact supplied wording, right-to-left reveals, no letter-spacing). Use whenever a deliverable shows Arabic text.
---

# Arabic text

Arabic letters change shape with their neighbours and run right to left; many tools get this wrong without
an error. Both films lost time here: Blender drew Arabic as separate letters or boxes, Pillow had no Raqm, a
badge shipped with tofu boxes. In this hub the image has what's needed; pick the route by where the text goes.
Scripts: `/opt/agent-hub/skills/arabic-text/scripts` (`$A` below).

## 1. Which route

| Text goes… | Route | Why |
|---|---|---|
| In animated titles and lower thirds | HTML/CSS rendered by headless Chromium (film-pipeline `titles/render.js`) | HarfBuzz shaping, ligatures, diacritics, bidi, CSS animation, real motion blur |
| On a texture, poster, image plane, thumbnail | `python3 $A/shape_png.py "النص" out.png --font 'Alexandria:weight=800' --size 140` | Pillow + Raqm + FriBidi, transparent PNG |
| As 3D or flat geometry in Blender | `python3 $A/text_outline.py "النص" text/t.json --font 'Tajawal:style=Black'`, then `blender_outline.text_object()` in the scene | Traced outlines of correctly shaped text; holes and dots kept |
| In documents (docx, pptx, PDF via HTML) | Set the paragraph direction to RTL and an Arabic font; check the export visually | Office/browsers shape it; the direction must still be set |
| In Blender's text object (`bpy.ops.object.text_add`) | **Never** for Arabic | No shaping: unjoined letters or boxes |

## 2. Fonts installed

`python3 $A/font_check.py --list` lists every installed font that covers Arabic. Bundled for the agents (OFL):

| Family | Character | Good for |
|---|---|---|
| Alexandria (variable 100–900) | Modern geometric, pairs with Montserrat | Kinetic titles (ANEP film) |
| Tajawal (Bold, Black) | Clean, sturdy | Captions, plates, institutional text (Posta film) |
| Reem Kufi (variable) | Geometric Kufi | Display, logos-like headings |
| Lalezar | Heavy, poster | Period posters, newspaper display |
| Aref Ruqaa (Bold) | Calligraphic Ruqaa | Handwritten, traditional |
| Amiri | Classical Naskh | Press, book, formal text |
| Noto Sans / Naskh / Kufi Arabic | Neutral, complete | Body text, fallback |

Latin partners: Montserrat, Outfit, Sora (variable), Inter and the Tenex kit fonts. Name fonts the way
fontconfig does: `'Tajawal:style=Black'`, or `'Alexandria:weight=800'` for a variable weight.

## 3. Rules

- **Exactly as supplied.** Copy the text from the client's document (`brief_text.py` in project-workflow),
  never retype it. Keep their diacritics (shadda in تميّز, tanwin in ابتكارًا), hamza forms, ة vs ه, ي vs ى,
  and their digits (Western 0–9 or Eastern ٠–٩: follow the brief; Algerian material uses Western digits).
- **Check coverage before designing**: `python3 $A/font_check.py --file titles.txt --font 'Alexandria'` must
  print ✓ for every font you use. A missing character renders as a box.
- **Never letter-space Arabic** and never split it below the word: it breaks the joins. Animate whole words,
  revealed right to left (right-most word first), sliding leftwards; wipes and light sweeps also run right to
  left.
- **Mixed text** (Arabic with a Latin brand like Barki@tic, or numbers): in HTML wrap runs in
  `<span dir="ltr">` / `unicode-bidi: isolate`; in Pillow keep the Latin run on its own line or check the
  rendered order. Put the Arabic line large and the Latin line small under it when both are shown.
- **Hyphenated numbers inside Arabic flip**: in an Arabic sentence, decree 26-07 *displays* as «07-26» unless
  it is isolated (tested in Pillow; browsers apply the same Unicode bidi rules). Wrap it: `<span dir="ltr">26-07</span>`
  in HTML, or put it between U+2066 and U+2069 (LRI … PDI) in plain text and Pillow. Decree and law numbers
  (Posta's 26-07 and 18-07) are exactly this case. Dates with slashes (24/12/2026) stay in order. Read every
  number on the rendered pixels.
- **Layout**: right-aligned blocks (lower right is natural for Arabic); title-safe margins; nothing crosses
  the text on held frames; the whole line fully in frame.
- **Leave room under Arabic lines**: the dots under ي, ب, ج and the kasra sit well below the baseline. With
  tight line spacing they touch the next line's ascenders and read as marks on the wrong word (in a test, the
  dots of «في» landed on the «ll» of "Excellence" below). Keep about 0.3 em clear between an Arabic line's ink
  and the next line; `shape_png.py` spaces lines by their real ink for this reason.
- **Verify on the pixels**: crop held frames at 200 % and compare letter by letter with the source (dots of ي,
  ة, joins, لا ligature, diacritics). Read numbers and names twice.

## 4. Blender outlines in detail

`text_outline.py` shapes with Raqm, rasterises at 2×, traces with OpenCV, smooths and simplifies; the JSON is
centred, y up, cap height ≈ 0.7. In Blender:

```python
import sys; sys.path.insert(0, "/opt/agent-hub/skills/arabic-text/scripts")
from blender_outline import text_object
ob = text_object("text/t.json", name="Title", size=1.0, extrude=0.03, bevel=0.004, material=mat)
```

For many strings, write a todo list `[[key, text, font], …]` and run `text_outline.py --todo todo.json --out-dir text/`
(the Posta scene kit stopped a render with `TEXT NEEDED` and wrote such a list; keys were `md5(text|font)[:12]`).
`--glitch SEED` makes a glitched variant for layered cyan/red ghost copies.
