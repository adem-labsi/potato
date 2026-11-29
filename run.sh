#!/usr/bin/env bash
# Build and (re)start Agent Hub with whatever this machine has:
#   podman → docker → nerdctl → native (Node.js, no container)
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
PORT=${PORT:-3000}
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
	-v "$WORKSPACE":/workspace:Z
	-v "$SHARED":/shared:Z
	-v "$SCRATCHPAD":/scratchpad:Z
	-v "$USERS":/users:Z
)

summary() {
	echo
	say "Agent Hub running at $ORIGIN  (listening on $BIND:$PORT)"
	echo "    Folders: $USERS  $SHARED  $SCRATCHPAD"
	echo "    First sign-in: admin / ${ADMIN_PASSWORD:-admin} (change it under your name → Account)"
}

case "$RUNTIME" in
# ---------------------------------------------------------------- podman
podman)
	podman build -v "$ARTCRAFT_CACHE":/cache:Z -t localhost/agent-hub:latest -f Containerfile .
	podman rm -f "$NAME" >/dev/null 2>&1 || true
	# keep-id: files the container writes in the bind mounts belong to you on the host
	podman run -d --name "$NAME" --userns=keep-id:uid=1000,gid=1000 \
		-p "$BIND:$PORT:3000" "${ENV_ARGS[@]}" "${VOLUMES[@]}" --restart unless-stopped \
		localhost/agent-hub:latest >/dev/null
	summary
	;;

# ---------------------------------------------------------------- docker / nerdctl
docker | nerdctl)
	RT=$RUNTIME
	# (docker/nerdctl builds can't mount the host download cache; their layer cache keeps the
	# ArtCraft stage until artcraft/releases.txt or fetch.sh change)
	"$RT" build -t agent-hub:latest -f Containerfile .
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
	command -v node >/dev/null || die "Node.js 22+ is required (https://nodejs.org)."
	[ "$(node -p 'process.versions.node.split(".")[0]')" -ge 22 ] || die "Node.js 22+ is required (found $(node -v))."
	PNPM=(pnpm)
	command -v pnpm >/dev/null || PNPM=(corepack pnpm)
	"${PNPM[@]}" --version >/dev/null 2>&1 || die "pnpm is required: corepack enable, or npm i -g pnpm"

	DATA=${DATA_DIR:-$PWD/.data}
	ART=${ARTCRAFT_DIR:-$DATA/artcraft}
	mkdir -p "$DATA/bin"
	# export before building: the build loads the server code, which reads these
	export HOST="$BIND" PORT ORIGIN BODY_SIZE_LIMIT=4G DISABLE_AUTOUPDATER=1 \
		DATA_DIR="$DATA" WORKSPACE_DIR="$WORKSPACE" SHARED_DIR="$SHARED" USERS_DIR="$USERS" SCRATCH_DIR="$SCRATCHPAD" \
		ARTCRAFT_DIR="$ART" PATH="$DATA/bin:$ART/bin:$PATH"

	say "Installing dependencies and building"
	"${PNPM[@]}" install --frozen-lockfile
	"${PNPM[@]}" build

	# the agents call this CLI to talk to each other
	ln -sf "$PWD/scripts/agent-hub.mjs" "$DATA/bin/agent-hub"
	chmod +x scripts/agent-hub.mjs

	# ArtCraft apps (optional): needs curl, unzip, brotli, gzip and x86_64
	if [ "${ARTCRAFT:-1}" = 0 ]; then
		warn "ARTCRAFT=0: skipping the ArtCraft apps."
	elif [ ! -d "$ART/bin" ]; then
		if [ "$(uname -m)" = x86_64 ] && command -v curl >/dev/null && command -v unzip >/dev/null && command -v brotli >/dev/null; then
			say "Installing ArtCraft apps into $ART"
			ARTCRAFT_CACHE="$ARTCRAFT_CACHE" bash artcraft/fetch.sh artcraft/releases.txt "$ART"
		else
			warn "skipping ArtCraft apps (need x86_64 plus curl, unzip and brotli); agents won't have them."
		fi
	fi
	for cli in claude opencode; do
		command -v "$cli" >/dev/null || warn "'$cli' isn't installed: pnpm add -g @anthropic-ai/claude-code opencode-ai"
	done

	say "Starting on $BIND:$PORT (Ctrl+C stops it)"
	summary
	NODE_ENV=production exec node build
	;;

*) die "unknown RUNTIME=$RUNTIME (use podman, docker, nerdctl or native)" ;;
esac
