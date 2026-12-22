#!/usr/bin/env bash
# Agent Hub — install or update on Ubuntu (rootless podman + systemd Quadlet, or an existing docker; optional Caddy HTTPS).
#
#   ./deploy/install-ubuntu.sh                       # first install (asks for a password)
#   DOMAIN=hub.example.com ./deploy/install-ubuntu.sh   # + HTTPS with Caddy / Let's Encrypt
#   ./deploy/install-ubuntu.sh update                # rebuild the image and restart
#   ./deploy/install-ubuntu.sh status | logs | uninstall
#
# Run as a normal user with sudo rights (not root). Data lives in ~/agent-hub-data.
set -euo pipefail

APP_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
NAME=agent-hub
IMAGE=localhost/agent-hub:latest
PORT=${PORT:-4628}
DATA_ROOT=${DATA_ROOT:-$HOME/agent-hub-data}
CONF_DIR=$HOME/.config/agent-hub
ENV_FILE=$CONF_DIR/agent-hub.env
UNIT_DIR=$HOME/.config/containers/systemd
UNIT=$UNIT_DIR/$NAME.container
CACHE=$HOME/.cache/agent-hub/artcraft

say() { printf '\033[1;34m==>\033[0m %s\n' "$*"; }
die() { printf '\033[1;31merror:\033[0m %s\n' "$*" >&2; exit 1; }
uctl() { systemctl --user "$@"; }

# Container runtime: podman if installed, else an existing usable docker, else podman gets installed.
# Force with RUNTIME=podman|docker.
pick_runtime() {
	if [ -n "${RUNTIME:-}" ]; then :
	elif command -v podman >/dev/null; then RUNTIME=podman
	elif command -v docker >/dev/null && docker info >/dev/null 2>&1; then RUNTIME=docker
	else RUNTIME=podman
	fi
	case "$RUNTIME" in podman | docker) ;; *) die "RUNTIME must be podman or docker" ;; esac
	say "Container runtime: $RUNTIME"
}
pick_runtime
[ "$RUNTIME" = docker ] && IMAGE=agent-hub:latest

[ "$(id -u)" -ne 0 ] || die "run as a normal user with sudo rights, not as root (the hub runs rootless)."

preflight() {
	. /etc/os-release
	[ "${ID:-}" = ubuntu ] || say "warning: not Ubuntu ($PRETTY_NAME); continuing anyway"
	if [ "$RUNTIME" = podman ] && [ "${ID:-}" = ubuntu ] && dpkg --compare-versions "${VERSION_ID:-0}" lt 24.04; then
		die "Ubuntu ${VERSION_ID} ships podman 3.x without Quadlet; use Ubuntu 24.04+, or install docker and rerun with RUNTIME=docker."
	fi
	[ "$(uname -m)" = x86_64 ] || die "the bundled ArtCraft binaries are x86_64 only (this is $(uname -m))."
}

install_packages() {
	sudo apt-get update -y
	if [ "$RUNTIME" = podman ]; then
		say "Installing podman and tools"
		sudo apt-get install -y podman uidmap slirp4netns passt catatonit curl ca-certificates openssl
	else
		say "Using the installed docker"
		sudo apt-get install -y curl ca-certificates openssl
	fi
	if [ -n "${DOMAIN:-}" ] && ! command -v caddy >/dev/null; then
		say "Installing Caddy (HTTPS reverse proxy)"
		sudo apt-get install -y debian-keyring debian-archive-keyring apt-transport-https gnupg
		curl -1sLf 'https://dl.cloudsmith.io/public/caddy/stable/gpg.key' | sudo gpg --dearmor --yes -o /usr/share/keyrings/caddy-stable-archive-keyring.gpg
		curl -1sLf 'https://dl.cloudsmith.io/public/caddy/stable/debian.deb.txt' | sudo tee /etc/apt/sources.list.d/caddy-stable.list >/dev/null
		sudo apt-get update -y && sudo apt-get install -y caddy
	fi
	[ "$RUNTIME" = podman ] || return 0
	local v; v=$(podman version --format '{{.Client.Version}}')
	dpkg --compare-versions "$v" ge 4.4 || die "podman $v is too old (need 4.4+ for Quadlet)."
	say "podman $v"
	# the user's services must keep running after logout and start at boot
	sudo loginctl enable-linger "$USER"
	export XDG_RUNTIME_DIR=${XDG_RUNTIME_DIR:-/run/user/$(id -u)}
	say "Checking rootless podman"
	podman run --rm docker.io/library/busybox:1.36 true ||
		die "rootless podman can't run containers. On Ubuntu 24.04 check: sudo sysctl kernel.apparmor_restrict_unprivileged_userns"
}

