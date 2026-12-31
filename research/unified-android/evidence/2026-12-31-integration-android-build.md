# Integration Branch Android Verification

Date: 2026-12-31. Branch: `phase2/integration` at `134336e`.

## Commands

```text
./scripts/build-android-ffi.sh
./android/gradlew -p android :app:testDebugUnitTest :app:assembleDebug :app:lintDebug --offline --no-daemon
```

Environment: JDK 17, Android SDK platform 37.1, build-tools 36.0.0, NDK 28.2.13676358, rustc 1.89.0, cargo-ndk 4.1.2.

## Results

- Rust FFI arm64 release build: passed.
- Android JVM unit tests: 5 tests, 0 failures, 0 errors, 0 skipped.
- Debug APK: built, 39 MB.
- APK SHA-256: `afd879a4dd74a5e9172761b624ba56f6f651e63d4c76dd6c31397387c62c5781`.
- Lint: passed with warnings only (`ScopedStorage`, `OldTargetApi`, `ChromeOsAbiSupport`, and Kotlin deprecation/unused warning notes). No lint errors.
- APK permissions: `MANAGE_EXTERNAL_STORAGE`, `FOREGROUND_SERVICE`, `FOREGROUND_SERVICE_SPECIAL_USE`, `POST_NOTIFICATIONS`, `WAKE_LOCK`. No `INTERNET` permission.

## Not done

- No device install or workflow smoke on this integration branch yet.
- `phase2/b-android-modes` screens are not ported onto `NativeSiftRepository`.
- `phase2/b-android-ml` core semantic code is not merged or feature-gated on this branch.
