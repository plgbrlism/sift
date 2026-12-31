# Build, Packaging, and Release

Status: Draft. The Android identity, local model import, no-INTERNET rule, S2 default, and legacy reset are **Accepted** (2026-12-31). Build and distribution details remain **Proposed** and depend on the gates below.

## Gate first

Do not promise an Android release or F-Droid listing before these checks have recorded results on real builders.

| Gate | Check | Pass condition | Failure action |
|---|---|---|---|
| G-NDK | Rust core cross-build for `aarch64-linux-android` with NDK | `cargo-ndk` / cargo build succeeds with MSRV 1.89 or the chosen 1.0 MSRV | Fix cross-build before UI work |
| G-FFI | JNI library loads in an Android app | App calls `hello`, opens a fixture library, and gets a plan summary | Keep bridge work in a spike branch; do not merge UI that depends on it |
| G-STORAGE | Android primary shared storage and Termux state behavior | Lock, rename, fsync, recovery, and SQLite cache tests pass on both. Portable JSON/JSONL is already authoritative. | Keep JSON/JSONL authority; use a surface-local SQLite cache. Do not change the authority model. |
| G-ONNX | Real Android arm64 validation of MobileCLIP2-S2 | S2 runs through `open_clip_inference`, `ort`, and ONNX Runtime on API 30+ hardware, with recorded latency, peak memory, and stability, and without runtime download | Do not enable Android semantic mode. S0 is not a silent fallback. Change scope only by owner decision. |
| G-USEARCH | Android arm64 `usearch` | Index build and search work in a device test | Use a compatible replacement behind the same model, or disable semantic mode |
| G-FDROID | F-Droid buildserver and policy | Rebuild from tag succeeds without network during build and produces a valid APK under F-Droid policy | Ship GitHub releases first; keep F-Droid as a target |
| G-LICENSE | MobileCLIP2 weights and derivatives, ONNX Runtime, native libraries, and notices | Written check shows the release is permitted; MobileCLIP2 research-only limits are respected; no model files are bundled | Block MobileCLIP2 integration in release builds until resolved |
| G-DEVICE | Real device matrix | Date plan, apply, undo, one-by-one, and cleanup pass on required devices | Do not tag 1.0 |

The current repo does not have an Android module. These gates are the first build tasks, not assumptions.

## Target repository layout

```text
Cargo.toml                         Rust workspace
Cargo.lock
crates/
  sift-media-core/                 Shared Rust engine
  sift-media/                      CLI
  sift-mobile-ffi/                 JNI cdylib and JSON protocol (new)
android/
  settings.gradle.kts
  build.gradle.kts
  gradle.properties
  gradle/
    libs.versions.toml
    wrapper/
  app/
    build.gradle.kts
    src/main/AndroidManifest.xml
    src/main/kotlin/...            Compose and Android platform code
    src/main/res/...               Resources, icons, M3 theme assets
    src/test/...                   Kotlin unit tests
    src/androidTest/...            Instrumented tests
  README.md                        Android build notes
research/unified-android/          This planning tree; remove or move after 1.0 planning closes
```

- Do not keep a long-lived GUI branch. The Android module lives in the main tree after the research plan is accepted.
- `research/unified-android/` is on the research branch only. When the plan is accepted, move the stable design into `docs/` in a normal docs change. Do not leave stale planning text as product documentation.

## Versions from the reference checkout

Photo Sorter uses:

| Item | Version |
|---|---|
| Gradle wrapper | 9.9.0 |
| Android Gradle Plugin | 9.5.1 |
| Kotlin | 2.4.21 |
| Compose BOM | 2026.02.01 |
| Activity Compose | 1.13.0 |
| Lifecycle | 2.9.4 |
| Navigation Compose | 2.9.5 |
| Kotlin serialization | 1.9.0 |
| Coroutines | 1.10.2 |
| AndroidX ExifInterface | 1.3.7 |
| compileSdk / targetSdk | 36 |
| minSdk | 30 |
| JDK | 17 |

