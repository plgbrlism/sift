# sift Android app

Compose front end for the shared Rust core. It uses the JNI JSON facade and root-local portable library state. It has no model downloader and no `INTERNET` permission.

## Build

Requirements:

- JDK 17
- Android SDK platform 37.1 and build tools 36.0.0
- Android NDK 28.2.13676358
- Rust 1.89.0
- `cargo-ndk` 4.1.2

Build the native facade, then the debug APK:

```text
ANDROID_NDK_HOME=$ANDROID_HOME/ndk/28.2.13676358 ./scripts/build-android-ffi.sh
# Optional semantic FFI build; needs Rust 1.92+, produces the 49 MB library, and copies NDK libc++_shared.so:
SIFT_SEMANTIC=1 ANDROID_NDK_HOME=$ANDROID_HOME/ndk/28.2.13676358 ./scripts/build-android-ffi.sh
./android/gradlew -p android :app:assembleDebug :app:testDebugUnitTest
./android/gradlew -p android :app:lintDebug
```

The debug APK is at `android/app/build/outputs/apk/debug/app-debug.apk`. The native library output is ignored by git.

## Scope

- Onboarding, file access, folder browser, and fresh library initialization.
- Date sort presets: Week of month, Month, Busy days.
- Plan review and edit, sealed apply, foreground progress, Stop after this file, result.
- History, undo preview, undo apply, and Library tools Trash entry.
- No downloader, no `INTERNET`, no legacy state or plan import.

See `research/unified-android/evidence/2026-12-31-b-android-device.md` for the dated Android 14 device workflow test.
