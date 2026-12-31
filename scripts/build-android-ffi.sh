#!/usr/bin/env bash
set -euo pipefail

: "${ANDROID_NDK_HOME:?set ANDROID_NDK_HOME to Android NDK 28.2.13676358}"
repo_root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$repo_root"
out="${ANDROID_FFI_OUT:-android/app/src/main/jniLibs}"
toolchain="${SIFT_RUST_TOOLCHAIN:-1.89.0}"
features=()
if [ "${SIFT_SEMANTIC:-0}" = "1" ]; then
  toolchain="${SIFT_SEMANTIC_TOOLCHAIN:-stable}"
  features=(--features semantic)
fi
cargo +"$toolchain" ndk -t arm64-v8a -P 30 -o "$out" build --release -p sift-mobile-ffi --no-default-features "${features[@]}"
so="$out/arm64-v8a/libsift_mobile_ffi.so"
strip_bin="$(find "$ANDROID_NDK_HOME/toolchains/llvm/prebuilt" -path '*/bin/llvm-strip' | head -n 1)"
if [ -n "$strip_bin" ]; then "$strip_bin" --strip-unneeded "$so"; fi
if [ "${SIFT_SEMANTIC:-0}" = "1" ]; then
  cxx="$(find "$ANDROID_NDK_HOME/toolchains/llvm/prebuilt" -path '*/sysroot/usr/lib/aarch64-linux-android/libc++_shared.so' | head -n 1)"
  if [ -n "$cxx" ]; then cp "$cxx" "$out/arm64-v8a/libc++_shared.so"; fi
fi
