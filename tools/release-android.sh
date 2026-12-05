#!/bin/bash
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
set -a
. "$HOME/keys/kfil.env"
set +a
"$HOME/android-build/build.sh" "$ROOT/apps" :android:assembleRelease
V=$(grep -oE 'versionName = "[^"]+"' "$ROOT/apps/android/build.gradle.kts" | cut -d'"' -f2)
OUT="$HOME/files_from_claude/apk/kfil"
mkdir -p "$OUT"
rm -f "$OUT"/kfil-*.apk
for f in "$ROOT"/apps/android/build/outputs/apk/release/android-*-release.apk; do
  abi=$(basename "$f" | sed -E 's/android-(.*)-release.apk/\1/')
  cp "$f" "$OUT/kfil-$V-$abi.apk"
done
ls -la "$OUT"
