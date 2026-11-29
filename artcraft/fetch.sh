#!/usr/bin/env bash
# Install the ArtCraft release binaries listed in releases.txt:
#   $OUT/bin/<app>-cli    headless CLI / MCP server used by the agents
#   $OUT/web/<app>/       WebAssembly build served to the browser (precompressed)
# Every file is checked against its release's SHA256SUMS.txt.
#
# Fast path: downloads are kept in $ARTCRAFT_CACHE (default /cache, mounted by run.sh), so a rebuild
# downloads nothing; apps are processed in parallel; compression uses quick levels.
set -euo pipefail
LIST=${1:?releases.txt}
OUT=${2:-/opt/artcraft}
export OUT
export CACHE=${ARTCRAFT_CACHE:-/cache}
[ -d "$CACHE" ] && [ -w "$CACHE" ] || CACHE=$(mktemp -d)
JOBS=${ARTCRAFT_JOBS:-$(nproc)}
mkdir -p "$OUT/bin" "$OUT/web"

install_app() {
	set -euo pipefail
	local app=$1 ver=$2 web=$3
	local base="https://github.com/storytold/$app/releases/download/v$ver"
	local dir="$CACHE/$app/$ver"
	mkdir -p "$dir"
	cd "$dir"
	[ -s SHA256SUMS.txt ] || curl -fsSL --retry 4 --retry-delay 2 -o SHA256SUMS.txt "$base/SHA256SUMS.txt"

	get() { # download $1 unless the cached copy already matches its checksum
		local f=$1 line
		line=$(awk -v f="$f" '$2 == f || $2 == "*" f' SHA256SUMS.txt)
		[ -n "$line" ] || { echo "$app: no checksum for $f" >&2; return 1; }
		if [ -s "$f" ] && echo "$line" | sha256sum -c --quiet - 2>/dev/null; then return 0; fi
		curl -fsSL --retry 4 --retry-delay 2 -o "$f.part" "$base/$f" && mv "$f.part" "$f"
		echo "$line" | sha256sum -c --quiet -
	}

	local tgz="$app-$ver-linux-x86_64.tar.gz"
	get "$tgz"
	tar xzf "$tgz" --strip-components=2 -C "$OUT/bin" "$app-$ver-linux-x86_64/bin/$app-cli"
	echo "$ver" > "$OUT/bin/.$app.version"
	# the app's own 128px icon, shown in the hub
	mkdir -p "$OUT/icons"
	tar xzf "$tgz" -O "$app-$ver-linux-x86_64/share/icons/hicolor/128x128/apps/ai.storyteller.$app.png" > "$OUT/icons/$app.png" 2>/dev/null ||
		rm -f "$OUT/icons/$app.png"

	if [ "$web" = "yes" ]; then
		local zip="$app-web-$ver.zip" tmp
		get "$zip"
		tmp=$(mktemp -d)
		unzip -q "$zip" -d "$tmp"
		rm -rf "$OUT/web/$app"
		mv "$tmp/$app-web-$ver" "$OUT/web/$app"
		rm -rf "$tmp"
		echo "$ver" > "$OUT/web/$app/.version"
		# precompress so the hub serves Content-Encoding: br/gzip (quick levels: seconds, not minutes)
		find "$OUT/web/$app" -type f \( -name '*.wasm' -o -name '*.js' -o -name '*.html' -o -name '*.ttf' \) -size +1k -print0 |
			xargs -0 -P 4 -I{} sh -c 'brotli -k -q 5 "$1" && gzip -k -6 "$1"' _ {}
	fi
	echo "  ✓ $app $ver"
}
export -f install_app

grep -v '^\s*#' "$LIST" | awk 'NF >= 3 { print $1, $2, $3 }' |
	xargs -P "$JOBS" -L 1 bash -c 'install_app "$@"' _

n=$(ls "$OUT"/bin/*-cli | wc -l)
echo "ArtCraft installed in $OUT ($n CLIs)"
