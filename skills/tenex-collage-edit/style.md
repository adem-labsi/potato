# Paper collage

| role | value | use |
|---|---|---|
| Paper | #EFE8DA | pages, strips behind the presenter |
| Paper white | #FBF8F1 | torn rims, cards, chips, clouds |
| Ink | #1A1714 | type and line art |
| Accent red | #CC402A | one word per line max, ticks, marker X |
| Label box | #121213 box, #FAF8F2 text | heavy labels |
| Terminal | #6BFF94 on #09130D | 1981 PC screens |
| Sky | real photo, slightly faded | panels, torn strips at the top of pages |

**Type: exactly three roles. Never add a fourth font.**
- **Spoken phrase:** Instrument Serif Italic, 75–210 px. Word by word on the spoken word, with a soft rise (0.32 s, blur 7→0, rises 0.3 em).
- **Label:** Archivo Black caps in a black box, 50–78 px. Nouns and section names. Slaps on, on twos.
- **Caption / screen:** Special Elite, 38 px+ for captions and 15–21 px on screens. Typed on twos, in sync with speech, with a blinking caret.
- One idea per beat: one headline + at most one label + one caption.
- Keep type 70 px or more from the frame edges. Size strips to the text plus ~55 px a side. Anything readable stays up 0.8 s or longer.

**Materials.** Everything is code-drawn except photos, engravings and logos. Torn edges: noise 5–12 px, white fibrous rim 3–14 px, soft drop shadow plus a contact shadow. Stickers get a 4–7 px white border. Newsprint texture is built from small columns of editable type. Metaphors stay literal to the topic: agents are computers in paper clouds, code is a 1981 PC with a terminal. Show people only when the point is people.

## Motion grammar
| move | rhythm | recipe (kit function) |
|---|---|---|
| boil | on twos | every paper piece jitters 0.8–1.2 px a drawing (`boil`) |
| drop-in | on twos | off-edge → 38% tilted 5–9° → lands at 103% → 100% (`drop`, `place`) |
| slap | on twos | 132% at −6° → 110% → 98.5% → 100% (`slap`, `draw_label`) |
| pop on a word | on twos | 107 → 103.5 → 100% (`pop`) |
| exit | on twos | 3 drawings off the top or shrink to nothing, never a fade for paper (`exit_scale`) |
| spoken phrase | smooth | `draw_words` timed by `word_t(word, after)` |
| typed caption | on twos | `typed(text, t0, t1)` across the speech span |
| split | smooth 0.42 s sine | 960 px insert, torn leading edge, presenter re-cropped (`compose_split`) |
| page takeover | smooth 0.38 s cubic | full page in from the right, out to the left (`page_over`) |
| page rip | on twos | page torn down the middle, halves pulled apart [0, 34, 170, 470, 1000] px (`rip_two`). Close by reversing it with the next page. |
| glides / push | smooth ~0.9 s | cubic plus a slight wobble; push-ins of 3–4% |

Every graphic starts on a spoken word, ±1 frame, from the clip transcript.
