---
name: toolbox
description: What is installed in every Agent Hub sandbox and how to add more without downloading it twice - Python 3.13 with media/document packages, uv, Node.js with puppeteer-core, Chromium, ffmpeg/ffprobe with NVENC, ImageMagick, sox, poppler, fonts; the shared download cache (pip, uv, npm, Hugging Face/Whisper models, fetched programs); job (detached long commands) and gpu-run (one heavy GPU job at a time); running scripts that expect other paths. Use before installing or downloading anything, and when a tool seems missing.
---

# Toolbox

Both earlier productions spent hours downloading Python, ffmpeg, Chrome, fonts and Whisper models into their
own folders (about 8 GB, twice). All of that is now in the image or in a cache shared by every project.
**Check here before you download anything.** Exact versions: `cat /opt/toolbox/VERSIONS`.

## 1. Installed

| Need | Use |
|---|---|
| Python | `python3` (3.13, `/opt/toolbox/py`): numpy, scipy, Pillow (with Raqm: shapes Arabic), opencv-python-headless, imageio, matplotlib, soundfile, librosa, pyloudnorm, faster-whisper, python-docx, python-pptx, openpyxl, pypdf, fontTools, requests, websocket-client, yt-dlp |
| Python packages, fast | `uv` / `uvx` (cache shared, see §2) |
| Node.js | `node`, `npm`, `npx` (LTS); global `puppeteer-core`, `pngjs`, `ws` (found by `require()` anywhere: `NODE_PATH`) |
| A browser | `chromium` ($CHROME_PATH; puppeteer-core: `executablePath: process.env.CHROME_PATH`, `headless: true`; add `--no-sandbox` if it refuses to start) |
| Video | `ffmpeg`, `ffprobe` (Debian build: x264, x265, VP9, AV1, ProRes, NVENC/NVDEC on the GPU) |
| Images | ImageMagick 6 (`convert`, `montage`, `identify`; limits raised to 4 GiB memory, 16 GiB disk) |
| Audio | `sox` (with MP3), ffmpeg, Python above |
| PDF | `pdftotext`, `pdftoppm`, `pdfimages`, `pdfinfo` (poppler) |
| 3D | Blender (`blender`, headless helper `bl` with a thread cap `BL_THREADS`, default 4) |
| GPU | `nvidia-smi`; RTX 4070 Laptop, 8 GB, shared by everyone |
| Everyday | `git`, `git-lfs`, `rg`, `jq`, `curl`, `zip`/`unzip`, `xz`, `file`, `bc`, `ps`, `pkill`, `less` |
| Fonts | Arabic: Alexandria, Tajawal, Reem Kufi, Lalezar, Aref Ruqaa, Amiri, Noto Sans/Naskh/Kufi Arabic. Latin: Montserrat, Outfit, Sora, DejaVu, Liberation, Noto, emoji, plus the Tenex kit fonts. `fc-list : family` |

Skills with tested scripts on top of these: film-pipeline (video), arabic-text, project-workflow
(`brief_text.py` reads docx/pptx/pdf/xlsx briefs), blender-learning.

## 2. Shared downloads: `$AGENT_HUB_CACHE` (/cache)

Kept across container rebuilds and shared by all projects, so anything fetched once is there for the next one.

| What | Where | How |
|---|---|---|
| Extra Python packages for a project | the project's own venv | `uv venv --system-site-packages .venv && . .venv/bin/activate && uv pip install <pkg>` (keeps every package above; downloads cached in `/cache/uv`) |
| A quick extra package outside a venv | `/cache/python` (user site) | `pip install <pkg>` falls back to a user install there; its commands land in `/cache/python/bin` (on PATH) |
| Node packages | the project's `node_modules` | `npm install …` (cache in `/cache/npm`) |
| A command-line tool from npm or PyPI | `/cache/npm-global`, `/cache/uv-tools` | `npm install -g <pkg>` or `uv tool install <pkg>`: on PATH for every project |
| Models (Whisper, Hugging Face) | `/cache/huggingface` | automatic (`HF_HOME`). Already there: Whisper medium; in `/cache/models`: Whisper large-v3-turbo and BiRefNet (background removal). `/cache/models/README.md` lists them |
| Other models (ONNX, checkpoints, LUTs, HDRIs) | `/cache/models/<name>/` | download once, then reuse by path |
| A program that isn't installed | `/cache/tools/<name>/`, link the binary into `/cache/tools/bin` | that folder is on PATH for every agent |
| Other Python versions | `/cache/uv-python` | `uv python install 3.12` |

