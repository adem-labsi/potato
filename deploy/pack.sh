#!/usr/bin/env bash
# Pack the project for copying to a server (no node_modules, data or build output).
#   ./deploy/pack.sh  →  agent-hub.tar.gz   then:  scp agent-hub.tar.gz user@server:
set -euo pipefail
APP_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
OUT=${1:-$PWD/agent-hub.tar.gz}
tar -C "$(dirname "$APP_DIR")" -czf "$OUT" \
	--exclude='*/node_modules' --exclude='*/.svelte-kit' --exclude='*/build' --exclude='*/.data' \
	--exclude='*/workspace' --exclude='*/shared' --exclude='*/scratchpad' --exclude='*/users' --exclude='*/.git' \
	--exclude='*/agent-hub.tar.gz' --exclude='*/.hub.env' --exclude='*/design-system' \
	"$(basename "$APP_DIR")"
echo "Wrote $OUT ($(du -h "$OUT" | cut -f1))"
