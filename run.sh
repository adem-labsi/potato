#!/usr/bin/env bash
# Build and (re)start Agent Hub with whatever this machine has:
#   podman → docker → nerdctl → native (Rust toolchain, no container)
# Force one with RUNTIME=podman|docker|nerdctl|native. Local settings come from .hub.env.
set -euo pipefail
cd "$(dirname "$0")"
# .hub.env fills in settings you didn't set on the command line (PORT=8080 ./run.sh wins over the file)
if [ -f .hub.env ]; then
	while IFS='=' read -r k v; do
		[[ "$k" =~ ^[A-Z_][A-Z0-9_]*$ ]] || continue
		[ -n "${!k+x}" ] || export "$k=$v"
	done < .hub.env
fi

NAME=${NAME:-agent-hub}
PORT=${PORT:-4628}
BIND=${BIND:-127.0.0.1}
ORIGIN=${ORIGIN:-http://localhost:${PORT}}
WORKSPACE=${WORKSPACE:-$PWD/workspace}
SHARED=${SHARED:-$PWD/shared}
SCRATCHPAD=${SCRATCHPAD:-$PWD/scratchpad}
USERS=${USERS:-$PWD/users}
ARTCRAFT_CACHE=${ARTCRAFT_CACHE:-$HOME/.cache/agent-hub/artcraft}
mkdir -p "$WORKSPACE" "$SHARED" "$SCRATCHPAD" "$USERS" "$ARTCRAFT_CACHE"

say() { printf '\033[1;34m==>\033[0m %s\n' "$*"; }
warn() { printf '\033[1;33mwarning:\033[0m %s\n' "$*" >&2; }
die() { printf '\033[1;31merror:\033[0m %s\n' "$*" >&2; exit 1; }

# ---------------------------------------------------------------- pick a runtime
works() { command -v "$1" >/dev/null 2>&1 && "$1" info >/dev/null 2>&1; }
RUNTIME=${RUNTIME:-}
if [ -z "$RUNTIME" ]; then
	for rt in podman docker nerdctl; do
		if works "$rt"; then RUNTIME=$rt; break; fi
		command -v "$rt" >/dev/null 2>&1 && warn "$rt is installed but not usable ($rt info failed: is its daemon running / are you in its group?)"
	done
	RUNTIME=${RUNTIME:-native}
fi
say "Runtime: $RUNTIME"

# settings passed into the container
ENV_ARGS=(-e ORIGIN="$ORIGIN")
for v in ADMIN_PASSWORD AGENT_TIMEOUT_MIN LIMIT_COOLDOWN_MIN SESSION_DAYS; do
	[ -n "${!v:-}" ] && ENV_ARGS+=(-e "$v=${!v}")
done
VOLUMES=(
	-v "$NAME-data":/data
	-v "$NAME-claude":/home/node/.claude
	-v "$NAME-opencode-share":/home/node/.local/share/opencode
	-v "$NAME-opencode-config":/home/node/.config/opencode
	-v "$NAME-manicode":/home/node/.config/manicode
	-v "$NAME-agents":/home/node/.agents
	-v "$WORKSPACE":/workspace:Z
	-v "$SHARED":/shared:Z
	-v "$SCRATCHPAD":/scratchpad:Z
	-v "$USERS":/users:Z
)

summary() {
	echo
	say "Agent Hub running at $ORIGIN  (listening on $BIND:$PORT)"
	echo "    Open it with the desktop app (README.md, \"Desktop app\"); there are no pages for a browser"
	echo "    Folders: $USERS  $SHARED  $SCRATCHPAD"
	echo "    First sign-in: admin / ${ADMIN_PASSWORD:-admin} (change it under your name → Account)"
}

# ---------------------------------------------------------------- latest stable ArtCraft + Blender
# Every build/update resolves the latest stable ArtCraft releases and the latest stable Blender
# from the network (REFRESH busts the image layer cache). Downloads are still reused from the cache
# mount when the resolved version is unchanged. Offline / pinned builds can opt out explicitly:
#   ARTCRAFT_OFFLINE=1 (use ARTCRAFT_LOCAL, default ~/.cache/potato/artcraft-root)
ARTCRAFT_LOCAL=${ARTCRAFT_LOCAL:-$HOME/.cache/potato/artcraft-root}
REFRESH=$(date +%s)
ART_BUILD=(--build-arg "REFRESH=$REFRESH")

# Copy a folder out of an existing image into DEST/<path> (once); true when DEST/<path>/<probe> exists.
seed_from_image() { # runtime image path probe dest label
	local rt=$1 img=$2 path=$3 probe=$4 dest=$5 label=$6
	[ -e "$dest$path/$probe" ] && return 0
	"$rt" image inspect "$img" >/dev/null 2>&1 || return 1
	say "$label: copying $path out of the existing image into $dest"
	local cid tmp="$dest.tmp"
	rm -rf "$tmp" && mkdir -p "$tmp$(dirname "$path")"
	cid=$("$rt" create "$img" true) || return 1
	if "$rt" cp "$cid:$path" "$tmp$(dirname "$path")/" && [ -e "$tmp$path/$probe" ]; then
		rm -rf "$dest" && mv "$tmp" "$dest"
	else
		warn "couldn't copy $path out of $img"
		rm -rf "$tmp"
	fi
	"$rt" rm "$cid" >/dev/null 2>&1 || true
	[ -e "$dest$path/$probe" ]
}

artcraft_source() { # $1 = runtime, $2 = existing image name
	local rt=$1 img=$2
	if [ "${ARTCRAFT_OFFLINE:-0}" = 1 ]; then
		seed_from_image "$rt" "$img" /opt/artcraft bin/wordcraft-cli "$ARTCRAFT_LOCAL" ArtCraft || true
		if [ -x "$ARTCRAFT_LOCAL/opt/artcraft/bin/wordcraft-cli" ]; then
			say "ArtCraft: offline mode, using local binaries from $ARTCRAFT_LOCAL"
			ART_BUILD+=(--build-context "artcraft=$ARTCRAFT_LOCAL")
		else
			warn "ARTCRAFT_OFFLINE=1 but $ARTCRAFT_LOCAL has no ArtCraft binaries; the build will fetch them"
		fi
	else
		say "ArtCraft: fetching the latest stable releases from GitHub (Layer refresh #$REFRESH)"
	fi
	say "Agent CLIs: installing the latest Claude Code, OpenCode and Freebuff"
}

case "$RUNTIME" in
# ---------------------------------------------------------------- podman
podman)
	artcraft_source podman localhost/agent-hub:latest
	podman build "${ART_BUILD[@]}" -t localhost/agent-hub:latest -f Containerfile .
	podman rm -f "$NAME" >/dev/null 2>&1 || true
	# with nvidia-container-toolkit set up, Blender renders on the NVIDIA GPU
	GPU=()
	if nvidia-ctk cdi list 2>/dev/null | grep -qx 'nvidia.com/gpu=all'; then GPU=(--device nvidia.com/gpu=all); fi
	# keep-id: files the container writes in the bind mounts belong to you on the host
	podman run -d --name "$NAME" --userns=keep-id:uid=1000,gid=1000 "${GPU[@]}" \
		-p "$BIND:$PORT:3000" "${ENV_ARGS[@]}" "${VOLUMES[@]}" --restart unless-stopped \
		localhost/agent-hub:latest >/dev/null
	summary
	;;

