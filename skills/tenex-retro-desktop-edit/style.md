# Retro desktop


| role | value | use |
|---|---|---|
| Ink | #121114 | desktop, outlines, type, shadows |
| Paper | #FAF8F0 | windows, menu bar, icon bodies |
| Yellow | #FFE500 | the one accent: whatever is selected or being talked about right now |
| Desktop dots | #4A4A4E | sparse dot pattern on the black desktop |

One yellow idea per beat: a selected icon stays yellow as state, and the product's cursor plus whatever it marks counts as one idea. There is no fourth colour. Never add grey fills, gradients, glows or soft shadows: shade with dot patterns.

**Everything sits on a 3-pixel grid.** The interface is drawn on a 640×360 screen and scaled 3× with hard pixels, so one interface pixel is a 3×3 block at 1080p. That grid is most of the look. Draw only through `retro.py` and it stays true.

**Type: three roles, never a fourth font.** All regular weight.
- **System** (Pixelify Sans): menus, window titles, icon labels at 16; headline words at 32.
- **Tag** (Silkscreen, caps): cursor name tags and small labels, 16.
- **Typed** (VT323): lines that type on, captions under pictures, counters, at **20 or 40**.
- Use only those sizes. Each font has its own pixel grid: 16 for the first two, 20 for VT323. Off its grid a font misspells words (VT323 at 16 turns "normally" into "nornally" and fills in every w). The smallest size is 48 px at 1080p, readable on a phone. The bold weight of Pixelify closes up C, G and e, so it isn't used. Emphasis comes from size or the yellow highlight, never weight.

**Materials.**
- Windows: paper, 1-pixel ink outline, 2-pixel hard ink shadow, 20-pixel title bar. Only the front window has stripes and a close box. Every other window loses them, including the footage window whenever anything else is open (`active=`).
- Icons: 16×16 maps in `retro.ICONS`, shown at 2×, with a label in a box underneath. Selected means yellow.
- Pictures inside windows are dithered to one bit with `dither()`. This is where the dotted, old-computer texture lives, and it applies to inserts only.
- Screens inside screens use `mini_window()` and bars instead of text: tiny text is unreadable, so don't try.

## Motion grammar

The machine is old, so nothing eases, fades, blurs or slides. Things appear, step, or type.

| move | rhythm | recipe (kit function) |
|---|---|---|
| open a window | 5 drawings, on twos | outline steps from the icon to the window's box (`zoom_rect`), then the window is simply there. Start the outline 5 drawings before the word so the window lands on it |
| picture draws in | 4 drawings | top to bottom in bands (`reveal`) |
| close a window | instant | it is gone on the word; no animation |
| cursor travel | on twos, ease-out | `follow(t, start, moves)`; it arrives just before the word and clicks on it |
| click | on the word | the target turns yellow, or a button inverts for 3 drawings |
| typed line | on twos | `typed(text, t, t0, cps)` with a block caret |
| progress bar | whole chunks | `progress(box, frac)` across the span of the phrase |
| stress a word | instant | yellow selection highlight behind it (`highlight`) |
| footage into a window | 5 drawings | outline steps from full frame down to the window, then the desktop cuts in between two sentences |

"On twos" means the interface changes every second frame (`TWO`, `steps()`). Every event starts on a spoken word, within a frame, from the clip transcript.