Use these as candidates, not as automatic choices. Check compatibility with the Rust build tools and F-Droid buildserver. Pin all versions in `gradle/libs.versions.toml`, Gradle wrapper, and Cargo.lock.

- The Android app compiles with JDK 17 as in Photo Sorter.
- The Rust workspace MSRV is 1.89. Confirm every new Android dependency and FFI crate builds with it, or agree to raise the MSRV in a normal release decision.
- Verify that the chosen Compose Material 3 version has the Material 3 Expressive components used in [10-android-ux.md](10-android-ux.md). Do not copy API names from blog posts.

### Verified UI shell pin (2026-12-31)

The reference BOM `2026.02.01` pins Material 3 `1.4.0`, which has no Expressive APIs. The UI shell uses BOM `2026.12.00`:

| Item | Pin |
|---|---|
| Compose BOM | `2026.12.00` (Compose `1.13.1`, Material 3 `1.5.0`, adaptive `1.3.0`) |
| Android Gradle Plugin | `9.5.1` |
| Kotlin | `2.4.21` with AGP 9 built-in Kotlin |
| Gradle wrapper | `9.9.0` |
| compileSdk | `37` with `compileSdkMinor = 1` |
| targetSdk | `36` |
| JDK | `17` |
| Compose tests | Robolectric `4.18.1`, API 35 |

Compose `1.13.1` AAR metadata requires compileSdk 37.1. Material 3 `1.5.0` requires compileSdk 37 and AGP 9.1.0. See [17-android-screen-spec.md](17-android-screen-spec.md) for API evidence and test results.

## Android module details

- Application ID: `app.sift.android` (accepted 2026-12-31). Do not reuse `com.atanu.photosorter`; the combined app is a separate product.
- App label: `sift`.
- ABI: `arm64-v8a` for 1.0. Add x86_64 only if emulator builds need it; do not ship emulator ABI in the phone APK. S2 must still pass real arm64 validation before semantic mode ships.
- Minimum SDK: 30. Photo Sorter uses 30. Android 11 is the floor for broad storage access and current support.
- Permissions:
  - `MANAGE_EXTERNAL_STORAGE`
  - `FOREGROUND_SERVICE`
  - `FOREGROUND_SERVICE_SPECIAL_USE`
  - `POST_NOTIFICATIONS`
  - `WAKE_LOCK`
  - No `INTERNET` permission in 1.0. Android model files come from explicit local import only. There is no in-app downloader.

- Use `android:allowBackup="false"` as Photo Sorter does. Library state belongs in the library, not in Android backup.
- Do not lock screen orientation.
- Use a foreground service type with a declared subtype description.
- Deep links and file intents are not in 1.0.

### Native library packaging

- Build `libsift_mobile_ffi.so` for `aarch64-linux-android`.
- Place the built library into the APK via Gradle task or `jniLibs` generated source folder.
- Add `pickFirst` only if a verified duplicate exists. Prefer no duplicate native libraries.
- Keep debug symbols in a separate unstripped output for crash diagnosis. Do not publish private symbols in the APK.
- Strip release `.so` files with the NDK strip tool.
- Use 16 KB page alignment if the selected Android target and device requirements demand it. Verify on the chosen NDK and native libraries.

### R8 and JNI

- Add keep rules for Kotlin classes and methods referenced by JNI names.
- If a JNI callback interface is passed from Kotlin, keep its method names and signature.
- Test a minified release build on a device. A debug-only JNI success is not a release result.

## CI pipeline

Keep the existing Rust CI jobs and add Android jobs after the gates pass.

### Existing Rust CI

Current `.github/workflows/ci.yml` runs:

- fmt check, generated CLI docs check, clippy, tests, release build
- semantic feature tests on Linux and Windows
- smoke tests on Unix and Windows
- MSRV 1.89 job

1.0 must keep these jobs green. Update tests for the accepted CLI changes and new plan/state formats. Do not keep old state compatibility as a test goal; there is no legacy bridge.

### New Android CI job