# ---------------------------------------------------------------- docker / nerdctl
docker | nerdctl)
	RT=$RUNTIME
	artcraft_source "$RT" agent-hub:latest
	"$RT" build "${ART_BUILD[@]}" -t agent-hub:latest -f Containerfile .
	"$RT" rm -f "$NAME" >/dev/null 2>&1 || true
	USER_ARGS=()
	if "$RT" info 2>/dev/null | grep -qi rootless; then
		# rootless: container root *is* you on the host, so bind-mounted files stay yours;
		# IS_SANDBOX lets Claude Code skip permission prompts as (namespaced) root
		USER_ARGS=(--user 0:0 -e IS_SANDBOX=1)
	else
		# rootful: run as your uid so the files agents write in the bind mounts belong to you
		USER_ARGS=(--user "$(id -u):$(id -g)")
	fi
	"$RT" run -d --name "$NAME" "${USER_ARGS[@]}" \
		-p "$BIND:$PORT:3000" "${ENV_ARGS[@]}" "${VOLUMES[@]}" --restart unless-stopped \
		agent-hub:latest >/dev/null
	summary
	;;

# ---------------------------------------------------------------- native (no container)
native)
	cat >&2 <<'TXT'

No container runtime (podman, docker or nerdctl) was found, so Agent Hub would run directly on this
machine. Its agents run WITHOUT permission prompts: they could read and change anything your user can.
Prefer installing podman (sudo apt install podman / sudo dnf install podman).

