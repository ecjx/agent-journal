#!/usr/bin/env bash
# Builds the binaries from this checkout, then installs them into a git repository with install.sh.
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"

if [ $# -lt 1 ]; then
    echo "usage: deploy.sh <repository> [--machine NAME] [--claude] [--codex]" >&2
    exit 2
fi
repo="$1"
shift

"$here/build.sh"
exec "$here/install.sh" "$repo" --from "$here/dist" "$@"
