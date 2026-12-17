"""Example beat. Replace the words and cue times with the approved storyboard."""
import retro as R

def draw(frame, t):
    if t >= 2.4:
        return frame
    ui = R.Screen()
    R.desktop(ui)
    R.menubar(ui, name="Desktop")
    R.video_window(ui, 20, 66, 352, 198, title="Footage")
    box = R.window(ui, (389, 85, 622, 172), "Style")
    line, caret = R.typed("Retro desktop", t, 0, cps=18)
    R.text(ui, (box[0] + 10, box[1] + 14), line + ("_" if caret else ""), "type", 20)
    R.cursor(ui, 560, 192)
    return R.compose(frame, ui)
