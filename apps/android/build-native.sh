#!/bin/bash
# Cross-compile the Rust FFI library for Android ABIs and place it into jniLibs.
# Usage: apps/android/build-native.sh [arm64-v8a] [x86_64] [armeabi-v7a] | all
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
cd "$ROOT"
export PATH="$HOME/.cargo/bin:$PATH"

ANDROID_SDK="${ANDROID_HOME:-${ANDROID_SDK_ROOT:-$HOME/Library/Android/sdk}}"
NDK="${ANDROID_NDK_HOME:-}"
if [ -z "$NDK" ]; then
    NDK="$(ls -d "$ANDROID_SDK/ndk/"* 2>/dev/null | sort -V | tail -n 1 || true)"
fi
if [ -z "$NDK" ] || [ ! -d "$NDK/toolchains/llvm/prebuilt" ]; then
    echo "Android NDK not found; set ANDROID_NDK_HOME or install an NDK via sdkmanager" >&2
    exit 1
fi
TOOLCHAIN="$(ls -d "$NDK"/toolchains/llvm/prebuilt/*/bin | head -n 1)"
JNI_DIR="$ROOT/apps/android/LiteMD/app/src/main/jniLibs"
API_LEVEL="${ANDROID_API_LEVEL:-26}"

if [ "$#" -eq 0 ]; then
    set -- arm64-v8a
fi

build_abi() {
    case "$1" in
        arm64-v8a)
            TRIPLE="aarch64-linux-android"
            CLANG="aarch64-linux-android${API_LEVEL}-clang"
            export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$TOOLCHAIN/$CLANG"
            ;;
        x86_64)
            TRIPLE="x86_64-linux-android"
            CLANG="x86_64-linux-android${API_LEVEL}-clang"
            export CARGO_TARGET_X86_64_LINUX_ANDROID_LINKER="$TOOLCHAIN/$CLANG"
            ;;
        armeabi-v7a)
            TRIPLE="armv7-linux-androideabi"
            CLANG="armv7a-linux-androideabi${API_LEVEL}-clang"
            export CARGO_TARGET_ARMV7_LINUX_ANDROIDEABI_LINKER="$TOOLCHAIN/$CLANG"
            ;;
        *)
            echo "Unsupported ABI: $1" >&2
            exit 1
            ;;
    esac

    # ring/cc-rs 交叉编译 C 与汇编时需要显式指向 NDK 工具链；仅设置链接器不够。
    ENV_TRIPLE="${TRIPLE//-/_}"
    export "CC_${ENV_TRIPLE}=$TOOLCHAIN/$CLANG"
    export "CXX_${ENV_TRIPLE}=$TOOLCHAIN/${CLANG}++"
    export "AR_${ENV_TRIPLE}=$TOOLCHAIN/llvm-ar"
    export "RANLIB_${ENV_TRIPLE}=$TOOLCHAIN/llvm-ranlib"

    echo "Building litemd-ffi for $1 ($TRIPLE)..."
    cargo build -p litemd-ffi --target "$TRIPLE" --release
    mkdir -p "$JNI_DIR/$1"
    cp "$ROOT/target/$TRIPLE/release/liblitemd_ffi.so" "$JNI_DIR/$1/liblitemd_ffi.so"
    "$TOOLCHAIN/llvm-strip" --strip-unneeded "$JNI_DIR/$1/liblitemd_ffi.so"
}

for abi in "$@"; do
    if [ "$abi" = "all" ]; then
        for each in arm64-v8a x86_64 armeabi-v7a; do
            build_abi "$each"
        done
    else
        build_abi "$abi"
    fi
done

echo "Android native libraries updated in $JNI_DIR"
