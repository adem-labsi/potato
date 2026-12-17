# ---------- build ----------
FROM docker.io/library/node:22-bookworm-slim AS build
RUN corepack enable && corepack prepare pnpm@latest --activate
WORKDIR /app
COPY package.json pnpm-lock.yaml pnpm-workspace.yaml ./
# the pnpm store survives rebuilds, so a lockfile change only downloads what changed
RUN --mount=type=cache,target=/root/.local/share/pnpm/store,id=potato-pnpm \
    pnpm install --frozen-lockfile
# only what the app build reads: editing docs, scripts or ArtCraft settings doesn't rebuild the app
COPY vite.config.ts tsconfig.json ./
COPY static ./static
COPY src ./src
RUN pnpm build && pnpm prune --prod

# ---------- ArtCraft apps (prebuilt GitHub release binaries, checksum-verified) ----------
# Node.js only (HTTPS downloads, tar/zip/brotli in-process): no Debian mirror needed.
FROM docker.io/library/node:22-bookworm-slim AS artcraft
# REFRESH is passed by run.sh / deploy/install-ubuntu.sh on every build/update so the fetch always
# resolves the latest stable releases instead of reusing a cached layer.
ARG REFRESH=0
COPY artcraft/releases.txt artcraft/fetch.mjs /tmp/artcraft/
# the download cache survives failed or repeated builds (BuildKit and buildah both support this)
RUN --mount=type=cache,target=/cache,id=potato-artcraft \
    echo "artcraft refresh=${REFRESH}" \
 && node /tmp/artcraft/fetch.mjs /tmp/artcraft/releases.txt /opt/artcraft

# ---------- Blender (latest stable Linux x64 release, checksum-verified) ----------
FROM docker.io/library/node:22-bookworm-slim AS blender
ARG REFRESH=0
ARG APT_MIRRORS="https://cdn-aws.deb.debian.org https://debian.mirror.garr.it https://deb.debian.org http://deb.debian.org"
COPY scripts/apt-install.sh /usr/local/bin/apt-install
COPY scripts/fetch-blender.mjs /tmp/fetch-blender.mjs
RUN chmod 755 /usr/local/bin/apt-install \
 && APT_MIRRORS="$APT_MIRRORS" apt-install xz-utils ca-certificates \
 && echo "blender refresh=${REFRESH}" \
 && node /tmp/fetch-blender.mjs /opt/blender \
 && test -x /opt/blender/blender && cat /opt/blender/.version

# ---------- agent CLIs (Claude Code, OpenCode, Freebuff) ----------
# Always installs the latest published CLIs from npm on every build.
FROM docker.io/library/node:22-bookworm-slim AS agentcli
RUN corepack enable && corepack prepare pnpm@latest --activate
# retry a stalled download after seconds, not pnpm's default 1-minute wait
ENV PNPM_HOME=/usr/local/pnpm PATH=/usr/local/pnpm/bin:/usr/local/pnpm:$PATH \
    npm_config_fetch_retries=6 npm_config_fetch_retry_mintimeout=2000 npm_config_fetch_retry_maxtimeout=10000 \
    npm_config_fetch_timeout=60000
RUN --mount=type=cache,target=/root/.local/share/pnpm/store,id=potato-pnpm-global \
    pnpm add -g --allow-build=@anthropic-ai/claude-code --allow-build=opencode-ai --allow-build=freebuff @anthropic-ai/claude-code opencode-ai freebuff \
 && claude --version && opencode --version && freebuff --version
# pre-download the Freebuff native binary so the container never has to fetch it at runtime
RUN mkdir -p /opt/freebuff /tmp/fbhome \
 && HOME=/tmp/fbhome freebuff --version >/dev/null \
 && cp /tmp/fbhome/.config/manicode/freebuff /tmp/fbhome/.config/manicode/tree-sitter.wasm /opt/freebuff/ \
 && chmod 755 /opt/freebuff/freebuff && rm -rf /tmp/fbhome