Never put tools or downloads in the project folder (it is the user's repository) or the scratchpad (private to
one agent). Write in `/cache/tools/README.md` what you added and why.

Whisper runs on the CPU (int8, about half real time: 14 s of speech in 8 s), which is the tested path. On the
GPU, CTranslate2 needs cuBLAS 12 and cuDNN 9, which are not installed (`vo_align.py --device cuda` fails with
"libcublas.so.12 is not found"): in a project venv, `uv pip install nvidia-cublas-cu12 'nvidia-cudnn-cu12==9.*'`
and add their `lib` folders (`python -c "import nvidia.cublas.lib as m; print(m.__path__[0])"`, same for
`nvidia.cudnn.lib`) to `LD_LIBRARY_PATH`. Not tried in this image yet.

Other GPU Python (CuPy, onnxruntime-gpu) is not preinstalled either; it is big. When a project needs it:
`uv pip install 'cupy-cuda12x[ctk]'` in the project venv (cached after the first time); the driver comes from
the host, so `nvidia-smi` must work first.

## 3. Long commands and the GPU

```
job start render07 -- bash render_shot.sh 07       # detached, survives your turn, logs in .agent-hub/jobs/
job list                                            # running / exit code / last log line, for this project
job log render07 50 ; job wait render07 600 ; job stop render07
gpu-run blender -b scene.blend -a                   # waits for the GPU, holds it while the command runs
gpu-run --status                                    # who has the GPU (project, agent, since) + nvidia-smi
job start film gpu-run bash encode_all.sh           # both: a detached job that queues for the GPU
```

When a job ends and you have not looked at it since, the hub tells you in the chat: start it, go on with other
work or end your turn, and you are woken with its exit code and the end of its log. `job list`, `job log` and
`job wait` say whether a job still runs; the end of a log (`tail`, `head`, `grep`) doesn't, and `tail -f` never
ends by itself. Work you detach yourself (nohup, setsid, `&`) reports to no one, so use `job start`.

Use `gpu-run` for renders, whole-film NVENC encodes and CUDA work; a test frame doesn't need it. Never stop
processes you didn't start: `ps -eo pid,etime,args | grep <your project path>` first.

## 4. Scripts that expect other paths

Imported projects often hard-code their author's paths (`/home/jiro/Posta/...`). Instead of editing every
script, run them in a private mount namespace that puts the project where they expect it, for one command:

```bash
unshare -Urm --propagation private bash -c '
  mount -t tmpfs tmpfs /home && mkdir -p /home/jiro/Posta && mount --bind "$1" /home/jiro/Posta
  export HOME=/home/jiro; cd /home/jiro/Posta && exec "${@:2}"' _ "$PWD/Posta" python3 build/post.py
```

Nothing changes outside that command. Write the wrapper into the project (`.tools/bin/<project>-env`) and
document it in AGENTS.md.

## 5. Blender's Python and these packages

Blender bundles its own Python 3.13 with numpy only. The toolbox Python is also 3.13, so a Blender script can
use the toolbox packages by appending their folder (after Blender's own, so its numpy wins):

```python
import sys, glob; sys.path.append(glob.glob("/opt/toolbox/py/lib/python3.13/site-packages")[0])
import cv2, scipy  # now available inside Blender
```
