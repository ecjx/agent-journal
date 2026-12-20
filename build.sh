#!/usr/bin/env bash
# Builds the nine binaries into dist/: journal, read and search for macOS, Linux and Windows.
set -euo pipefail

readonly ZIGBUILD="cargo-zigbuild@0.25.1"
readonly ZIG="ziglang==0.17.1"
readonly TOOLS=(journal read search)

cd "$(dirname "$0")"

fail() {
    echo "build.sh: $*" >&2
    exit 1
}

[ "$(uname -s)" = Darwin ] || fail "the macOS binaries are built on a Mac; run this there"
command -v cargo >/dev/null || fail "cargo is missing: install Rust from https://rustup.rs"
command -v lipo >/dev/null || fail "lipo is missing: install the Xcode command line tools (xcode-select --install)"
command -v uvx >/dev/null || fail "uvx is missing: install uv (https://docs.astral.sh/uv/), which fetches the Linux and Windows cross-compiler"

cargo build --release --locked --target aarch64-apple-darwin
cargo build --release --locked --target x86_64-apple-darwin
uvx --with "$ZIG" "$ZIGBUILD" zigbuild --release --locked --target x86_64-unknown-linux-musl
uvx --with "$ZIG" "$ZIGBUILD" zigbuild --release --locked --target x86_64-pc-windows-gnu

mkdir -p dist/macos dist/linux dist/windows
lipo -create -output dist/macos/journal \
    target/aarch64-apple-darwin/release/journal \
    target/x86_64-apple-darwin/release/journal
cp -f target/x86_64-unknown-linux-musl/release/journal dist/linux/journal
cp -f target/x86_64-pc-windows-gnu/release/journal.exe dist/windows/journal.exe

# One binary per OS runs the tool its file is named for, so the three files are hard links of it.
for tool in "${TOOLS[@]}"; do
    [ "$tool" = journal ] && continue
    ln -f dist/macos/journal "dist/macos/$tool"
    ln -f dist/linux/journal "dist/linux/$tool"
    ln -f dist/windows/journal.exe "dist/windows/$tool.exe"
done
ls -l dist/*/*
