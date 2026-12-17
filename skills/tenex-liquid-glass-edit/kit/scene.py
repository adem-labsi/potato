"""Example beat. Replace the words and cue times with the approved storyboard."""
from functools import lru_cache
from PIL import Image, ImageDraw
import glass as G

@lru_cache(maxsize=1)
def lettering():
    image = Image.new("RGBA", (610, 154))
    draw = ImageDraw.Draw(image)
    draw.text((48, 36), "Liquid glass", font=G.font("SemiBold", 64), fill=(20, 22, 30, 255))
    return image

def draw(frame, t):
    if t >= 2.4:
        return frame
    out = frame.copy()
    spring = G.spring(t, duration=0.48)
    G.glass(out, 435, 867 + (1 - spring) * 45, 610, 154, G.theme("light"),
            mat=min(1, max(0, spring)), spec_x=0.28 + 0.22 * t, content=lettering())
    return out
