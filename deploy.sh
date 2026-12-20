#!/usr/bin/env bash
# Deploys the journal into a git repository: the nine binaries, the selected skills,
# the ignore and attribute rules, then this machine's setup (README.md, "Deploy").
set -euo pipefail

readonly ATTRIBUTES_MARK="# agent-journal"
readonly IGNORE_MARK="# agent-journal tracked files"

here="$(cd "$(dirname "$0")" && pwd)"

if [ $# -lt 1 ]; then
    echo "usage: deploy.sh <repository> [--machine NAME] [--claude] [--codex]" >&2
    exit 2
fi
repo="$(git -C "$1" rev-parse --show-toplevel)"
shift

require_trackable() {
    if git -C "$repo" check-ignore --quiet --no-index -- "$1"; then
        echo "deploy.sh: git ignores $1; adjust the repository's ignore rules" >&2
        exit 1
    else
        [ "$?" -eq 1 ] || exit 1
    fi
}

require_trackable .journal/

"$here/build.sh"

for os in macos linux windows; do
    mkdir -p "$repo/.journal/bin/$os"
    cp -f "$here/dist/$os/"* "$repo/.journal/bin/$os/"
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
./.journal/bin/macos/journal setup "$@"
