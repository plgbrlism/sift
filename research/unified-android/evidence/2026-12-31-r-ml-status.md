# R-ML Android ML Spike Status

Date: 2026-12-31
Branch: `work/r-ml` (from `research/unified-android` at `e523d29`)
Status: Spike code builds for Android arm64 and host tests pass. **All device gates remain unpassed.** No real Android device is attached (`adb devices` returns empty).

## Gates

| Gate | Status | Evidence |
|---|---|---|
| G-ONNX | Unpassed | Android arm64 `.so` and APK build; no real Android arm64 device inference result. Host smoke is not a device result. |
| G-USEARCH | Unpassed | Android arm64 build contains `usearch`/`numkong`; no device search result. Host probe passes. |
| G-MEMORY | Unpassed | No device peak-memory or stability result. |
| G-DECODE | Unpassed | No device HEIC/AVIF decode result. API 30 AVIF is not guaranteed by Android 12+ platform support. |
| G-VIDEO | Unpassed | No device video frame extraction result. |
| G-LICENSE | Unpassed | `apple-amlr` remains research-only; no written release determination. |

## Source review evidence

- MobileCLIP2-S2 HF revision `5ee5cc157edb6159c20e8d72b14a1a59feea3310`, license `apple-amlr`.
- Required 9 files: 404,816,488 bytes (386.06 MiB). Vision weights 145,899,398 bytes.
- S0 required 9 files: 305,503,819 bytes. Explicit-only model id.
- `ort` and `ort-sys` 2.0.0-rc.15 require Rust 1.92. Current `semantic` feature also pulled `hf-hub`/`sysinfo 0.39.6` (Rust 1.95). Split `model-fetch` feature added so Android semantic builds omit `hf-hub`.
- `ort-sys` only Android arm64 dist is `aarch64-linux-android+nnapi` (ONNX Runtime 1.31.0), build-time download; static archive `libonnxruntime.a` (132,431,784 bytes extracted).
- `usearch` build.rs has explicit Android branch; `numkong` supports aarch64 NEON.
- Core Android compile blocker fixed: OS `trash` crate/module excluded on Android with fail-closed stub.
- `cargo +1.89.0 check --locked --features semantic -p sift-media-core` fails with `ort` 1.92 and `sysinfo` 1.95 requirement. Stable 1.101 is used for semantic builds.
- `cargo +1.89.0 check --locked -p sift-mobile-ffi` (default features) passes. Semantic remains Rust 1.92+.

## Host evidence (not a device gate)

Commands and results, 2026-12-31:

```text
cargo test --locked -p sift-mobile-ffi
3 passed; 0 failed

cargo test --locked -p sift-mobile-ffi --features ml-spike --test spike_policy
5 passed; 0 failed (with S2/S0 paths and real media env)

cargo check --locked -p sift-media --features semantic
Finished dev

cargo check --locked -p sift-media-core --features semantic
Finished dev

cargo clippy --locked -p sift-mobile-ffi --all-targets -- -D warnings
Finished dev

cargo clippy --locked -p sift-mobile-ffi --features ml-spike --all-targets -- -D warnings
Finished dev

cargo test --locked -p sift-media-core
106 passed; 0 failed
```

Host S2 smoke, debug build on this Linux x86_64 laptop, 9 real images (6 JPEG + 3 frames extracted from a real 47 s MP4):

```text
model load: 384 ms
embedding: decode 32,725 ms; inference 1,732 ms; total 34,457 ms
vectors: 9; dimension 512; norms 0.99999994 to 1.00000012
VmHWM after load: 239,260 KiB
VmHWM after embed: 434,116 KiB
```

The host smoke used `cargo test` debug build and shared CPU. It verifies the model manifest, S2 loading, 512-dim unit vectors, and S0 explicit-only behavior. It does not satisfy `G-ONNX` or `G-MEMORY`.

