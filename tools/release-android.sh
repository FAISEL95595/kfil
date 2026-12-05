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
cp "$ROOT/apps/android/build/outputs/apk/release/android-release.apk" "$OUT/kfil-$V.apk"
ls -t "$OUT"/*.apk | tail -n +3 | xargs -r rm -f
echo "$OUT/kfil-$V.apk"
