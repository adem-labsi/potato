# Liquid glass



| # | trait | what it means here (numbers at 1080p) |
|---|---|---|
| 1 | Regular glass, not clear | Backdrop blur of about 26 px, white tint at 42% (A) or dark tint at 52% (B), saturation ×1.18. Text always reads. |
| 2 | Lensing at the rim | The backdrop bends in the outer ~22% of the panel (up to 46 px) and stays flat in the middle. |
| 3 | Thin bright rim | A ~1.5 px stroke, brightest at the top-left (light-facing) and faint at the bottom-right. |
| 4 | A highlight that moves | A soft specular sheen sweeps once as a panel lands, then drifts slowly along the top edge. |
| 5 | Capsules and concentric corners | Pills: radius = height/2. Cards: 40–56 px. Window: 44 px. Nested shapes: parent radius minus padding. |
| 6 | Depth by size | A soft shadow below. Bigger panels get a softer, wider shadow and stronger lensing. |
| 7 | Springs that materialise | 0.5 s, bounce 0.2. Scale from 0.88 while rising 26 px, as blur, tint, lens, rim and text ramp in. Exits take 0.22 s, ease-in, with no bounce. The stage moves on 0.6 s springs (bounce 0.12), and returns to full frame without overshoot. |
| 8 | Quiet type on a soft world | Inter SemiBold/Bold. Captions 46 px, titles up to 170 px. A slowly flowing pastel wave backdrop (looping video) behind pull-outs and takeovers. |



Use glass.glass() for refractive panels. parts.py adds cards, captions, tiles and camera moves. Keep a clean frame under each panel so stacked panels sample the footage only once. Use local backdrops or your own screen recording for stage and screen-clip devices. Place labels clear of the face. Give each diagram one job, such as comparing two inputs or revealing a sequence.
