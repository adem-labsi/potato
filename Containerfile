# ---------- build ----------
FROM docker.io/library/node:22-bookworm-slim AS build
RUN corepack enable && corepack prepare pnpm@latest --activate
WORKDIR /app
COPY package.json pnpm-lock.yaml pnpm-workspace.yaml ./
RUN pnpm install --frozen-lockfile
COPY . .
RUN pnpm build && pnpm prune --prod

# ---------- ArtCraft apps (prebuilt GitHub release binaries, checksum-verified) ----------
FROM docker.io/library/debian:bookworm-slim AS artcraft
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates curl unzip brotli \
 && rm -rf /var/lib/apt/lists/*
COPY artcraft/releases.txt artcraft/fetch.sh /tmp/artcraft/
RUN bash /tmp/artcraft/fetch.sh /tmp/artcraft/releases.txt /opt/artcraft

# ---------- runtime ----------
FROM docker.io/library/node:22-bookworm-slim
RUN apt-get -o Acquire::Retries=5 update && apt-get -o Acquire::Retries=5 install -y --no-install-recommends git ca-certificates ripgrep curl \
    fontconfig fonts-dejavu-core fonts-liberation2 fonts-noto-core \
 && rm -rf /var/lib/apt/lists/* \
 && corepack enable && corepack prepare pnpm@latest --activate
# Agent CLIs (global, via pnpm)
ENV PNPM_HOME=/usr/local/pnpm PATH=/usr/local/pnpm/bin:/usr/local/pnpm:$PATH
RUN pnpm add -g --allow-build=@anthropic-ai/claude-code --allow-build=opencode-ai @anthropic-ai/claude-code opencode-ai \
 && claude --version && opencode --version

COPY --from=artcraft /opt/artcraft /opt/artcraft
ENV ARTCRAFT_DIR=/opt/artcraft PATH=/opt/artcraft/bin:$PATH

COPY scripts/agent-hub.mjs /usr/local/bin/agent-hub
RUN chmod 755 /usr/local/bin/agent-hub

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

ENV HOME=/home/node NODE_ENV=production PORT=3000 HOST=0.0.0.0 DATA_DIR=/data WORKSPACE_DIR=/workspace SHARED_DIR=/shared USERS_DIR=/users SCRATCH_DIR=/scratchpad \
    DISABLE_AUTOUPDATER=1 BODY_SIZE_LIMIT=4G
EXPOSE 3000
CMD ["node", "build"]
