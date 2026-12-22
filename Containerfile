# The hub server (Rust), its agent CLIs, the ArtCraft apps, Blender and the agents' toolbox. The hub itself uses
# no Node.js; Node is only in the toolbox, for the agents' own work.
# The desktop app (crates/app) is built on the desktop, not here.

# ---------- Rust toolchain ----------
FROM docker.io/library/rust:1-slim-bookworm AS rust
WORKDIR /src
ENV CARGO_TARGET_DIR=/target
COPY Cargo.toml Cargo.lock ./
COPY crates/hubd/Cargo.toml crates/hubd/
COPY crates/tools/Cargo.toml crates/tools/
COPY crates/app/Cargo.toml crates/app/
# cargo reads every member's manifest; the parts not built in a stage only need a source file to exist
RUN for c in hubd tools app; do mkdir -p crates/$c/src && echo 'fn main() {}' > crates/$c/src/main.rs && touch crates/$c/src/lib.rs; done

# ---------- agent-hub, blender-mcp, browser-mcp, hub-fetch ----------
FROM rust AS tools
COPY artcraft/releases.txt artcraft/
COPY crates/tools crates/tools
# touch: cargo compares times, and copied files can look older than the cached build
RUN --mount=type=cache,target=/usr/local/cargo/registry,id=potato-cargo \
    --mount=type=cache,target=/target,id=potato-tools-target \
    rm -f crates/tools/src/main.rs && find crates -name '*.rs' -exec touch {} + \
 && cargo build --release --locked -p hub-tools \
 && mkdir -p /out && cp /target/release/agent-hub /target/release/blender-mcp /target/release/browser-mcp /target/release/hub-fetch /out/

# ---------- hubd ----------
FROM rust AS hubd
COPY crates/hubd crates/hubd
RUN --mount=type=cache,target=/usr/local/cargo/registry,id=potato-cargo \
    --mount=type=cache,target=/target,id=potato-hubd-target \
    find crates -name '*.rs' -exec touch {} + \
 && cargo build --release --locked -p hubd \
 && mkdir -p /out && cp /target/release/hubd /out/

# ---------- ArtCraft apps (GitHub release binaries, checksum-verified) ----------
FROM docker.io/library/debian:bookworm-slim AS artcraft
COPY --from=tools /out/hub-fetch /usr/local/bin/
COPY artcraft/releases.txt /tmp/releases.txt
# A rebuild doesn't run this stage: run.sh and desktop/install.sh hand the build the versions already in
# the image as a context named after it (scripts/keep-versions.sh). UPDATE=1 sets REFRESH_ARTCRAFT, so the
# fetch resolves the latest stable releases instead of reusing a cached layer.
ARG REFRESH_ARTCRAFT=0
# the download caches survive failed or repeated builds (BuildKit and buildah both support this)
RUN --mount=type=cache,target=/cache,id=potato-artcraft \
    echo "artcraft refresh=${REFRESH_ARTCRAFT}" && hub-fetch artcraft /tmp/releases.txt /opt/artcraft

# ---------- Blender (latest stable Linux x64 release, checksum-verified) ----------
FROM docker.io/library/debian:bookworm-slim AS blender
COPY --from=tools /out/hub-fetch /usr/local/bin/
# kept across rebuilds like the ArtCraft apps (UPDATE=blender fetches the latest)
ARG REFRESH_BLENDER=0
RUN --mount=type=cache,target=/cache/blender,id=potato-blender \
    echo "blender refresh=${REFRESH_BLENDER}" && hub-fetch blender /opt/blender

# ---------- agent CLIs (Claude Code, OpenCode, Freebuff) ----------
# Native builds, checked against the hashes in the npm registry. Pin one with e.g.
# --build-arg CLAUDE_VERSION=2.1.351
FROM docker.io/library/debian:bookworm-slim AS agentcli
COPY --from=tools /out/hub-fetch /usr/local/bin/
# kept across rebuilds like the ArtCraft apps (UPDATE=cli fetches the latest)
ARG REFRESH_AGENTCLI=0
ARG CLAUDE_VERSION=latest
ARG OPENCODE_VERSION=latest
ARG FREEBUFF_VERSION=latest
RUN --mount=type=cache,target=/cache/cli,id=potato-cli \
    echo "cli refresh=${REFRESH_AGENTCLI}" \
 && hub-fetch cli "claude@${CLAUDE_VERSION}" /opt/agents \
 && hub-fetch cli "opencode@${OPENCODE_VERSION}" /opt/agents \
 && hub-fetch cli "freebuff@${FREEBUFF_VERSION}" /opt/freebuff

