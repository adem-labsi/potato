#!/usr/bin/env bash
# Build the Agent Hub app and put it on the desktop and in the app menu. Creates the hub's container
# when it doesn't exist yet. Safe to run again.
#   ./desktop/install.sh                (first install, or after changing crates/app)
#   RECREATE=1 ./desktop/install.sh     (also rebuild the hub and restart it; accounts, chats and files are kept)
#   RECREATE=1 UPDATE=1 ./desktop/install.sh   (… and fetch the latest ArtCraft apps, Blender, agent CLIs and toolbox;
#                                        without UPDATE a rebuild keeps the versions it has: scripts/keep-versions.sh)
# Needs podman, Rust and the Qt 6 development files (Fedora: qt6-qtdeclarative-devel qt6-qtsvg qt6-qtwebengine).
set -euo pipefail
cd "$(dirname "$0")/.."
ROOT=$PWD
NAME=potato PORT=4629 IMAGE=localhost/potato:latest

# the app first: when it doesn't build, nothing that is installed changes
export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-$ROOT/target/app}
cargo build --release --locked -p agent-hub-app
install -Dm 755 "$CARGO_TARGET_DIR/release/agent-hub-app" "$HOME/.local/bin/agent-hub-app"

if [ "${RECREATE:-0}" = 1 ] || ! podman image exists "$IMAGE"; then
	. scripts/keep-versions.sh
	keep_versions podman "$IMAGE"
	podman build "${KEEP_ARGS[@]}" -t "$IMAGE" -f Containerfile .
	keep_versions_done
fi
[ "${RECREATE:-0}" = 1 ] && podman rm -f "$NAME" >/dev/null 2>&1 || true
# bind mount sources must exist, also when the container already exists (for example after a fresh clone)
mkdir -p workspace shared scratchpad users
if ! podman container exists "$NAME"; then
	# with nvidia-container-toolkit set up, Blender in the hub renders on the NVIDIA GPU
	GPU=()
	if nvidia-ctk cdi list 2>/dev/null | grep -qx 'nvidia.com/gpu=all'; then GPU=(--device nvidia.com/gpu=all); fi
	# same settings as run.sh; only reachable from this computer
	podman create --name "$NAME" --init --userns=keep-id:uid=1000,gid=1000 "${GPU[@]}" \
		-p "127.0.0.1:$PORT:3000" -e ORIGIN="http://localhost:$PORT" \
		-v "$NAME-data":/data \
		-v "$NAME-claude":/home/node/.claude \
		-v "$NAME-opencode-share":/home/node/.local/share/opencode \
		-v "$NAME-opencode-config":/home/node/.config/opencode \
		-v "$NAME-manicode":/home/node/.config/manicode \
		-v "$NAME-agents":/home/node/.agents \
		-v "$NAME-cache":/cache \
		-v "$ROOT/workspace":/workspace:Z -v "$ROOT/shared":/shared:Z \
		-v "$ROOT/scratchpad":/scratchpad:Z -v "$ROOT/users":/users:Z \
		"$IMAGE" >/dev/null
fi

ICONS=$HOME/.local/share/icons/hicolor APPS=$HOME/.local/share/applications
install -Dm 644 desktop/agent-hub.svg "$ICONS/scalable/apps/agent-hub.svg"
mkdir -p "$APPS"
cat > "$APPS/agent-hub.desktop" <<D
[Desktop Entry]
Type=Application
Name=Agent Hub
GenericName=AI agent workspace
Comment=Chat with your coding agents, and open your files and ArtCraft apps
Exec="$HOME/.local/bin/agent-hub-app"
Icon=agent-hub
Terminal=false
Categories=Development;
Keywords=potato;agents;claude;opencode;freebuff;artcraft;
StartupWMClass=agent-hub
StartupNotify=true
Actions=stop;

[Desktop Action stop]
Name=Stop the background service
Exec="$HOME/.local/bin/agent-hub-app" --stop
D
DESK=$(xdg-user-dir DESKTOP)
install -m 755 "$APPS/agent-hub.desktop" "${DESK%/}/agent-hub.desktop"
touch "$ICONS"
kbuildsycoca6 >/dev/null 2>&1 || true
echo "Agent Hub is on your desktop and in the app menu."
