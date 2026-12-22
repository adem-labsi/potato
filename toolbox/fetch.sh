#!/bin/sh
# Builds /opt/toolbox for the image's toolbox stage:
#   bin/uv, bin/uvx    uv (latest release, checked against its published SHA-256)
#   py/                Python 3.13 (python-build-standalone, installed and checked by uv) with requirements.txt
#   node/              Node.js (latest LTS, checked against SHASUMS256.txt) with npm.txt installed globally
# Package downloads are kept in /cache (a build cache mount), so a rebuild that has to run this again reuses them.
set -eu
T=/opt/toolbox
D=$(cd "$(dirname "$0")" && pwd)
C=/cache
W=$(mktemp -d)
export UV_CACHE_DIR=$C/uv UV_LINK_MODE=copy UV_PYTHON_INSTALL_DIR=$T/python UV_PYTHON_PREFERENCE=only-managed
export npm_config_cache=$C/npm SSL_CERT_FILE=/etc/ssl/certs/ca-certificates.crt
mkdir -p $T/bin
get() { curl -fsSL --retry 5 --retry-delay 3 --connect-timeout 20 -o "$2" "$1"; }

echo "toolbox: uv"
U=uv-x86_64-unknown-linux-gnu.tar.gz
get "https://github.com/astral-sh/uv/releases/latest/download/$U" "$W/$U"
get "https://github.com/astral-sh/uv/releases/latest/download/$U.sha256" "$W/$U.sha256"
(cd "$W" && sha256sum -c "$U.sha256")
tar -xzf "$W/$U" -C "$W"
install -m 755 "$W/uv-x86_64-unknown-linux-gnu/uv" "$W/uv-x86_64-unknown-linux-gnu/uvx" $T/bin/

echo "toolbox: Python 3.13"
$T/bin/uv python install 3.13
P=$(find $T/python -maxdepth 1 -type d -name 'cpython-3.13*-linux-x86_64-gnu' | sort -V | tail -1)
[ -n "$P" ] || { echo "toolbox: uv installed no Python 3.13"; exit 1; }
ln -sfn "python/$(basename "$P")" $T/py
B=$T/py/bin
[ -e $B/python ] || ln -s python3 $B/python
$B/python3 -m pip --version >/dev/null 2>&1 || $B/python3 -m ensurepip
[ -e $B/pip ] || ln -s pip3 $B/pip
# agents can't write here: `pip install` falls back to a user install ($PYTHONUSERBASE), and project venvs
# made with --system-site-packages see every package below
rm -f $T/py/lib/python3.13/EXTERNALLY-MANAGED
$T/bin/uv pip install --python $B/python3 --system --break-system-packages --compile-bytecode -r "$D/requirements.txt"

echo "toolbox: Node.js LTS"
V=$($B/python3 -c 'import json, urllib.request; print(next(r["version"] for r in json.load(urllib.request.urlopen("https://nodejs.org/dist/index.json", timeout=60)) if r["lts"]))')
N=node-$V-linux-x64.tar.xz
get "https://nodejs.org/dist/$V/$N" "$W/$N"
get "https://nodejs.org/dist/$V/SHASUMS256.txt" "$W/SHASUMS256.txt"
(cd "$W" && grep " $N\$" SHASUMS256.txt | sha256sum -c -)
mkdir -p $T/node
tar -xJf "$W/$N" -C $T/node --strip-components=1
PATH=$T/node/bin:$PATH npm install -g --no-fund --no-audit --no-update-notifier $(grep -v '^#' "$D/npm.txt")

# what this toolbox was built from: scripts/keep-versions.sh fetches it again when these change
cp "$D/requirements.txt" "$D/npm.txt" $T/
{
	$T/bin/uv --version
	$B/python3 --version
	echo "node $($T/node/bin/node --version)"
	$T/bin/uv pip list --python $B/python3 2>/dev/null
	PATH=$T/node/bin:$PATH npm ls -g --depth=0 2>/dev/null
} > $T/VERSIONS
rm -rf "$W"
echo "toolbox: done"
