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
- Pull down on Sort to rescan. The folder card shows scan progress.
- Open a previewed file in another installed app.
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

## Date sources

Capture dates come from the first trusted source:

1. EXIF `DateTimeOriginal`, `DateTimeDigitized`, or `DateTime`.
2. Video creation time in the library time zone.
3. Exact sibling Google Takeout sidecar: `photoTakenTime`, then `creationTime`. Integer and decimal-string timestamps are accepted; zero, invalid, and future values are rejected.
4. Conservative filename dates, including camera patterns such as `IMG_20201127_231237_179` and compact datetimes. Bare numeric IDs and conflicting filename dates produce No Date.

File modification time is not used for photo dates. All files mode still sorts non-media files by their selected file date.

## Safety

- Preview every plan before apply.
- Apply writes a journal before each move.
- Trash keeps the original path and hash for restore.
- Exact duplicates verify content hashes before trash or restore. Sort moves check path, size, and modification time without rehashing every file.
- Archived history permanent delete needs confirmation and removes linked Trash items through journaled trash cleanup; unrelated Trash stays.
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
| Cold scan, after date fix | 60.8 s, 23,685 files, 0 missing |
| Cold scan, before optimization | 503.2 s |
| Warm rescan | 9.4 s |
| Warm library screen visible | 298 ms |
| Preview plan: Week / Month / Year | 14.6 s / 15.7 s / 14.6 s |
| Preview plan: All files | 54.1 s, 23,685 items |
| Exact duplicate plan | 6.2 s, 0 real exact groups |
| Apply / Undo Week | 428.1 s / 221.3 s, 11,836 moves |
| Apply / Undo Month | 441.7 s / 216.9 s, 11,836 moves |
| Apply / Undo Year | 437.6 s / 216.1 s, 11,836 moves |
| Apply / Undo All files | 429.6 s / 433.2 s, 23,685 moves |
| Crash recovery (741 moved) | reconcile 19.9 s, undo 18.7 s, 0 lost |
| Planted exact duplicate cleanup + undo | hash and path restored |
| Empty folders | preview/clean 1 probe; hidden-file folder survived |
| UI memory | 306 MB PSS after plan and duplicate screens |

All tested apply and undo runs restored the original 23,684 files. Final SHA-256 manifest matched baseline: 0 missing, 0 extra, 0 mismatches.

Apply speed is limited by Android FUSE/MediaProvider rename cost, about 20–25 ms per file. Rust core changes: parallel scan, skip hashing non-media, O(1) journal tail append, batched journal records, deferred fsync, cached collision checks, metadata-only move checks, byte-capped EXIF-oriented thumbnails.

### Real-data UI and thumbnail checks

- Pixel orientation test on real photo: `DSC_0034.JPG`, EXIF orientation 8, stored 4608x3072. Expected displayed aspect 0.667; measured thumbnail aspect 0.666. Unrotated would be 1.5.
- Pixel test on real rotated video: 270-degree rotation, expected aspect 2.0; measured thumbnail aspect 2.002.
- Real date audit: 59 genuine pre-2020 files remain (58 from a 2013 camera, one from 2000). All 103 false pre-2020 filename dates were removed. Sidecars supply 7,457 dates, EXIF 4,025, and video headers 354.
- Release plan UI stress: 30 s of flings over 489 groups produced 1,967 frames, 138 janky (7.0%), p90 17 ms, p95 46 ms, p99 150 ms.
- Stress PSS was 381 MB before the frame pass and 427 MB after, down from the previous 392–638 MB debug run. Screenshot checks ran separately with each bitmap recycled and found no blank frames.
- Grid work: one lazy grid with full-width headers, 12-item first pages with reserved slots, one decode worker, scaled video frames, a 24 MB memory cache, and a 64 MB digest-keyed disk cache. The 5% jank target was not met; remaining spikes come from loading and decoding a page while scrolling fast.
- Revoking `MANAGE_EXTERNAL_STORAGE` during a scan kills the app process on Android 14. After regrant and reopen, the library scans normally; no media file is mutated by the scan.
