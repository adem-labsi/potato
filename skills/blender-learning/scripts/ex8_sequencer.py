"""Ex8: Video Sequence Editor showreel assembled headlessly from earlier exercise renders.

Timeline (24 fps, 640x360, handles: right handle is exclusive):
  ch1/ch2  alternating picture strips: Title (meta: colour + text) → Ex5 bounce (PNG seq) → Ex6 kinetic (PNG seq) → Ex7 turntable (MP4)
  ch3      CROSS dissolves over each 12-frame overlap (input1 = outgoing, input2 = incoming)
  ch5      lower-third caption per clip (TEXT strips, blend_alpha fades)
  ch7      music bed (WAV), volume keyed: fade in, fade out at the end
Picture fades to black at the end via the last strip's blend_alpha.
usage: bl ex8_sequencer.py <outdir> [--stills]   (--stills renders check frames only, no video)
"""
import sys, os, glob
sys.path.insert(0, os.path.expanduser('~/AI/lib')); import bx, bpy

a = bx.args()
outdir = bx.P(a[0] if a else 'renders/ex8/v1')
stills_only = '--stills' in a
FPS, OV, TITLE_LEN = 24, 12, 48
SRC = {
    'bounce': sorted(glob.glob(bx.P('renders/ex5/v3/frames/f_*.png'))),
    'kinetic': sorted(glob.glob(bx.P('renders/ex6/v3/frames/f_*.png'))),
    'turntable': bx.P('renders/ex7/v1/turntable.mp4'),
    'music': bx.P('renders/ex8/music.wav'),
}
bx.reset()
sc = bpy.context.scene
sc.render.resolution_x, sc.render.resolution_y, sc.render.resolution_percentage = 640, 360, 100
sc.render.fps = FPS
# footage is already display-referred (AgX baked into the PNGs/MP4): don't grade it twice
sc.view_settings.view_transform = 'Standard'; sc.view_settings.look = 'None'
sed = sc.sequence_editor_create()
FONT = bpy.data.fonts.load('/app/blender/5.3/datafiles/fonts/Inter.woff2')   # default VSE text font is monospace
S = sed.strips


def key(strip, prop, pairs):
    """Keyframe a strip property: pairs of (frame, value). Keys live in the scene's action."""
    for f, v in pairs:
        setattr(strip, prop, v)
        strip.keyframe_insert(prop, frame=f)


def image_seq(name, files, channel, start):
    st = S.new_image(name, files[0], channel, start, fit_method='FIT')
    for f in files[1:]:
        st.elements.append(os.path.basename(f))
    return st


def caption(text, start, length):
    t = S.new_effect(f'Cap_{text[:8]}', 'TEXT', 5, frame_start=start, length=length)
    t.text = text; t.font = FONT; t.font_size = 18; t.wrap_width = 0.92
    t.location = (0.04, 0.07); t.anchor_x, t.anchor_y = 'LEFT', 'BOTTOM'; t.alignment_x = 'LEFT'
    t.use_box = True; t.box_color = (0, 0, 0, 0.55); t.box_margin = 0.012
    key(t, 'blend_alpha', [(start, 0.0), (start + 8, 1.0), (start + length - 8, 1.0), (start + length, 0.0)])
    return t


# ---------------------------------------------------------------- title (meta strip: colour + text, one input for the dissolve)
meta = S.new_meta('Title', 1, 1)
bg = meta.strips.new_effect('TitleBG', 'COLOR', 1, frame_start=1, length=TITLE_LEN)
bg.color = (0.02, 0.025, 0.045)
tt = meta.strips.new_effect('TitleText', 'TEXT', 2, frame_start=1, length=TITLE_LEN)
tt.text = 'SHOWREEL'; tt.font = FONT; tt.font_size = 64; tt.use_bold = True
tt.location = (0.5, 0.56); tt.anchor_x, tt.anchor_y = 'CENTER', 'CENTER'
sub = meta.strips.new_effect('TitleSub', 'TEXT', 3, frame_start=1, length=TITLE_LEN)
sub.text = 'Blender 5.3 · headless Python'; sub.font = FONT; sub.font_size = 22; sub.color = (0.55, 0.75, 1.0, 1.0)
sub.location = (0.5, 0.40); sub.anchor_x, sub.anchor_y = 'CENTER', 'CENTER'
key(tt, 'blend_alpha', [(1, 0.0), (12, 1.0)])
key(sub, 'blend_alpha', [(8, 0.0), (20, 1.0)])
print('META range before', meta.left_handle, meta.right_handle)
meta.right_handle = 1 + TITLE_LEN          # a meta does NOT grow to fit strips created inside it
print('META range after', meta.left_handle, meta.right_handle)

