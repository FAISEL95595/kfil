if [ -d /data/rust/cargo ]; then
  export RUSTUP_HOME=/data/rust/rustup
  export CARGO_HOME=/data/rust/cargo
  export PATH=/data/rust/cargo/bin:$PATH
  export CARGO_TARGET_DIR=/data/kfil-build/target
fi
if [ -d "$HOME/android-sdk" ]; then
  export ANDROID_HOME=$HOME/android-sdk
fi
if [ -d /usr/lib/jvm/java-21-openjdk-arm64 ]; then
  export JAVA_HOME=/usr/lib/jvm/java-21-openjdk-arm64
fi
if [ -d /data/gradle ]; then
  export GRADLE_USER_HOME=/data/gradle
fi
export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)/target}