TXT
	if [ "${ALLOW_NATIVE:-}" != 1 ]; then
		[ -t 0 ] || die "refusing to run natively without a terminal; set ALLOW_NATIVE=1 to confirm."
		read -rp "Run natively anyway? [y/N] " ans
		[[ "$ans" =~ ^[Yy]$ ]] || die "cancelled."
	fi
	command -v cargo >/dev/null || die "Rust is required to build the hub (https://rustup.rs)."

	DATA=${DATA_DIR:-$PWD/.data}
	ART=${ARTCRAFT_DIR:-$DATA/artcraft}
	BIN=${CARGO_TARGET_DIR:-$PWD/target}/release
	mkdir -p "$DATA/bin"
	say "Building the hub"
	cargo build --release --locked -p hubd -p hub-tools
	# the agents call agent-hub to talk to each other
	for p in hubd agent-hub blender-mcp hub-fetch; do ln -sf "$(realpath "$BIN/$p")" "$DATA/bin/$p"; done

	export HOST="$BIND" PORT ORIGIN BODY_SIZE_LIMIT=4G DISABLE_AUTOUPDATER=1 \
		DATA_DIR="$DATA" WORKSPACE_DIR="$WORKSPACE" SHARED_DIR="$SHARED" USERS_DIR="$USERS" SCRATCH_DIR="$SCRATCHPAD" \
		SKILLS_DIR="${SKILLS_DIR:-$PWD/skills}" ARTCRAFT_DIR="$ART" PATH="$DATA/bin:$ART/bin:$PATH"

	# ArtCraft apps (optional, x86_64 only): downloaded, verified and unpacked by hub-fetch.
	# Always resolve the latest stable releases unless ARTCRAFT_OFFLINE=1.
	if [ "${ARTCRAFT:-1}" = 0 ]; then
		warn "ARTCRAFT=0: skipping the ArtCraft apps."
	elif [ "${ARTCRAFT_OFFLINE:-0}" = 1 ] && [ -x "$ARTCRAFT_LOCAL/opt/artcraft/bin/wordcraft-cli" ]; then
		ART="$ARTCRAFT_LOCAL/opt/artcraft"
		export ARTCRAFT_DIR="$ART" PATH="$ART/bin:$PATH"
		say "ArtCraft: offline mode, using local binaries from $ART"
	elif [ "$(uname -m)" = x86_64 ]; then
		say "Installing the latest stable ArtCraft apps into $ART"
		ARTCRAFT_CACHE="$ARTCRAFT_CACHE" hub-fetch artcraft artcraft/releases.txt "$ART"
	else
		warn "skipping ArtCraft apps (release binaries are x86_64 only); agents won't have them."
	fi
	# Blender (latest stable Linux x64 release) for the headless Blender MCP server
	if [ "${BLENDER:-1}" = 0 ]; then
		warn "BLENDER=0: skipping Blender."
	elif [ "$(uname -m)" = x86_64 ]; then
		BLENDER_DIR=${BLENDER_DIR:-$DATA/blender}
		say "Installing the latest stable Blender into $BLENDER_DIR"
		BLENDER_CACHE=${BLENDER_CACHE:-$HOME/.cache/agent-hub/blender} hub-fetch blender "$BLENDER_DIR" || warn "Blender install failed; Blender MCP will be unavailable."
		[ -x "$BLENDER_DIR/blender" ] && export BLENDER_BIN="$BLENDER_DIR/blender" PATH="$BLENDER_DIR:$PATH"
	fi
	for cli in claude opencode freebuff; do
		command -v "$cli" >/dev/null || warn "'$cli' isn't installed. To add it: CLI_CACHE=~/.cache/agent-hub/cli $DATA/bin/hub-fetch cli $cli $DATA/bin"
	done

	say "Starting on $BIND:$PORT (Ctrl+C stops it)"
	summary
	exec hubd
	;;

*) die "unknown RUNTIME=$RUNTIME (use podman, docker, nerdctl or native)" ;;
esac
