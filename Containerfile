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
COPY artcraft/releases.txt artcraft/fetch.mjs /tmp/artcraft/
# the download cache survives failed or repeated builds (BuildKit and buildah both support this)
RUN --mount=type=cache,target=/cache,id=potato-artcraft \
    node /tmp/artcraft/fetch.mjs /tmp/artcraft/releases.txt /opt/artcraft

# ---------- agent CLIs (Claude Code, OpenCode) ----------
# Own stage so run.sh can replace it with CLIs taken from an earlier image (--build-context agentcli=…)
# instead of re-downloading ~300 MB from npm on every build.
FROM docker.io/library/node:22-bookworm-slim AS agentcli
RUN corepack enable && corepack prepare pnpm@latest --activate
# retry a stalled download after seconds, not pnpm's default 1-minute wait
ENV PNPM_HOME=/usr/local/pnpm PATH=/usr/local/pnpm/bin:/usr/local/pnpm:$PATH \
    npm_config_fetch_retries=6 npm_config_fetch_retry_mintimeout=2000 npm_config_fetch_retry_maxtimeout=10000 \
    npm_config_fetch_timeout=60000
RUN --mount=type=cache,target=/root/.local/share/pnpm/store,id=potato-pnpm-global \
    pnpm add -g --allow-build=@anthropic-ai/claude-code --allow-build=opencode-ai @anthropic-ai/claude-code opencode-ai \
 && claude --version && opencode --version

# ---------- runtime ----------
FROM docker.io/library/node:22-bookworm-slim
# Debian mirrors to try, in order (HTTPS first: some networks block port 80 or the default CDN)
ARG APT_MIRRORS="https://cdn-aws.deb.debian.org https://debian.mirror.garr.it https://deb.debian.org http://deb.debian.org"
COPY scripts/apt-install.sh /usr/local/bin/apt-install
RUN chmod 755 /usr/local/bin/apt-install \
 && APT_MIRRORS="$APT_MIRRORS" apt-install git ca-certificates ripgrep curl \
    fontconfig fonts-dejavu-core fonts-liberation2 fonts-noto-core \
 && corepack enable && corepack prepare pnpm@latest --activate
# Agent CLIs (global pnpm install from the agentcli stage)
ENV PNPM_HOME=/usr/local/pnpm PATH=/usr/local/pnpm/bin:/usr/local/pnpm:$PATH
COPY --from=agentcli /usr/local/pnpm /usr/local/pnpm
RUN claude --version && opencode --version

COPY --from=artcraft /opt/artcraft /opt/artcraft
ENV ARTCRAFT_DIR=/opt/artcraft PATH=/opt/artcraft/bin:$PATH

COPY scripts/agent-hub.mjs /usr/local/bin/agent-hub
RUN chmod 755 /usr/local/bin/agent-hub

# Everything that must survive a container restart lives in volumes or bind mounts:
#   /data (hub state, accounts, chats, tokens), /home/node/.claude (Claude login, sessions and, via
#   CLAUDE_CONFIG_DIR, its settings file), /home/node/.local/share/opencode + .config/opencode,
#   and the host folders /users /shared /scratchpad /workspace. The rest of the image is disposable.
# run as the non-root "node" user (claude refuses --dangerously-skip-permissions as root).
# The folders are world-writable inside the image so docker, which can't remap uids like podman,
# can run the container as the host user (docker run --user) and still use them.
RUN mkdir -p /data /workspace /shared /users /scratchpad /home/node/.claude /home/node/.local/share/opencode /home/node/.config/opencode \
 && chown -R node:node /data /workspace /shared /users /scratchpad /home/node \
 && chmod -R a+rwX /data /workspace /shared /users /scratchpad /home/node
USER node
WORKDIR /app
COPY --from=build --chown=node:node /app/build ./build
COPY --from=build --chown=node:node /app/node_modules ./node_modules
COPY --from=build --chown=node:node /app/package.json ./

ENV HOME=/home/node CLAUDE_CONFIG_DIR=/home/node/.claude NODE_ENV=production PORT=3000 HOST=0.0.0.0 DATA_DIR=/data WORKSPACE_DIR=/workspace SHARED_DIR=/shared USERS_DIR=/users SCRATCH_DIR=/scratchpad \
    DISABLE_AUTOUPDATER=1 BODY_SIZE_LIMIT=4G
EXPOSE 3000
CMD ["node", "build"]