On pull requests and main:

1. Checkout the repository and submodules.
2. Install Rust stable (or the pinned toolchain) and add target `aarch64-linux-android`.
3. Install Rust Android NDK and set `ANDROID_NDK_HOME`.
4. Install `cargo-ndk` at a pinned version, or run a checked-in build script.
5. Run `cargo test --workspace` and clippy.
6. Build `sift-mobile-ffi` for Android arm64 with release profile.
7. Run Gradle wrapper tests, lint, and `assembleDebug`.
8. Run JVM contract tests with the native library if the host can load it for protocol tests.
9. Upload the debug APK as an artifact, not a release.
10. Run `cargo ndk` and Gradle in a job with a pinned JDK 17 and Android SDK 36.

A nightly or manual job should run a device/emulator smoke test when a runner is available. Do not claim device testing from a compile-only job.

### Release tag job

On `v*` tags:

1. Validate that Cargo workspace version, Android `versionName`, and tag match.
2. Build the CLI archives on all supported targets as today.
3. Build the signed Android release APK for arm64.
4. Run the semantic feature build and Android semantic gate if semantics are enabled for the release.
5. Produce SHA256SUMS, sign checksums with Sigstore cosign, and upload artifacts to the draft GitHub release.
6. Publish release notes with the reset warning, no-legacy-bridge rule, and state-format changes.
7. Do not publish a release when a required gate is open.

## Signing

- GitHub release APK: generate a repository release keystore outside git. Store it and passwords as GitHub Actions secrets. Add a documented key rotation plan.
- F-Droid: F-Droid signs its own build. A user cannot replace a GitHub-signed APK with an F-Droid-signed APK without uninstall.
- Because library state is in shared storage, uninstall/reinstall keeps library plans, journal, and undo. App-private cache and imports are lost. Document this before release.
- Version code must increase for every release. Derive it from a checked-in value or a deterministic formula. Do not use wall-clock time.

## F-Droid requirements and gates

F-Droid is a target, pending dependency and build-policy verification. GitHub releases can come first. No gate has passed.

Verification check 2026-12-31: **blocked**; see [references/g-fdroid-report.md](references/g-fdroid-report.md). The branch tested had no Android app or JNI crate. The current semantic build also uses a build-time ONNX Runtime download and requires Rust 1.92 against the 1.89 workspace MSRV. Ship GitHub releases first. Add no F-Droid recipe until a no-network build and recipe test exist.

F-Droid builds from source in an isolated throwaway VM. The official docs do not state a global build-time no-network rule, and current Rust recipes use network for toolchains and dependencies. The sift G-FDROID rule requires a no-network build, so it is stricter than the documented F-Droid rule.

The project must verify:

1. Rust toolchain and `cargo-ndk` are available in the F-Droid build environment.
2. `ort`/ONNX Runtime and `usearch` do not need build-time downloads or disallowed prebuilt binaries. Current `open_clip_inference` with `download-binaries` is likely to need change for a no-network build. Do not submit until there is a build recipe.
3. The app has no proprietary dependencies. Photo Sorter is MIT, icons are ISC, GeoNames data is CC BY 4.0. Check the MobileCLIP2 weight terms separately; no weights are in the APK.
4. The app includes the correct license files in an About section, including the MobileCLIP2 research-only notice and model source attribution.
5. The build is reproducible enough for the F-Droid buildserver recipe. Application ID `app.sift.android` is fixed; provide `metadata/app.sift.android.yml` only after the recipe passes.
6. The 1.0 app has no download path and no `INTERNET` permission. Do not add a downloader to solve a distribution problem.
7. F-Droid does not accept a binary-only release. Do not ship a prebuilt `.so` without a source build path in the F-Droid recipe.
8. If the semantic feature depends on ONNX Runtime libraries that F-Droid policy does not allow, decide whether F-Droid builds without semantic mode or the feature waits. Do not claim F-Droid readiness before that decision.

