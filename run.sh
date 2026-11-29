#!/usr/bin/env bash
# Build and (re)start Agent Hub in podman.
set -euo pipefail
cd "$(dirname "$0")"
# local settings (BIND, PORT, ORIGIN, HUB_PASSWORD…) — not part of the image
[ -f .hub.env ] && { set -a; . ./.hub.env; set +a; }
NAME=agent-hub
PORT=${PORT:-3000}
WORKSPACE=${WORKSPACE:-$PWD/workspace}
SHARED=${SHARED:-$PWD/shared}
SCRATCHPAD=${SCRATCHPAD:-$PWD/scratchpad}
USERS=${USERS:-$PWD/users}
mkdir -p "$WORKSPACE" "$SHARED" "$SCRATCHPAD" "$USERS"

# ArtCraft downloads are cached here so rebuilds never fetch them again
ARTCRAFT_CACHE=${ARTCRAFT_CACHE:-$HOME/.cache/agent-hub/artcraft}
mkdir -p "$ARTCRAFT_CACHE"
podman build -v "$ARTCRAFT_CACHE":/cache:Z -t localhost/agent-hub:latest -f Containerfile .
podman rm -f "$NAME" >/dev/null 2>&1 || true
podman run -d --name "$NAME" \
  --userns=keep-id:uid=1000,gid=1000 \
  -p "${BIND:-127.0.0.1}:${PORT}:3000" \
  -e ORIGIN="${ORIGIN:-http://localhost:${PORT}}" \
  ${ADMIN_PASSWORD:+-e ADMIN_PASSWORD="$ADMIN_PASSWORD"} \
  ${AGENT_TIMEOUT_MIN:+-e AGENT_TIMEOUT_MIN="$AGENT_TIMEOUT_MIN"} \
  -v agent-hub-data:/data \
  -v agent-hub-claude:/home/node/.claude \
  -v agent-hub-opencode-share:/home/node/.local/share/opencode \
  -v agent-hub-opencode-config:/home/node/.config/opencode \
  -v "$WORKSPACE":/workspace:Z \
  -v "$SHARED":/shared:Z \
  -v "$SCRATCHPAD":/scratchpad:Z \
  -v "$USERS":/users:Z \
  --restart unless-stopped \
  localhost/agent-hub:latest

echo "Agent Hub running at http://localhost:${PORT}"
echo "Agents work in: $WORKSPACE"
echo "Shared space:    $SHARED"
echo "Scratchpads:     $SCRATCHPAD"
