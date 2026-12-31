# G-FDROID Verification Report

Status: **Blocked. Gate unpassed.** Tested 2026-12-31.

This report records the F-Droid build and policy check for `app.sift.android`.
No F-Droid recipe is added while the blockers below remain.
GitHub releases stay the first release channel.

## Result

The current branch cannot build an Android APK or run an F-Droid recipe.
The package `app.sift.android`, the JNI crate, the Android module, and the Android toolchain do not exist in this worktree.
The semantic build also uses a build-time ONNX Runtime download and a Rust version that conflicts with workspace MSRV.

Do not mark G-FDROID passed.
Do not submit metadata for `app.sift.android`.
Do not claim a no-network F-Droid build.

## Test evidence

Commands ran on branch `work/r-fdroid` at `e523d29` on 2026-12-31.

```text
$ test -d android && echo present || echo missing
missing
$ test -d crates/sift-mobile-ffi && echo present || echo missing
missing
$ rg -l 'app\.sift\.android' --glob '!research/**' . | wc -l
0
$ command -v cargo-ndk || echo missing
missing
$ printenv ANDROID_HOME ANDROID_NDK_HOME
unset
unset
$ rustup target list --installed
x86_64-pc-windows-gnu
x86_64-unknown-linux-gnu
$ cargo tree -p sift-media-core --features semantic -e features -i ort-sys --locked
... open_clip_inference feature "download-binaries" ...
$ rg '^rust-version' Cargo.toml
rust-version = "1.89"
$ rg '^rust-version' ~/.cargo/registry/src/index.crates.io-*/ort-2.0.0-rc.15/Cargo.toml
rust-version = "1.92"
$ rg '^rust-version' ~/.cargo/registry/src/index.crates.io-*/ort-sys-2.0.0-rc.15/Cargo.toml
rust-version = "1.92"
$ rg '^aarch64-linux-android' ~/.cargo/registry/src/index.crates.io-*/ort-sys-2.0.0-rc.15/build/download/dist.tsv
aarch64-linux-android	nnapi	https://cdn.pyke.io/...
```

## Exact blockers

1. **No Android product.**
   - `android/` is missing.
   - `crates/sift-mobile-ffi/` is missing.
   - No source file defines `app.sift.android`.
   - No Gradle wrapper, manifest, signing configuration, or JNI library exists.
2. **No Android build environment.**
   - The current host has no Android SDK, NDK, or `cargo-ndk`.
   - Installed Rust targets exclude `aarch64-linux-android`.
   - This is an environment blocker. It does not replace the missing product blocker.
3. **No F-Droid no-network path on the stock buildserver.**
   - The F-Droid buildserver base image installs no Rust or `cargo-ndk`.
   - Its NDK directory is empty until a build installs an NDK.
   - Current F-Droid Rust recipes use build-time network for `apt-get`, rustup, Cargo, and Gradle.
   - A no-network build needs a pinned builder image with Rust, the Android target, NDK, JDK, Gradle dependencies, and Cargo dependencies already present.
4. **The Android semantic path cannot use the current ONNX Runtime download.**
   - `Cargo.toml` enables `open_clip_inference` feature `download-binaries`.
   - `ort-sys` downloads ONNX Runtime from `cdn.pyke.io` during the build.
   - This fails the no-network rule. The download host is not an F-Droid trusted Maven source.
   - `dist.tsv` has only one arm64 Android entry: `aarch64-linux-android` with feature `nnapi`.
   - Current semantic features do not enable `nnapi`, so the prebuilt path has no exact feature match.
   - `ort` and `ort-sys` `2.0.0-rc.15` require Rust 1.92. Workspace MSRV is 1.89.
5. **No APK exists for signing or reproducibility tests.**
   - The report cannot compare GitHub-signed and F-Droid-signed APKs.
   - The report cannot check the missing `INTERNET` permission or model weight absence in an APK.

No F-Droid recipe, Android release job, or placeholder APK is added.
A recipe or release job without the Android product would be untestable and misleading.

## Primary-source findings

Checked 2026-12-31.

### F-Droid build environment

- `fdroidserver` `master` at `08c94c9e0062da004b841727164a55301127d07b` uses `debian:trixie`.
- `buildserver/Dockerfile` installs JDK, Android SDK tools, and Gradle. It installs no Rust or `cargo-ndk`.
- `buildserver/provision-android-ndk` installs NDK versions only from a cache or an explicit version list. The base image passes no version list.
- Source: https://gitlab.com/fdroid/fdroidserver/-/blob/08c94c9e0062da004b841727164a55301127d07b/buildserver/Dockerfile
- Source: https://gitlab.com/fdroid/fdroidserver/-/blob/08c94c9e0062da004b841727164a55301127d07b/buildserver/provision-android-ndk

