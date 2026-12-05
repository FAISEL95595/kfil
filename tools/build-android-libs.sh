#!/bin/bash
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
. "$ROOT/tools/env.sh"
NDK="${ANDROID_NDK:-$(ls -d $ANDROID_HOME/ndk/* | sort -V | tail -1)}"
PRE="$NDK/toolchains/llvm/prebuilt/linux-x86_64"
SYSROOT="$PRE/sysroot"
RES="$(ls -d $PRE/lib/clang/* | sort -V | tail -1)"
API=24
OUT="$ROOT/apps/android/src/main/jniLibs"
WRAP="$CARGO_TARGET_DIR/ndk-wrappers"
mkdir -p "$WRAP"
TARGETS="${*:-aarch64-linux-android armv7-linux-androideabi x86_64-linux-android}"
for T in $TARGETS; do
  case "$T" in
    aarch64-linux-android) ABI=arm64-v8a; TRIPLE=aarch64-linux-android$API ;;
    armv7-linux-androideabi) ABI=armeabi-v7a; TRIPLE="armv7a-linux-androideabi$API -march=armv7-a -mfpu=neon -mfloat-abi=softfp -mthumb" ;;
    x86_64-linux-android) ABI=x86_64; TRIPLE=x86_64-linux-android$API ;;
  esac
  if command -v clang >/dev/null && [ "$(uname -m)" != "x86_64" -o ! -x "$PRE/bin/clang" ]; then
    AR=llvm-ar; command -v llvm-ar >/dev/null || AR=$(ls /usr/bin/llvm-ar-* | sort -V | tail -1)
    cat > "$WRAP/$T-cc" <<WEOF
#!/bin/bash
for a in "\$@"; do
  if [ "\$a" = "-c" ] || [ "\$a" = "-E" ] || [ "\$a" = "-S" ]; then
    exec clang --target=$TRIPLE --sysroot=$SYSROOT "\$@"
  fi
done
exec clang --target=$TRIPLE --sysroot=$SYSROOT -resource-dir=$RES -fuse-ld=lld "\$@"
WEOF
  else
    AR="$PRE/bin/llvm-ar"
    printf '#!/bin/sh\nexec %s "$@"\n' "$PRE/bin/clang --target=$TRIPLE" > "$WRAP/$T-cc"
  fi
  chmod +x "$WRAP/$T-cc"
  U=$(echo "$T" | tr 'a-z-' 'A-Z_')
  L=$(echo "$T" | tr '-' '_')
  export CARGO_TARGET_${U}_LINKER="$WRAP/$T-cc"
  export CC_${L}="$WRAP/$T-cc"
  export AR_${L}="$AR"
  export CFLAGS_${L}="-O2"
  cargo build --release -p kfil-ffi --lib --target "$T"
  mkdir -p "$OUT/$ABI"
  cp "$CARGO_TARGET_DIR/$T/release/libkfil_ffi.so" "$OUT/$ABI/"
  echo "built $ABI"
done