# ---------- the agents' toolbox: uv, Python 3.13 with media packages, Node.js LTS with puppeteer-core ----------
# What both finished productions had to download by hand, now in every sandbox (toolbox/fetch.sh).
# Kept across rebuilds like the ArtCraft apps; UPDATE=tools, or a change to toolbox/requirements.txt or
# toolbox/npm.txt, fetches it again.
FROM docker.io/library/debian:bookworm-slim AS toolbox
ARG APT_MIRRORS="https://cdn-aws.deb.debian.org https://debian.mirror.garr.it https://deb.debian.org http://deb.debian.org"
COPY scripts/apt-install.sh /usr/local/bin/apt-install
RUN chmod 755 /usr/local/bin/apt-install && APT_MIRRORS="$APT_MIRRORS" apt-install ca-certificates curl xz-utils libatomic1
COPY toolbox/fetch.sh toolbox/requirements.txt toolbox/npm.txt /tmp/toolbox/
ARG REFRESH_TOOLBOX=0
RUN --mount=type=cache,target=/cache,id=potato-toolbox \
    echo "toolbox refresh=${REFRESH_TOOLBOX}" && sh /tmp/toolbox/fetch.sh

# ---------- runtime without the hub server ----------
FROM docker.io/library/debian:bookworm-slim AS base
# Debian mirrors to try, in order (HTTPS first: some networks block port 80 or the default CDN)
ARG APT_MIRRORS="https://cdn-aws.deb.debian.org https://debian.mirror.garr.it https://deb.debian.org http://deb.debian.org"
COPY scripts/apt-install.sh /usr/local/bin/apt-install
# first line: the hub and Blender. The rest is the agents' toolbox: video and audio (ffmpeg with NVENC, sox),
# images (ImageMagick), PDFs (poppler), Chromium for HTML rendering (it shapes Arabic correctly), Arabic text
# shaping for Pillow (fribidi, raqm), fonts, and the small commands agents reach for (ps, bc, jq, zip…)
RUN chmod 755 /usr/local/bin/apt-install \
 && APT_MIRRORS="$APT_MIRRORS" apt-install git ca-certificates ripgrep curl xz-utils \
    fontconfig fonts-dejavu-core fonts-liberation2 fonts-noto-core \
    libx11-6 libxi6 libxxf86vm1 libxfixes3 libxrender1 libxext6 libxrandr2 libxkbcommon0 \
    libsm6 libice6 libgl1 libegl1 libglu1-mesa libfreetype6 libgomp1 libwayland-client0 libwayland-egl1 \
    ffmpeg sox libsox-fmt-mp3 imagemagick poppler-utils chromium libfribidi0 libraqm0 \
    fonts-hosny-amiri fonts-noto-color-emoji \
    procps psmisc bc jq unzip zip file less git-lfs libatomic1 \
 && sed -i -E 's#(name="(memory|map)" value=)"[^"]*"#\1"4GiB"#; s#(name="disk" value=)"[^"]*"#\1"16GiB"#; s#(name="(width|height)" value=)"[^"]*"#\1"64KP"#; s#(name="area" value=)"[^"]*"#\1"1GP"#' \
    /etc/ImageMagick-6/policy.xml
# uid, name and home are the ones existing volumes were made with
RUN groupadd --gid 1000 node && useradd --uid 1000 --gid node --shell /bin/bash --create-home node

COPY --from=agentcli /opt/agents /opt/agents
COPY --from=agentcli /opt/freebuff /opt/freebuff
COPY --from=artcraft /opt/artcraft /opt/artcraft
COPY --from=blender /opt/blender /opt/blender
COPY --from=toolbox /opt/toolbox /opt/toolbox
COPY --from=tools /out/agent-hub /out/blender-mcp /out/browser-mcp /out/hub-fetch /usr/local/bin/
COPY toolbox/bin/ /usr/local/bin/
ENV ARTCRAFT_DIR=/opt/artcraft BLENDER_DIR=/opt/blender BLENDER_MCP_BIN=/usr/local/bin/blender-mcp \
    AGENT_HUB_TOOLBOX=/opt/toolbox \
    PATH=/opt/toolbox/bin:/opt/toolbox/py/bin:/opt/toolbox/node/bin:/opt/artcraft/bin:/opt/agents:/opt/freebuff:/opt/blender:/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin:/cache/python/bin:/cache/npm-global/bin:/cache/tools/bin \
    NODE_PATH=/opt/toolbox/node/lib/node_modules:/cache/npm-global/lib/node_modules CHROME_PATH=/usr/bin/chromium \
    PUPPETEER_EXECUTABLE_PATH=/usr/bin/chromium PUPPETEER_SKIP_DOWNLOAD=true \
    SSL_CERT_FILE=/etc/ssl/certs/ca-certificates.crt UV_PYTHON=/opt/toolbox/py/bin/python3 UV_LINK_MODE=copy