F-Droid supports Rust from recipes.
The `net.nymtech.nymvpn` metadata at fdroiddata `d475c7d20c430d14787573ca304128b043b76880` installs rustup, adds `aarch64-linux-android`, installs `cargo-ndk`, and calls `cargo ndk -t arm64-v8a`.
It also runs `apt-get` and rustup during the build.
Source: https://gitlab.com/fdroid/fdroiddata/-/blob/d475c7d20c430d14787573ca304128b043b76880/metadata/net.nymtech.nymvpn.yml

The official docs do not state a global build-time no-network rule.
They describe a clean throwaway build VM.
The project G-FDROID rule is stricter than the documented F-Droid requirement.
Sources: https://f-droid.org/en/docs/Build_Server_Setup/ and https://f-droid.org/en/docs/Build_Metadata_Reference/

### F-Droid policy and notices

- The Inclusion Policy accepts prebuilt FLOSS build tools from Rust/Rustup.
- It accepts prebuilt FLOSS libraries from trusted Maven repositories.
- It forbids non-free dependencies and assets.
- Source: https://f-droid.org/en/docs/Inclusion_Policy/
- `NonFreeAssets` applies to an app that contains and makes use of a non-free asset.
  The APK does not contain MobileCLIP2 weights.
  A user-imported optional model is not an automatic `NonFreeAssets` label.
  Request a written F-Droid maintainer determination before claiming policy approval.
- Source: https://f-droid.org/en/docs/Anti-Features/

The Android model setup and About screen must show the model name, source, Apple Machine Learning Research Model License, research-purpose limit, attribution, and conversion/modification information.
The user must accept the notice before semantic mode.
The app must keep no downloader and no `INTERNET` permission.
MobileCLIP2 weights must stay out of the APK, CLI archives, git, and releases.

### Reproducibility and signing

- F-Droid verifies reproducibility with APK signature copying.
- Reproducible builds are recommended by F-Droid, not a general inclusion requirement.
- The project G-FDROID rule still requires a reproduced build test.
- Rust builds need one pinned toolchain, one NDK, one JDK, path remapping, deterministic codegen, and controlled stripping.
- Sources: https://f-droid.org/en/docs/Reproducible_Builds/ and https://f-droid.org/en/docs/Submitting_to_F-Droid_Quick_Start_Guide/

GitHub and F-Droid use different signing keys.
Android rejects an update signed by a different key.
Users must uninstall before switching channels.
Shared library state survives uninstall. App cache and imported model files do not.
The fixed application ID prevents side-by-side installs.
Source: https://f-droid.org/en/docs/Building_Applications/

F-Droid can publish upstream-signed APKs after a successful reproducibility check.
That needs `Binaries` and `AllowedAPKSigningKeys`.
It depends on a working build and exact reproduction.

### `usearch`

Local crate `usearch-2.26.6` is Apache-2.0.
Its `build.rs` compiles bundled C++ with `cxx_build` and handles `target_os = "android"`.
Default feature `numkong` compiles bundled SIMD sources.
It has no build-time download.
The Android arm64 build and a device search test remain unpassed.

## GitHub-first fallback

Use the existing GitHub release workflow for releases.
Do not wait for G-FDROID.
Do not add an F-Droid listing until G-FDROID passes.

The fallback release must document:

- The Android APK is absent until the Android module exists.
- GitHub releases use the repository release key.
- A future F-Droid build uses a different key and needs an uninstall to switch.
- Library state stays in `Sift/.sift/`. App cache and imported model files do not survive uninstall.
- No model weights are in any release asset.
- No Android `INTERNET` permission is allowed.

## Next retest steps

1. Land `crates/sift-mobile-ffi/` and `android/` with `app.sift.android`, Gradle wrapper, and a pinned JDK.
2. Add a pinned offline builder with Rust, `aarch64-linux-android`, NDK, `cargo-ndk` or a direct linker script, Cargo vendor data, and Gradle dependencies.
3. Split the semantic feature. Remove `download-binaries` from Android. Build ONNX Runtime from source or get a written F-Droid policy decision for a trusted prebuilt.
4. Resolve the Rust 1.89 versus `ort` 1.92 MSRV conflict.
5. Build a release APK with network disabled. Build it twice from the same tag.
6. Compare unsigned APKs and signature-copy tests.
7. Run the F-Droid recipe on the pinned builder or record the exact F-Droid buildserver failure.
8. Check the manifest has no `INTERNET` permission and the APK has no model files.
9. Record the new dated result here. Keep G-FDROID unpassed until that test exists.
