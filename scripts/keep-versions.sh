# Sourced by run.sh and desktop/install.sh before they build the image.
#
# A rebuild keeps the ArtCraft apps, Blender, the agent CLIs and the agents' toolbox (Python, Node and their
# packages) that are in the current image: they are
# copied out of it once into $KEEP_DIR and handed to the build as named contexts, which replace the
# stages that would download them. So rebuilding the hub (even after changing crates/tools) downloads and
# unpacks nothing. Only the very first build, with no image yet, fetches them.
#
#   UPDATE=1                        fetch the latest stable ArtCraft apps, Blender, agent CLIs and toolbox
#   UPDATE=artcraft,blender,cli,tools   only some of them
# The toolbox is also fetched again when toolbox/requirements.txt or toolbox/npm.txt no longer match the
# lists it was built from.
#
# Usage: keep_versions <runtime> <image>   → fills KEEP_ARGS (build flags); keep_versions_done after a
# successful build forgets the copies that were updated, so the next rebuild keeps the new versions.
KEEP_DIR=${KEEP_DIR:-$HOME/.cache/potato/keep}
KEEP_ARGS=()
KEEP_UPDATED=()

_keep_say() { printf '\033[1;34m==>\033[0m %s\n' "$*"; }
_keep_warn() { printf '\033[1;33mwarning:\033[0m %s\n' "$*" >&2; }

_keep_wants_update() {
	case ",${UPDATE:-}," in *,1,* | *,all,* | *,"$1",*) return 0 ;; esac
	return 1
}

# runtime image stage word label probe path... : one build stage, kept from the image or fetched
# (word: what UPDATE calls it)
_keep_stage() {
	local rt=$1 img=$2 stage=$3 word=$4 label=$5 probe=$6
	shift 6
	local dest="$KEEP_DIR/$stage"
	if _keep_wants_update "$word"; then
		_keep_say "$label: fetching the latest stable release (UPDATE)"
		KEEP_ARGS+=(--build-arg "REFRESH_${stage^^}=$(date +%s)")
		KEEP_UPDATED+=("$dest")
		return
	fi
	if [ ! -e "$dest/$probe" ] && "$rt" image inspect "$img" >/dev/null 2>&1; then
		_keep_say "$label: copying the version in $img out once, so rebuilds keep it"
		local tmp="$dest.tmp" cid ok=1 p
		rm -rf "$tmp" && mkdir -p "$tmp"
		if cid=$("$rt" create "$img" true 2>/dev/null); then
			for p in "$@"; do
				mkdir -p "$tmp$(dirname "$p")"
				"$rt" cp "$cid:$p" "$tmp$(dirname "$p")/" || ok=0
			done
			"$rt" rm "$cid" >/dev/null 2>&1 || true
		else
			ok=0
		fi
		if [ "$ok" = 1 ] && [ -e "$tmp/$probe" ]; then
			rm -rf "$dest" && mv "$tmp" "$dest"
		else
			rm -rf "$tmp"
			_keep_warn "$label: couldn't copy it out of $img; the build will fetch it"
		fi
	fi
	if [ -e "$dest/$probe" ] && ! _keep_current "$stage" "$dest"; then
		_keep_say "$label: what it is built from changed, fetching it again"
		KEEP_ARGS+=(--build-arg "REFRESH_${stage^^}=$(date +%s)")
		KEEP_UPDATED+=("$dest")
	elif [ -e "$dest/$probe" ]; then
		_keep_say "$label: keeping the current version ($dest)"
		KEEP_ARGS+=(--build-context "$stage=$dest")
	else
		_keep_say "$label: none yet, fetching the latest stable release"
	fi
}

# A kept stage still fits unless the files it was built from changed (the toolbox's package lists).
_keep_current() { # stage dest
	[ "$1" = toolbox ] || return 0
	local f
	for f in requirements.txt npm.txt; do
		cmp -s "toolbox/$f" "$2/opt/toolbox/$f" || return 1
	done
}

keep_versions() { # runtime image
	_keep_stage "$1" "$2" artcraft artcraft "ArtCraft apps" opt/artcraft/bin/wordcraft-cli /opt/artcraft
	_keep_stage "$1" "$2" blender blender "Blender" opt/blender/blender /opt/blender
	_keep_stage "$1" "$2" agentcli cli "Agent CLIs" opt/agents/claude /opt/agents /opt/freebuff
	_keep_stage "$1" "$2" toolbox tools "Agent toolbox" opt/toolbox/py/bin/python3 /opt/toolbox
}

keep_versions_done() {
	local d
	for d in "${KEEP_UPDATED[@]}"; do rm -rf "$d"; done
}