# ---------- runtime ----------
FROM docker.io/library/node:22-bookworm-slim
# Debian mirrors to try, in order (HTTPS first: some networks block port 80 or the default CDN)
ARG APT_MIRRORS="https://cdn-aws.deb.debian.org https://debian.mirror.garr.it https://deb.debian.org http://deb.debian.org"
COPY scripts/apt-install.sh /usr/local/bin/apt-install
RUN chmod 755 /usr/local/bin/apt-install \
 && APT_MIRRORS="$APT_MIRRORS" apt-install git ca-certificates ripgrep curl xz-utils \
    fontconfig fonts-dejavu-core fonts-liberation2 fonts-noto-core \
    libx11-6 libxi6 libxxf86vm1 libxfixes3 libxrender1 libxext6 libxrandr2 libxkbcommon0 \
    libsm6 libice6 libgl1 libegl1 libglu1-mesa libfreetype6 libgomp1 libwayland-client0 libwayland-egl1 \
 && corepack enable && corepack prepare pnpm@latest --activate
# Agent CLIs (global pnpm install from the agentcli stage)
ENV PNPM_HOME=/usr/local/pnpm PATH=/usr/local/pnpm/bin:/usr/local/pnpm:$PATH
COPY --from=agentcli /usr/local/pnpm /usr/local/pnpm
COPY --from=agentcli /opt/freebuff /opt/freebuff
RUN ln -sf /opt/freebuff/freebuff /usr/local/pnpm/bin/freebuff \
 && claude --version && opencode --version && freebuff --version

COPY --from=artcraft /opt/artcraft /opt/artcraft
COPY --from=blender /opt/blender /opt/blender
# check that the binary actually starts headless with the runtime libs (fails the build if not)
RUN ln -sf /opt/blender/blender /usr/local/bin/blender \
 && blender --version > /tmp/blender-version \
 && blender -b --factory-startup --python-expr "import bpy; print('BLENDER_OK', bpy.app.version_string)" > /tmp/blender-check 2>&1 \
 && grep -q BLENDER_OK /tmp/blender-check \
 && head -2 /tmp/blender-version
ENV ARTCRAFT_DIR=/opt/artcraft PATH=/opt/artcraft/bin:/opt/blender:$PATH

COPY scripts/agent-hub.mjs /usr/local/bin/agent-hub
COPY scripts/blender-mcp.mjs /app/scripts/blender-mcp.mjs
RUN chmod 755 /usr/local/bin/agent-hub /app/scripts/blender-mcp.mjs

# Shared skills bundled in the repo (Tenex, Caveman, motion prompts, Blender learning)
COPY skills /opt/agent-hub/skills
RUN chmod 755 /opt/agent-hub/skills/blender-learning/bin/bl /opt/agent-hub/skills/blender-learning/bin/encode 2>/dev/null || true

# Everything that must survive a container restart lives in volumes or bind mounts:
#   /data (hub state, accounts, chats, tokens), /home/node/.claude (Claude login, sessions and, via
#   CLAUDE_CONFIG_DIR, its settings file), /home/node/.local/share/opencode + .config/opencode,
#   and the host folders /users /shared /scratchpad /workspace. The rest of the image is disposable.
# run as the non-root "node" user (claude refuses --dangerously-skip-permissions as root).
# The folders are world-writable inside the image so docker, which can't remap uids like podman,
# can run the container as the host user (docker run --user) and still use them.
RUN mkdir -p /data /workspace /shared /users /scratchpad /home/node/.claude /home/node/.local/share/opencode /home/node/.config/opencode /home/node/.config/manicode /home/node/.agents \
 && chown -R node:node /data /workspace /shared /users /scratchpad /home/node \
 && chmod -R a+rwX /data /workspace /shared /users /scratchpad /home/node
USER node
WORKDIR /app
COPY --from=build --chown=node:node /app/build ./build
COPY --from=build --chown=node:node /app/node_modules ./node_modules
COPY --from=build --chown=node:node /app/package.json ./

ENV HOME=/home/node CLAUDE_CONFIG_DIR=/home/node/.claude NODE_ENV=production PORT=3000 HOST=0.0.0.0 DATA_DIR=/data WORKSPACE_DIR=/workspace SHARED_DIR=/shared USERS_DIR=/users SCRATCH_DIR=/scratchpad \
    ARTCRAFT_DIR=/opt/artcraft SKILLS_DIR=/opt/agent-hub/skills BLENDER_DIR=/opt/blender \
    DISABLE_AUTOUPDATER=1 BODY_SIZE_LIMIT=4G
EXPOSE 3000
CMD ["node", "build"]