Host usearch probe (1000 vectors, 512 dim, F16 cosine, 50 queries, k=10):

```text
build_ms: 173
search_avg_us: 173.1
recall_at_k: 1.0
top1_self: 50 / 50
search_errors: 0
memory_usage_bytes: 16,786,688
save/load ok: true
hardware_acceleration_available: serial, haswell
```

Host-only; not `G-USEARCH`.

## Android arm64 build evidence

Toolchain: JDK 17 (`/tmp/opencode/jdk17`), Android SDK platform 36 / build-tools 36.0.0, NDK 28.2.13676358, cargo-ndk 4.1.2, Rust 1.101.

```text
./scripts/android-ml-spike.sh
cargo ndk -t arm64-v8a -P 30 ... build --release -p sift-mobile-ffi --features ml-spike
Finished release profile
BUILD SUCCESSFUL (app-debug.apk and app-debug-androidTest.apk)

app-debug.apk: 35 MB (clean build), package app.sift.android, minSdk 30, targetSdk 36,
compileSdk 36, native-code arm64-v8a
aapt2 dump permissions: no permissions (no INTERNET)
APK model scan: no .onnx, model_config, tokenizer.json, or MobileCLIP files
APK native entries:
  lib/arm64-v8a/libc++_shared.so       1,253,544 bytes
  lib/arm64-v8a/libsift_mobile_ffi.so 31,850,128 bytes
libsift_mobile_ffi.so ELF LOAD alignment: 0x4000 (16 KiB)
```

`app-debug.apk` SHA-256: `c63cdd72a4b9580a589b5c4e522e9d009cc6eff02116cf8359310426f62b20c3`
`app-debug.apk` size: 35,835,547 bytes; test APK SHA-256: `3ed8fb38ea57a61762be9c983b22ed6f296f3590bea5bbf34d09252125a6996e`
`libsift_mobile_ffi.so` SHA-256: `3d450c62ac14f4315ec004ba5ad7221b9c7f8e454a8de90a22911ce61143ae5f`

Android Kotlin compile with AGP 9.5.1 built-in Kotlin:

```text
./gradlew :app:compileDebugKotlin :app:compileDebugAndroidTestKotlin
BUILD SUCCESSFUL
```

## Fixtures and local import

`scripts/make-ml-spike-fixtures.sh` generated under `/tmp/opencode/sift-ml-fixtures/media` (outside git):
8 JPEG, 1 HEIC, 1 AVIF, and MP4/MOV/3GP/MKV/WebM clips. `ffprobe` confirmed H.264 in MP4/MOV/3GP/MKV and VP9 in WebM.

Model manifest pins exact SHA-256 and byte sizes for S2 and S0. Import rejects partial, wrong, extra, and cross-model folders. `S0FallbackTest` asserts:
- S0 folder fails validation and session creation when model id is omitted or empty (default S2).
- Explicit S0 id validates and loads with `model_id=S0`.
- Explicit S2 id validates with `model_id=S2`.

No model weights were added to git, APK, or release assets.

## Blocked on real device

The following need a real Android arm64 device (API 30+ tier and current Android tier):

- Install `android/app/build/outputs/apk/debug/app-debug.apk` and the test APK.
- Stage fixtures from `/tmp/opencode/sift-ml-fixtures` into `/sdcard/Android/data/app.sift.android/files/sift-fixtures/`.
- Run `adb shell am instrument -w -e durationSec 1800 app.sift.android.test/androidx.test.runner.AndroidJUnitRunner` with airplane mode enabled.
- Pull `/sdcard/Android/data/app.sift.android/files/reports/`.
- Record S2 latency, peak PSS/VmHWM, 30-minute soak, HEIC/AVIF decode, video formats, and usearch results.
- Keep `G-ONNX`, `G-USEARCH`, `G-MEMORY`, `G-DECODE`, `G-VIDEO`, and `G-LICENSE` unpassed until those results and the written license determination exist.
