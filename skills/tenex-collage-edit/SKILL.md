---
name: tenex-collage-edit
description: "Build torn-paper motion graphics around a presenter using paper strips, editorial type, stop-motion props and timed labels. Use for a new clip, a storyboard, or revisions in the paper collage style."
---

# Paper collage

Build torn-paper motion graphics around a presenter using paper strips, editorial type, stop-motion props and timed labels. Read style.md for the visual rules. The local Python kit contains the drawing code used for this look and a small, editable first scene.

## Work on a clip

1. Ask for the clip, the message the viewer should understand, and any supplied script, timed captions or visual references. Locate the spoken cue for each graphic. Keep screen shares, finished demos, faces and captions clear.
2. Work in a fresh copy of the kit. Match each proposed beat to the words, one visual idea at a time. Use local assets or the viewer's own material. Preserve the original camera colors and dialogue.
3. Edit the draw(frame, t) function in kit/scene.py. The starter shows one beat for the first 2.4 seconds. Replace its sample text, position and timing with the approved beats. Return the input frame outside those ranges.
4. Render a still from the real footage for each beat, show them in timeline order, then make the requested revisions. After storyboard approval, render the MP4. Check the first and last frame, audio sync, spelling, and face clearance on the exported clip.

## Run the kit

Use Python 3 with numpy, Pillow, opencv-python-headless and FFmpeg on PATH. The starter accepts a local 1920 × 1080 constant-frame-rate SDR MP4 or MOV with MP4-compatible audio, or silent video. Convert other formats to a working copy first. It copies the first audio track when present. Choose a new filename on each export.

From the kit directory, using the path to your clip:

    python3 render.py footage.mp4 beat.png --still 1
    python3 render.py footage.mp4 edited.mp4

Try asking: “Use the paper collage skill on this clip. Show me one frame for each beat before rendering.”

When using the bundled archival computer cutout, credit Mike Licht, NotionsCapital.com, “IBM PC 1981,” CC BY 2.0. State that it was cropped and its background removed. The asset manifest in kit/assets/credits.json includes the original and license links.
