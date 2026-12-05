#!/bin/bash
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
BASE=https://github.com/FAISEL95595/kfil/releases/download/models-v1
for d in "$ROOT/apps/desktop/resources/common/models" "$ROOT/apps/android/src/main/assets/models"; do
  mkdir -p "$d"
  for f in mobilenetv2-12.onnx mobilenetv2-12.onnx.json; do
    [ -s "$d/$f" ] || curl -sSfL -o "$d/$f" "$BASE/$f"
  done
done
echo "models ready"
