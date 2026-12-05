#!/bin/bash
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
. "$ROOT/tools/env.sh"
cd "$ROOT"
pick() {
  for f in "$1/libkfil_ffi.so" "$1/libkfil_ffi.dylib" "$1/kfil_ffi.dll"; do [ -f "$f" ] && { echo "$f"; return; }; done
}
cargo build -p kfil-ffi --lib
cargo build --release -p kfil-ffi
META="$(pick "$CARGO_TARGET_DIR/debug")"
LIB="$(pick "$CARGO_TARGET_DIR/release")"
rm -rf apps/shared/gen
cargo run --release -p kfil-ffi --bin uniffi-bindgen -- generate --library "$META" --language kotlin --out-dir apps/shared/gen --no-format
case "$(uname -s)-$(uname -m)" in
  Linux-aarch64) P=linux-aarch64 ;;
  Linux-x86_64) P=linux-x86-64 ;;
  Darwin-arm64) P=darwin-aarch64 ;;
  Darwin-x86_64) P=darwin-x86-64 ;;
  *) P=win32-x86-64 ;;
esac
mkdir -p "apps/desktop/src/main/resources/$P"
cp "$LIB" "apps/desktop/src/main/resources/$P/"
echo "bindings in apps/shared/gen, native lib in apps/desktop/src/main/resources/$P"
