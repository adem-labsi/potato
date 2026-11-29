#!/bin/sh
# apt-get install that works on networks where plain HTTP (port 80) or some Debian mirrors are blocked.
#
# Tries each mirror in $APT_MIRRORS over HTTPS until `apt-get update` fully succeeds. Debian base images
# ship without CA certificates, so the first update can't verify TLS; that's safe because apt verifies
# every package against Debian's signed InRelease files (Signed-By keyring), not TLS. After
# ca-certificates is installed, later apt runs verify TLS normally.
#
#   apt-install.sh pkg1 pkg2 …        (APT_MIRRORS="https://a https://b" to override)
set -eu
MIRRORS=${APT_MIRRORS:-"https://cdn-aws.deb.debian.org https://debian.mirror.garr.it https://deb.debian.org http://deb.debian.org"}
SRC=/etc/apt/sources.list.d/debian.sources
OPTS="-o Acquire::Retries=3 -o Acquire::http::Timeout=20 -o Acquire::https::Timeout=20"
[ -d /etc/ssl/certs ] && [ -n "$(ls -A /etc/ssl/certs 2>/dev/null)" ] || OPTS="$OPTS -o Acquire::https::Verify-Peer=false"

ok=
for m in $MIRRORS; do
	sed -i -E "s#^URIs: [a-z]+://[^ ]+/debian-security\$#URIs: $m/debian-security#; s#^URIs: [a-z]+://[^ ]+/debian\$#URIs: $m/debian#" "$SRC"
	echo "apt-install: trying $m"
	# shellcheck disable=SC2086
	if apt-get $OPTS update --error-on=any >/tmp/apt-update.log 2>&1; then
		ok=$m
		break
	fi
	tail -3 /tmp/apt-update.log
done
[ -n "$ok" ] || { echo "apt-install: no Debian mirror reachable (set APT_MIRRORS)"; exit 1; }
echo "apt-install: using $ok"
# shellcheck disable=SC2086
DEBIAN_FRONTEND=noninteractive apt-get $OPTS install -y --no-install-recommends "$@"
rm -rf /var/lib/apt/lists/* /tmp/apt-update.log
