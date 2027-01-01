# sift

Offline Android app for sorting photos and videos into date folders.

## Features

- Sort one folder by capture date into **Week**, **Month**, or **Year** folders.
- Optional **All files** mode sorts non-media files by modified date.
- Review the plan before apply. Rename buckets, skip groups, and exclude files.
- Find exact byte-identical duplicates. Review the keeper before any removal.
- Send removed duplicates and other removals to Trash, then restore them.
- Undo applied sorts from the journal.
- Remove empty folders after confirming the list.
- No network permission, no model, no downloader.

## Folder format

| Bucket | Path |
| --- | --- |
| Year | `2024/` |
| Month | `2024/01-January/` |
| Week | `2024/01-January/week-3/` |
| Renamed | the user's name replaces the last folder |
| Name clash | numeric suffix, never overwrite |
| No date | `No Date/` |
| App data | `.sift/` (journal, cache, trash), never scanned |

## Safety

- Preview every plan before apply.
- Apply writes a journal before each move.
- Trash keeps the original path and hash for restore.
- Empty-folder cleanup removes only listed empty folders.
- Undo stays available while `.sift/` in the source folder remains.

## Android support

Tested on Android 14 only. Older Android versions are not tested or supported.

## Build

Requirements:

- JDK 17
- Android SDK platform 37.1 and build tools 36.0.0
- Android NDK 28.2.13676358
- Rust stable with `aarch64-linux-android`
- `cargo-ndk` 4.1.2

Build the native library and Android app:

```sh
ANDROID_NDK_HOME=$ANDROID_HOME/ndk/28.2.13676358 ./scripts/build-android-ffi.sh
./android/gradlew -p android :app:assembleDebug :app:testDebugUnitTest
```

Run Rust tests:

```sh
cargo test --workspace
```

## Architecture

- Kotlin Compose UI: Sort, History, Misc, Settings tabs.
- JNI JSON bridge with jobs, progress, and cancellation.
- Rust core: scan, cache, date buckets, exact duplicates, journal, trash, undo.
- Rust and Kotlin changes stay behind explicit operations. No file logic in screens.

## Real-data benchmark

Measured on Infinix X6711, Android 14. Dataset: `/sdcard/Pictures/Cleanup`, 23,685 files (11,836 media, 11,848 JSON, one 44G archive), 88G total with archive, 54G free.

| Operation | Result |
| --- | --- |
| Cold scan, optimized | 77.9 s, 23,685 files, 0 missing |
| Cold scan, before optimization | 503.2 s |
| Warm rescan | 9.4 s |
| Warm library screen visible | 741 ms |
| Preview plan: Week / Month / Year | 15.6 s / 15.6 s / 14.5 s |
| Preview plan: All files | 29.7 s, 23,685 items |
| Exact duplicate plan | 6.2 s, 0 real exact groups |
| Apply / Undo Week | 305.7 s / 211.7 s, 11,836 moves |
| Apply / Undo Month | 381.3 s / 218.0 s, 11,836 moves |
| Apply / Undo Year | 434.7 s / 216.0 s, 11,836 moves |
| Apply / Undo All files | 434.0 s / 440.4 s, 23,685 moves |
| Crash recovery (469 moved) | reconcile 8.5 s, undo 16.7 s, 0 lost |
| Planted exact duplicate cleanup + undo | hash and path restored |
| Empty folders | preview/clean 1 probe; hidden-file folder survived |
| UI memory | 306 MB PSS after plan and duplicate screens |

All tested apply and undo runs restored the original 23,684 files. Final SHA-256 manifest matched baseline: 0 missing, 0 extra, 0 mismatches.

Apply speed is limited by Android FUSE/MediaProvider rename cost, about 20–25 ms per file. Rust core changes: parallel scan, skip hashing non-media, O(1) journal tail append, batched journal records, deferred fsync, cached collision checks, metadata-only move checks, byte-capped EXIF-oriented thumbnails.

### Real-data UI and thumbnail checks

- Pixel orientation test on real photo: `DSC_0034.JPG`, EXIF orientation 8, stored 4608x3072. Expected displayed aspect 0.667; measured thumbnail aspect 0.666. Unrotated would be 1.5.
- Pixel test on real rotated video: 270-degree rotation, expected aspect 2.0; measured thumbnail aspect 2.002.
- 12k plan UI stress: 30 s of flings over 489 groups produced 149 rendered frames, 85 janky frames (57%), p90 500 ms, p95 600 ms, p99 900 ms.
- PSS during the same stress pass rose from 392 MB to 638 MB.
- Grid smoothness still has open work: `MediaGrid` is non-lazy per page and the "Show all" sheet decodes 48 thumbnails per visible group. The stress test passes functional checks and fails a smoothness target.
- Revoking `MANAGE_EXTERNAL_STORAGE` during a scan kills the app process on Android 14. After regrant and reopen, the library scans normally; no media file is mutated by the scan.
