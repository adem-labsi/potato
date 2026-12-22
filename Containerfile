# The hub server (Rust), its agent CLIs, the ArtCraft apps and Blender. No Node.js at any stage.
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

# ---------- runtime without the hub server ----------
FROM docker.io/library/debian:bookworm-slim AS base
# Debian mirrors to try, in order (HTTPS first: some networks block port 80 or the default CDN)
ARG APT_MIRRORS="https://cdn-aws.deb.debian.org https://debian.mirror.garr.it https://deb.debian.org http://deb.debian.org"
COPY scripts/apt-install.sh /usr/local/bin/apt-install
RUN chmod 755 /usr/local/bin/apt-install \
 && APT_MIRRORS="$APT_MIRRORS" apt-install git ca-certificates ripgrep curl xz-utils \
    fontconfig fonts-dejavu-core fonts-liberation2 fonts-noto-core \
    libx11-6 libxi6 libxxf86vm1 libxfixes3 libxrender1 libxext6 libxrandr2 libxkbcommon0 \
    libsm6 libice6 libgl1 libegl1 libglu1-mesa libfreetype6 libgomp1 libwayland-client0 libwayland-egl1
# uid, name and home are the ones existing volumes were made with
RUN groupadd --gid 1000 node && useradd --uid 1000 --gid node --shell /bin/bash --create-home node

COPY --from=agentcli /opt/agents /opt/agents
COPY --from=agentcli /opt/freebuff /opt/freebuff
COPY --from=artcraft /opt/artcraft /opt/artcraft
COPY --from=blender /opt/blender /opt/blender
COPY --from=tools /out/agent-hub /out/blender-mcp /out/browser-mcp /out/hub-fetch /usr/local/bin/
ENV ARTCRAFT_DIR=/opt/artcraft BLENDER_DIR=/opt/blender BLENDER_MCP_BIN=/usr/local/bin/blender-mcp \
    PATH=/opt/artcraft/bin:/opt/agents:/opt/freebuff:/opt/blender:/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin
# check that everything starts with the runtime libraries (fails the build if not)
RUN export HOME=/tmp/check && mkdir -p $HOME \
 && claude --version && opencode --version && freebuff --version \
 && wordcraft-cli --version \
 && blender -b --factory-startup --python-expr "import bpy; print('BLENDER_OK', bpy.app.version_string)" > $HOME/blender 2>&1 \
 && grep BLENDER_OK $HOME/blender \
 && rm -rf /tmp/check

# Shared skills bundled in the repo (Tenex, Caveman, motion prompts, Blender learning)
COPY skills /opt/agent-hub/skills
RUN chmod 755 /opt/agent-hub/skills/blender-learning/bin/bl /opt/agent-hub/skills/blender-learning/bin/encode 2>/dev/null || true

# Everything that must survive a container restart lives in volumes or bind mounts:
#   /data (hub state, accounts, chats, tokens), /home/node/.claude (Claude login, sessions and, via
#   CLAUDE_CONFIG_DIR, its settings file), /home/node/.local/share/opencode + .config/opencode,
#   and the host folders /users /shared /scratchpad /workspace. The rest of the image is disposable.
# Runs as the non-root "node" user (claude refuses --dangerously-skip-permissions as root).
# The folders are world-writable inside the image so docker, which can't remap uids like podman,
# can run the container as the host user (docker run --user) and still use them.
RUN mkdir -p /data /workspace /shared /users /scratchpad /home/node/.claude /home/node/.local/share/opencode /home/node/.config/opencode /home/node/.config/manicode /home/node/.agents \
 && chown -R node:node /data /workspace /shared /users /scratchpad /home/node \
 && chmod -R a+rwX /data /workspace /shared /users /scratchpad /home/node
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
