# B-ANDROID Device Evidence

Date: 2026-12-31. Status: Slice exit workflow passed on the available Android 14 device under D-25. This is not a release gate pass.

## Device and build

- Device: Infinix X6711, Android 14 / API 34, `arm64-v8a`.
- Fingerprint: `Infinix/X6711-GL/Infinix-X6711:14/UP1A.231005.007/250418V840:user/release-keys`.
- Debug APK: `android/app/build/outputs/apk/debug/app-debug.apk`, 38 MB.
- SHA-256: `b3a35b60128adf98c360620e4a978f902389158adb27a34ee189a70517f258fb` (also in `apk-sha256.txt`).
- JNI library built by `scripts/build-android-ffi.sh` with Rust 1.89.0, NDK 28.2.13676358, cargo-ndk 4.1.2.
- Manifest permissions in the APK: `MANAGE_EXTERNAL_STORAGE`, `FOREGROUND_SERVICE`, `FOREGROUND_SERVICE_SPECIAL_USE`, `POST_NOTIFICATIONS`, `WAKE_LOCK`. No `INTERNET`.

## Host verification

Commands:

```text
cargo test -p sift-media-core -p sift-mobile-ffi -p sift-media -- --test-threads=1
JAVA_HOME=... ANDROID_HOME=... ./android/gradlew -p android :app:testDebugUnitTest :app:assembleDebug --no-daemon
JAVA_HOME=... ANDROID_HOME=... ./android/gradlew -p android :app:testDebugUnitTest :app:lintDebug --no-daemon
```

Results:

- Rust: sift-media 12 contract tests + 4 reset tests; core 114 unit tests + 2 reconcile + 1 stop/undo history + 5 schema; FFI 2 protocol tests. All passed.
- Android JVM: 5 tests, 0 failures. Manifest policy tests verify no `INTERNET`, approved permissions, foreground service, no orientation lock, no backup.
- `assembleDebug`: success.
- `lintDebug`: success.

## Device workflow

Fixture: 320 generated JPEG-named files under `/storage/emulated/0/Documents/sift-b-test-20261231/Pictures`, dates across January to March 2024. No user media used.

1. Fresh install and cleared app data. Onboarding showed the four pages, file access granted, folder browser selected `Documents/sift-b-test-20261231`.
2. Library home showed `320 files · Scanned just now`, Week/Month/Busy days presets and Library tools Trash entry. Portable state existed at `Sift/.sift/library.json` and `revision`.
3. Review plan created a sealed Rust plan: `320 files will move into 16 folders.`
4. Apply started foreground service; Stop tapped during progress. UI showed `Stopped after 30 of 320 files`, `30 files moved. The rest did not move.` Filesystem verified 30 files under `Sift/Dates`, 290 remaining in `Pictures`.
5. Undo preview showed `30 files will move back to their original folders.` Applying it showed `Undid this sort. 30 files went back.` Filesystem verified 0 files under `Sift/Dates`, 320 restored in `Pictures`.
6. History showed `Date sort · 30 files · Undone` and `Undo · 30 files · Done`.
7. Library tools Trash entry opened the read-only Trash screen (`Trash is empty.`). No fake Restore or Empty actions were present.
8. Pulled the exact library state to a host directory and ran the CLI:

```text
cargo run --quiet -p sift-media -- --library /tmp/opencode/sift-b-device-library --json history
```

The CLI returned both operations: the Date sort `state: "undone"` with `counts.moved: 30`, and the Undo operation `kind: "undo"`, `state: "applied"`, `counts.moved: 30`. Full envelope is in `cli-history.json`.

After capture, the device fixture and app data were removed. The pulled fixture remains only under `/tmp/opencode/sift-b-device-library`.

## Not passed

- `G-STORAGE` remains unpassed; physical Android 11 evidence is still missing.
- `G-DEVICE` remains unpassed.
- No semantic model feature, model import, or license gate was exercised. No weights were added.
- This evidence covers the B-ANDROID slice workflow on Android 14 under D-25 only.
