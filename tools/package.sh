#!/usr/bin/env bash
# Build a Linux release tarball and checksums.
# Usage: bash tools/package.sh
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | tr -d '\r' | head -1)"
[ -n "$VERSION" ] || { echo "package: cannot read version" >&2; exit 2; }

TARGET_DIR="${CARGO_TARGET_DIR:-target}"
cargo build --release -p ui-cli --offline

PKG="ui-${VERSION}-linux-x86_64"
DIST="$ROOT/dist"
rm -rf "$DIST/$PKG"
mkdir -p "$DIST/$PKG"
cp "$TARGET_DIR/release/ui" "$DIST/$PKG/ui"
cp README.md "$DIST/$PKG/README.md"
cp docs/quickstart.md "$DIST/$PKG/quickstart.md"
mkdir -p "$DIST/$PKG/tools"
cp tools/chat_compat.mjs "$DIST/$PKG/tools/chat_compat.mjs"
chmod +x "$DIST/$PKG/ui"

tar -C "$DIST" -czf "$DIST/$PKG.tar.gz" "$PKG"
( cd "$DIST" && sha256sum "$PKG.tar.gz" > SHA256SUMS )
echo "package: $DIST/$PKG.tar.gz"
echo "checksums: $DIST/SHA256SUMS"
