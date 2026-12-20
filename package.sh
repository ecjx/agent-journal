#!/usr/bin/env bash
# Packs build.sh's dist/ into release/: the archive, and the install.sh that downloads and checks it.
set -euo pipefail

cd "$(dirname "$0")"

if [ $# -ne 1 ]; then
    echo "usage: package.sh <version>" >&2
    exit 2
fi
readonly VERSION="$1"
readonly ARCHIVE="agent-journal-$VERSION.tar.gz"

mkdir -p release
rm -f release/*
# ustar stores no extended attributes, which other OSes' tar would warn about; hard links stay links.
COPYFILE_DISABLE=1 tar --format ustar -czf "release/$ARCHIVE" -C dist macos linux windows
if command -v sha256sum >/dev/null; then
    sha="$(sha256sum "release/$ARCHIVE" | cut -d ' ' -f 1)"
else
    sha="$(shasum -a 256 "release/$ARCHIVE" | cut -d ' ' -f 1)"
fi
sed -e "s/@VERSION@/$VERSION/" -e "s/@ARCHIVE_SHA256@/$sha/" install.sh >release/install.sh
chmod +x release/install.sh
ls -l release