write_env() {
	mkdir -p "$CONF_DIR" "$DATA_ROOT"/{workspace,shared,users,scratchpad}
	chmod 700 "$CONF_DIR"
	if [ -f "$ENV_FILE" ]; then
		say "Keeping existing settings in $ENV_FILE"
		return
	fi
	local pw="${ADMIN_PASSWORD:-}"
	if [ -z "$pw" ]; then
		read -rsp "Password for the first account, \"admin\" (empty = generate one): " pw; echo
		[ -n "$pw" ] || { pw=$(openssl rand -base64 18 | tr -d '/+='); GENERATED_PW=$pw; }
	fi
	local origin="http://localhost:$PORT"
	[ -n "${DOMAIN:-}" ] && origin="https://$DOMAIN"
	umask 077
	cat > "$ENV_FILE" <<ENV
# Agent Hub settings (read by the systemd unit). Restart after editing:
#   systemctl --user restart $NAME
# Password of the first account "admin" (used only while no users exist; manage users in the app).
ADMIN_PASSWORD=$pw
# Public URL of the hub: used for OAuth callbacks (OpenArt, Magnific) and secure cookies.
ORIGIN=$origin
# Minutes an agent turn may run before it's stopped (video generation can be slow).
AGENT_TIMEOUT_MIN=60
# Minutes to park an agent after a rate limit without a reset time.
LIMIT_COOLDOWN_MIN=60
ENV
	umask 022
}

build_image() {
	say "Building the image (resolves latest stable ArtCraft apps, Blender and agent CLIs; verified downloads are cached)"
	mkdir -p "$CACHE"
	local refresh
	refresh=$(date +%s)
	local fresh=(--build-arg "REFRESH_ARTCRAFT=$refresh" --build-arg "REFRESH_BLENDER=$refresh" --build-arg "REFRESH_AGENTCLI=$refresh")
	if [ "$RUNTIME" = podman ]; then
		podman build "${fresh[@]}" -t "$IMAGE" -f "$APP_DIR/Containerfile" "$APP_DIR"
	else
		docker build "${fresh[@]}" -t "$IMAGE" -f "$APP_DIR/Containerfile" "$APP_DIR"
	fi
}

write_unit() {
	[ "$RUNTIME" = podman ] || return 0 # docker: its restart policy brings the container back at boot
	mkdir -p "$UNIT_DIR"
	cat > "$UNIT" <<UNIT
# Agent Hub — generated by deploy/install-ubuntu.sh
[Unit]
Description=Agent Hub (AI agents + ArtCraft apps)
Wants=network-online.target
After=network-online.target

[Container]
ContainerName=$NAME
Image=$IMAGE
EnvironmentFile=$ENV_FILE
# only reachable from this machine; Caddy (or an SSH tunnel) is the way in
PublishPort=127.0.0.1:$PORT:3000
UserNS=keep-id:uid=1000,gid=1000
# a tiny init as PID 1 reaps the jobs agents leave running in the background when they end
PodmanArgs=--init
Volume=$NAME-data:/data
Volume=$NAME-claude:/home/node/.claude
Volume=$NAME-opencode-share:/home/node/.local/share/opencode
Volume=$NAME-opencode-config:/home/node/.config/opencode
Volume=$NAME-manicode:/home/node/.config/manicode
Volume=$NAME-agents:/home/node/.agents
Volume=$NAME-cache:/cache
Volume=$DATA_ROOT/workspace:/workspace:Z
Volume=$DATA_ROOT/shared:/shared:Z
Volume=$DATA_ROOT/scratchpad:/scratchpad:Z
Volume=$DATA_ROOT/users:/users:Z
HealthCmd=curl -fsS -o /dev/null --max-time 10 http://127.0.0.1:3000/api/health
HealthInterval=60s

[Service]
Restart=always
RestartSec=5
TimeoutStartSec=120
TimeoutStopSec=30

[Install]
WantedBy=default.target
UNIT
	uctl daemon-reload
	# fail early if Quadlet can't parse the unit
	uctl cat "$NAME.service" >/dev/null || die "Quadlet did not generate $NAME.service from $UNIT"
}

