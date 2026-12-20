#!/usr/bin/env bash
# Installs the journal into a git repository: the nine binaries, the ignore and attribute rules,
# then this machine's setup. A release's copy downloads its own archive; --from takes a build's dist/.
set -euo pipefail

# package.sh fills these in for a release.
readonly VERSION="@VERSION@"
readonly ARCHIVE_SHA256="@ARCHIVE_SHA256@"
readonly RELEASES="${AGENT_JOURNAL_RELEASES:-https://github.com/ecjx/agent-journal/releases/download}"
readonly ATTRIBUTES_MARK="# agent-journal"
readonly IGNORE_MARK="# agent-journal tracked files"

fail() {
    echo "install.sh: $*" >&2
    exit 1
}

usage() {
    echo "usage: install.sh <repository> [--from DIST] [--machine NAME] [--claude] [--codex]" >&2
    exit 2
}

sha256() {
    if command -v sha256sum >/dev/null; then
        sha256sum "$1" | cut -d ' ' -f 1
    elif command -v shasum >/dev/null; then
        shasum -a 256 "$1" | cut -d ' ' -f 1
    else
        fail "neither sha256sum nor shasum is installed to check the download"
    fi
}

require_trackable() {
    if git -C "$repo" check-ignore --quiet --no-index -- "$1"; then
        fail "git ignores $1; adjust the repository's ignore rules"
    else
        [ "$?" -eq 1 ] || exit 1
    fi
}

[ $# -ge 1 ] || usage
repo="$(git -C "$1" rev-parse --show-toplevel)" || fail "$1 is not inside a git repository"
shift
dist=""
setup_args=()
while [ $# -gt 0 ]; do
    case "$1" in
    --from)
        [ $# -ge 2 ] || usage
        dist="$2"
        shift 2
        ;;
    *)
        setup_args+=("$1")
        shift
        ;;
    esac
done

case "$(uname -s)" in
Darwin) os=macos exe="" ;;
Linux)
    [ "$(uname -m)" = x86_64 ] || fail "the Linux binary is x86_64 only"
    os=linux exe=""
    ;;
MINGW* | MSYS* | CYGWIN*) os=windows exe=".exe" ;;
*) fail "no binary for $(uname -s): macOS, Linux and Windows (Git Bash) are supported" ;;
esac

require_trackable .journal/

if [ -z "$dist" ]; then
    case "$VERSION" in
    @*) fail "this copy is not from a release: download install.sh from https://github.com/ecjx/agent-journal/releases, or pass --from with build.sh's dist/" ;;
    esac
    command -v curl >/dev/null || fail "curl is missing"
    work="$(mktemp -d)"
    trap 'rm -r "$work"' EXIT
    archive="agent-journal-$VERSION.tar.gz"
    curl -fsSL -o "$work/$archive" "$RELEASES/v$VERSION/$archive"
    [ "$(sha256 "$work/$archive")" = "$ARCHIVE_SHA256" ] ||
        fail "$archive does not match the checksum this install.sh was released with; nothing was installed"
    dist="$work/dist"
    mkdir "$dist"
    tar -xzf "$work/$archive" -C "$dist"
fi

for target in macos linux windows; do
    mkdir -p "$repo/.journal/bin/$target"
    cp -f "$dist/$target/"* "$repo/.journal/bin/$target/"
done
ignore="$repo/.journal/.gitignore"
if [ ! -f "$ignore" ] || ! grep -qxF "$IGNORE_MARK" "$ignore"; then
    if [ -s "$ignore" ] && [ -n "$(tail -c 1 "$ignore")" ]; then
        echo >>"$ignore"
    fi
    cat >>"$ignore" <<EOF
$IGNORE_MARK
!/bin/
!/bin/**
!/db/
!/db/*/
!/db/*/*.db
/cache/
*.db-journal
EOF
fi
require_trackable .journal/.gitignore
for file in "$repo"/.journal/bin/*/*; do
    require_trackable "${file#"$repo"/}"
done
require_trackable .journal/db/cache/example-00000000.db

attributes="$repo/.gitattributes"
if ! grep -qxF "$ATTRIBUTES_MARK" "$attributes" 2>/dev/null; then
    if [ -s "$attributes" ] && [ -n "$(tail -c 1 "$attributes")" ]; then
        echo >>"$attributes"
    fi
    cat >>"$attributes" <<EOF
$ATTRIBUTES_MARK
.journal/bin/** binary
.journal/db/**/*.db -text -merge diff=agent-journal
EOF
fi

cd "$repo"
# The empty-array form keeps macOS's bash 3.2 from calling an empty array unbound.
"./.journal/bin/$os/journal$exe" setup ${setup_args[@]+"${setup_args[@]}"}
