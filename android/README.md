# sift Android app

Compose front end for the Rust core. It uses the JNI JSON facade and root-local
`.sift/` state. The app has no `INTERNET` permission and no downloader.

## Build

Requirements:

- JDK 17
- Android SDK platform 37.1 and build tools 36.0.0
- Android NDK 28.2.13676358
- Rust stable with `aarch64-linux-android`
- `cargo-ndk` 4.1.2

```sh
ANDROID_NDK_HOME=$ANDROID_HOME/ndk/28.2.13676358 ./scripts/build-android-ffi.sh
./android/gradlew -p android :app:assembleDebug :app:testDebugUnitTest
```

The debug APK is at `android/app/build/outputs/apk/debug/app-debug.apk`.

## Tabs

- **Sort**: folder picker, Week/Month/Year date rule, All files toggle, preview.
- **History**: operations, details, undo.
- **Misc**: duplicates, trash, empty folders.
- **Settings**: theme, library info, about.

## Scope

- Android 14 only.
- Date sorting by Week, Month, or Year, using EXIF, video metadata, exact Takeout sidecars, then conservative filename dates.
- Review: rename bucket, skip group, exclude file.
- Exact duplicate cleanup with keeper review.
- Trash, restore, undo, empty-folder cleanup.
- No model, no categories, no semantic search, no network.

## Real-data testing

Device tests cover real `Pictures/Cleanup` data: cold/warm scan, Week/Month/Year/All files previews and apply/undo, exact duplicate cleanup, empty folders, crash recovery, thumbnail orientation pixels, and 30 s plan-list fling stress. Results and current limits are in the root `README.md` real-data section.