# ---------------------------------------------------------------- clips, alternating channels, 12-frame overlaps
b_start = meta.right_handle - OV
bounce = image_seq('Bounce', SRC['bounce'], 2, b_start)
k_start = bounce.right_handle - OV
kinetic = image_seq('Kinetic', SRC['kinetic'], 1, k_start)
t_start = kinetic.right_handle - OV
turn = S.new_movie('Turntable', SRC['turntable'], 2, t_start, fit_method='FIT')

xs = []
for i, (out_s, in_s) in enumerate(((meta, bounce), (bounce, kinetic), (kinetic, turn))):
    x = S.new_effect(f'X{i}', 'CROSS', 3, frame_start=in_s.left_handle, input1=out_s, input2=in_s)
    xs.append(x)

caption('Ex5 · Bouncing ball: physics timing', bounce.left_handle + OV, bounce.duration - 2 * OV)
caption('Ex6 · Kinetic type: Geometry Nodes only', kinetic.left_handle + OV, kinetic.duration - 2 * OV)
caption('Ex7 · Seamless turntable', turn.left_handle + OV, turn.duration - 2 * OV - 12)

end = turn.right_handle                       # exclusive
key(turn, 'blend_alpha', [(end - 18, 1.0), (end - 1, 0.0)])   # fade to black over 18 frames
sc.frame_start, sc.frame_end = 1, end - 1

# ---------------------------------------------------------------- audio
mus = S.new_sound('Music', SRC['music'], 7, 1)
if mus.right_handle > end:
    mus.right_handle = end                    # trim the tail to the picture
key(mus, 'volume', [(1, 0.0), (12, 0.8), (end - 30, 0.8), (end - 1, 0.0)])

# ---------------------------------------------------------------- report the edit
clip_lens = [meta.duration, bounce.duration, kinetic.duration, turn.duration]
print('CLIPS', [(s.name, s.channel, s.left_handle, s.right_handle, s.duration) for s in (meta, bounce, kinetic, turn)])
print('XFADES', [(x.name, x.left_handle, x.right_handle, x.input_1.name, x.input_2.name) for x in xs])
print('PROGRAM', sum(clip_lens) - 3 * OV, 'frames; scene', sc.frame_start, '..', sc.frame_end,
      '=', sc.frame_end - sc.frame_start + 1, f'frames = {(sc.frame_end) / FPS:.2f}s')
print('MUSIC', mus.left_handle, mus.right_handle)

checks = {'title': 24, 'x0': b_start + OV // 2, 'bounce': b_start + 40, 'x1': k_start + OV // 2,
          'kinetic': k_start + 60, 'x2': t_start + OV // 2, 'turn': t_start + 48, 'fadeout': end - 8}
paths = []
for label, f in checks.items():
    sc.frame_set(f)
    paths.append(bx.render_still(os.path.join(outdir, f'chk_{f:03d}_{label}.png')))
bx.contact_sheet(paths, os.path.join(outdir, 'sheet.png'), cols=4)
# colour fidelity: a mid-clip frame must match its source PNG (Standard view, no double grade)
src_idx = checks['bounce'] - bounce.left_handle            # 0-based element index
def top_half_diff(p, q):                                     # captions sit in the bottom half
    (pa, (w, h)), (pb, _) = bx._pixels(p), bx._pixels(q)
    half = (h // 2) * w * 4                                   # image rows start at the bottom
    return float(abs(pa[half:] - pb[half:]).mean())
print('FIDELITY top-half diff(timeline, source) = %.5f' % top_half_diff(paths[2], SRC['bounce'][src_idx]))

if not stills_only:
    r = sc.render
    r.image_settings.media_type = 'VIDEO'; r.image_settings.file_format = 'FFMPEG'
    r.ffmpeg.format = 'MPEG4'; r.ffmpeg.codec = 'H264'; r.ffmpeg.constant_rate_factor = 'HIGH'
    r.ffmpeg.audio_codec = 'AAC'; r.ffmpeg.audio_bitrate = 192; r.ffmpeg.audio_mixrate = 48000
    r.ffmpeg.audio_channels = 'STEREO'
    r.filepath = os.path.join(outdir, 'showreel.mp4')
    bpy.ops.render.render(animation=True)
    print('RENDERED', r.filepath)
bx.save_versioned('renders/ex8/showreel.blend')
