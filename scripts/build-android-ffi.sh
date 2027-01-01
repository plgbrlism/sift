#!/usr/bin/env bash
set -euo pipefail

: "${ANDROID_NDK_HOME:?set ANDROID_NDK_HOME to Android NDK 28.2.13676358}"
repo_root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$repo_root"
out="${ANDROID_FFI_OUT:-android/app/src/main/jniLibs}"
toolchain="${SIFT_RUST_TOOLCHAIN:-stable}"
cargo +"$toolchain" ndk -t arm64-v8a -P 30 -o "$out" build --release -p sift-mobile-ffi
so="$out/arm64-v8a/libsift_mobile_ffi.so"
strip_bin="$(find "$ANDROID_NDK_HOME/toolchains/llvm/prebuilt" -path '*/bin/llvm-strip' | head -n 1)"
if [ -n "$strip_bin" ]; then "$strip_bin" --strip-unneeded "$so"; fi
rm -f "$out/arm64-v8a/libc++_shared.so"