# Downloads shared by every project and kept across rebuilds (the <name>-cache volume): pip and uv packages,
# npm, Hugging Face models (Whisper), browsers for Playwright, `pip install` outside a venv, `npm install -g`,
# `uv tool install`, and any program an agent fetches (cache/tools/bin is on PATH). gpu-run keeps its lock here.
ENV AGENT_HUB_CACHE=/cache PIP_CACHE_DIR=/cache/pip UV_CACHE_DIR=/cache/uv UV_PYTHON_INSTALL_DIR=/cache/uv-python \
    UV_TOOL_DIR=/cache/uv-tools UV_TOOL_BIN_DIR=/cache/tools/bin npm_config_prefix=/cache/npm-global \
    PYTHONUSERBASE=/cache/python HF_HOME=/cache/huggingface npm_config_cache=/cache/npm \
    PLAYWRIGHT_BROWSERS_PATH=/cache/ms-playwright PUPPETEER_CACHE_DIR=/cache/puppeteer TORCH_HOME=/cache/torch
# check that everything starts with the runtime libraries (fails the build if not)
RUN export HOME=/tmp/check && mkdir -p $HOME \
 && claude --version && opencode --version && freebuff --version \
 && wordcraft-cli --version \
 && blender -b --factory-startup --python-expr "import bpy; print('BLENDER_OK', bpy.app.version_string)" > $HOME/blender 2>&1 \
 && grep BLENDER_OK $HOME/blender \
 && python3 -c "import numpy, scipy, PIL, cv2, soundfile, librosa, pyloudnorm, faster_whisper, docx, pptx, pypdf, fontTools, matplotlib, yt_dlp; from PIL import features; assert features.check('raqm'), 'Pillow has no raqm'; print('PYTHON_OK')" \
 && node -e "require('puppeteer-core'); require('pngjs'); console.log('NODE_OK', process.version)" \
 && ffmpeg -hide_banner -version | head -1 && ffprobe -hide_banner -version | head -1 && uv --version \
 && chromium --version && convert -version | head -1 && sox --version && pdftotext -v 2>&1 | head -1 \
 && rm -rf /tmp/check

# Fonts the productions had to fetch (fonts/README.md), registered with fontconfig together with the fonts
# that ship inside the shared skills
COPY fonts /opt/agent-hub/fonts
RUN printf '%s\n' '<?xml version="1.0"?>' '<!DOCTYPE fontconfig SYSTEM "fonts.dtd">' \
      '<fontconfig><dir>/opt/agent-hub/fonts</dir><dir>/opt/agent-hub/skills</dir></fontconfig>' \
      > /etc/fonts/conf.d/50-agent-hub.conf

# Shared skills bundled in the repo (workflow, film pipeline, Arabic text, toolbox, Tenex, Caveman, motion
# prompts, Blender learning)
COPY skills /opt/agent-hub/skills
RUN chmod 755 /opt/agent-hub/skills/blender-learning/bin/bl /opt/agent-hub/skills/blender-learning/bin/encode 2>/dev/null || true \
 && find /opt/agent-hub/skills -path '*/scripts/*' -name '*.sh' -exec chmod 755 {} + \
 && ln -sf /opt/agent-hub/skills/blender-learning/bin/bl /usr/local/bin/bl \
 && fc-cache -f >/dev/null

# Everything that must survive a container restart lives in volumes or bind mounts:
#   /data (hub state, accounts, chats, tokens), /home/node/.claude (Claude login, sessions and, via
#   CLAUDE_CONFIG_DIR, its settings file), /home/node/.local/share/opencode + .config/opencode,
#   /cache (downloads shared by every project: packages, models, fetched programs, the GPU lock),
#   and the host folders /users /shared /scratchpad /workspace. The rest of the image is disposable.
# Runs as the non-root "node" user (claude refuses --dangerously-skip-permissions as root).
# The folders are world-writable inside the image so docker, which can't remap uids like podman,
# can run the container as the host user (docker run --user) and still use them.
RUN mkdir -p /data /workspace /shared /users /scratchpad /home/node/.claude /home/node/.local/share/opencode /home/node/.config/opencode /home/node/.config/manicode /home/node/.agents \
    /cache/tools/bin /cache/models /cache/locks /cache/pip /cache/uv /cache/huggingface /cache/npm /cache/python \
 && chown -R node:node /data /workspace /shared /users /scratchpad /cache /home/node \
 && chmod -R a+rwX /data /workspace /shared /users /scratchpad /cache /home/node
USER node
WORKDIR /home/node
ENV HOME=/home/node CLAUDE_CONFIG_DIR=/home/node/.claude PORT=3000 HOST=0.0.0.0 \
    DATA_DIR=/data WORKSPACE_DIR=/workspace SHARED_DIR=/shared USERS_DIR=/users SCRATCH_DIR=/scratchpad \
    SKILLS_DIR=/opt/agent-hub/skills DISABLE_AUTOUPDATER=1 BODY_SIZE_LIMIT=4G

# ---------- the hub ----------
FROM base
COPY --from=hubd /out/hubd /usr/local/bin/hubd
EXPOSE 3000
CMD ["hubd"]