setup_caddy() {
	[ -n "${DOMAIN:-}" ] || return 0
	say "Configuring Caddy for https://$DOMAIN"
	sudo tee /etc/caddy/Caddyfile >/dev/null <<CADDY
# Agent Hub — generated by deploy/install-ubuntu.sh
$DOMAIN {
	encode zstd gzip
	request_body {
		max_size 4GB
	}
	reverse_proxy 127.0.0.1:$PORT {
		# live updates (server-sent events) must not be buffered
		flush_interval -1
		transport http {
			read_timeout 0
		}
	}
}
CADDY
	sudo systemctl enable --now caddy
	sudo systemctl reload caddy
	if command -v ufw >/dev/null && sudo ufw status | grep -q "Status: active"; then
		sudo ufw allow 80/tcp && sudo ufw allow 443/tcp
	fi
}

start() {
	say "Starting $NAME"
	# replace a container left over from run.sh, if any
	if [ "$RUNTIME" = podman ]; then
		# replace a container left over from run.sh, if any
		podman rm -f "$NAME" >/dev/null 2>&1 || true
		uctl restart "$NAME.service"
	else
		docker rm -f "$NAME" >/dev/null 2>&1 || true
		local user=(--user "$(id -u):$(id -g)")
		docker info 2>/dev/null | grep -qi rootless && user=(--user 0:0 -e IS_SANDBOX=1)
		docker run -d --name "$NAME" --init "${user[@]}" --env-file "$ENV_FILE" --restart unless-stopped \
			-p "127.0.0.1:$PORT:3000" \
			-v "$NAME-data":/data -v "$NAME-claude":/home/node/.claude \
			-v "$NAME-opencode-share":/home/node/.local/share/opencode -v "$NAME-opencode-config":/home/node/.config/opencode \
			-v "$NAME-manicode":/home/node/.config/manicode -v "$NAME-agents":/home/node/.agents -v "$NAME-cache":/cache \
			-v "$DATA_ROOT/workspace":/workspace -v "$DATA_ROOT/shared":/shared \
			-v "$DATA_ROOT/scratchpad":/scratchpad -v "$DATA_ROOT/users":/users \
			"$IMAGE" >/dev/null
	fi
	for _ in $(seq 1 30); do
		curl -fs -o /dev/null "http://127.0.0.1:$PORT/api/health" && break
		sleep 2
	done
	curl -fs -o /dev/null "http://127.0.0.1:$PORT/api/health" || {
		if [ "$RUNTIME" = podman ]; then uctl status "$NAME.service" --no-pager | tail -20; else docker logs --tail 30 "$NAME"; fi
		die "the hub did not come up; see: $0 logs"
	}
}

summary() {
	local url="http://localhost:$PORT (only on this server; from your computer, first run: ssh -L $PORT:localhost:$PORT $USER@<server>)"
	[ -n "${DOMAIN:-}" ] && url="https://$DOMAIN"
	echo
	say "Agent Hub is running: $url"
	echo "    Sign in:   admin / ${GENERATED_PW:-(the password you chose)}   — add users under Users"
	cat <<TXT
    Files:     $DATA_ROOT/{users,shared,scratchpad,workspace}
    Settings:  $ENV_FILE
    Logs:      $0 logs
    Update:    $0 update
Next: install the desktop app on your computer (README.md, "Desktop app"), enter the
      address above as its server and sign in. Then open Chats → Claude Code → Connect → "Log in with Claude",
      test DeepSeek, log in to Freebuff (DeepSeek is its default), then connect
      OpenArt / Magnific under Apps → Online services. Create a project under Projects.
TXT
}

case "${1:-install}" in
install)
	preflight
	install_packages
	write_env
	build_image
	write_unit
	setup_caddy
	start
	summary
	;;
update)
	build_image
	write_unit
	start
	"$RUNTIME" image prune -f >/dev/null || true
	say "Updated."
	;;
status) if [ "$RUNTIME" = podman ]; then uctl status "$NAME.service" --no-pager; else docker ps -a --filter "name=^$NAME$"; fi ;;
logs) if [ "$RUNTIME" = podman ]; then journalctl --user -u "$NAME" -f; else docker logs -f "$NAME"; fi ;;
uninstall)
	if [ "$RUNTIME" = podman ]; then
		uctl stop "$NAME.service" || true
		rm -f "$UNIT" && uctl daemon-reload
	else
		docker rm -f "$NAME" >/dev/null 2>&1 || true
	fi
	say "Stopped and removed the service. Kept: $DATA_ROOT, $ENV_FILE and the $RUNTIME volumes ($NAME-*)."
	;;
*) die "usage: $0 [install|update|status|logs|uninstall]" ;;
esac