If any item fails, ship GitHub releases first. GitHub and F-Droid distribution are both targets, but a failed F-Droid gate must not delay a safe GitHub release if the scope is otherwise met and the docs state the channel limit.

## Third-party notices

Include these notices in the repository and in the Android About screen:

- sift code and documentation: Apache-2.0. Keep the root LICENSE.
- Photo Sorter for Android code copied or adapted: MIT. Include the MIT copyright notice and license text. A changed file must keep the notice.
- Lucide icons: ISC. Include the existing asset license and attribution.
- GeoNames city data: CC BY 4.0. Include attribution and a link to the license. Do not imply GeoNames endorses sift.
- MobileCLIP2 model weights and ONNX derivatives: Apple Machine Learning Research Model License (`apple-amlr`), research purposes only. The code license (MIT for Apple's repository, Apache-2.0 for sift) does not cover the weights. Conversion to ONNX does not remove the restriction. Do not redistribute weights in the APK, CLI archive, git repository, or GitHub release. The Android app imports user-provided local files and shows the model license notice. The CLI `models fetch` command must show the license and attribution before download. See [references/mobileclip2-license.md](references/mobileclip2-license.md). `G-LICENSE` is unpassed.
- ONNX Runtime, `ort`, `usearch`, `open_clip_inference`, and other Rust dependencies: audit the Android dependency graph before release. Current `docs/11-license-audit.md` covers the desktop graph only. This audit is still unpassed.
- No in-app model downloader and no `INTERNET` permission in 1.0.

## Release contents

A 1.0 GitHub release should contain:

```text
sift-1.0.0-linux-x86_64.tar.gz
sift-1.0.0-linux-arm64.tar.gz
sift-1.0.0-macos-arm64.tar.gz
sift-1.0.0-windows-x86_64.zip
sift-android-1.0.0-arm64.apk
SHA256SUMS
SHA256SUMS.sigstore.json
```

Include a compatibility note:

- Library state moved from OS state dirs to `Sift/.sift/`.
- CLI plan ids and stored plans replace recomputation from only a digest.
- Old 0.3.1 multi-root catalog/state is replaced and reset. There is no legacy bridge or workspace migration. Existing media is not touched.
- Old `--state-dir`, `--out`, and multi-root commands are not accepted. Legacy `dates.plan.json` files remain read-only and are not applied by 1.0.
- Photo Sorter 1.0.0 run records are not imported. Existing media is scanned normally.
- No model weights are included in any release asset. Android 1.0 has no `INTERNET` permission.
- F-Droid APK signature differs from GitHub APK signature. F-Droid remains a target pending build-policy verification.

## Versioning

- Shared Rust workspace, CLI, Android `versionName`, and plan schema have separate version numbers. A schema version describes record compatibility and does not have to equal the app version.
- Use an explicit compatibility table in each release:
  - app version
  - library state schema
  - plan schema
  - journal schema
  - FFI protocol major
  - catalog schema
- Never silently open a newer library state and rewrite it with an older app. Open read-only and show an update message.

## Performance and size targets

Set these as budgets, then measure on a real device:

- Cold app start to library summary: under 2 seconds for 10,000 files with a warm cache.
- Warm plan summary: under 2 seconds for 10,000 files.
- Apply throughput: limited by file system. Report measured files per second. Do not promise a number before measurement.
- Memory: bounded decode and page sizes. Avoid holding all plan items in Compose state.
- APK size: report native library sizes. Keep the model out of the APK. If the APK is large because of ONNX Runtime, report that cost. Do not add a downloader to reduce APK size.
- Battery and wake lock: release the wake lock at job end. Do not hold a wake lock while idle.

## Build tests

- Debug and minified release builds both call `hello`, open a library, create a plan, apply a two-file plan, and undo it on API 30 and current Android.
- A release APK installs over an earlier debug build only after uninstall when signatures differ; document it.
- A library made by CLI opens in Android and shows the same plan digest.
- A library made by Android opens in Termux and shows the operation in History.
- F-Droid build gate is recorded as pass or fail in the release checklist. No verbal claims.
