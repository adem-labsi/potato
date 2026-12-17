"""Example beat. Replace the words and cue times with the approved storyboard."""
from functools import lru_cache
import numpy as np
import collage_fx as fx

@lru_cache(maxsize=1)
def strip():
    return fx.torn_band(830, 182, seed=27)

def draw(frame, t):
    if t >= 2.4:
        return frame
    canvas = frame.astype(np.float32) / 255
    jitter, _ = fx.boil(t, 2, 1)
    sprite, padding = strip()
    fx.blit(canvas, sprite, 74 + jitter - padding, 790 - padding)
    fx.draw_text(canvas, "Paper collage", fx.F_SERIF, 92, 148, 898, fx.INK, t, 0)
    fx.draw_label(canvas, "ON PAPER", 42, 116, 752, t, 0.15, seed=4)
    return (np.clip(canvas, 0, 1) * 255 + 0.5).astype(np.uint8)
