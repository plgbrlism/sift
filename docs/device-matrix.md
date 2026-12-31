# Android Device Matrix

Status: **G-DEVICE unpassed** (2026-12-31). No full pass exists.

This matrix records real-device evidence for the Android app. A compile, unit
test, emulator smoke, or single-feature spike does not close the matrix. Record
the device model, Android build number, API level, ABI, APK version and
signing key, storage path, and evidence link for every row.

## Required devices

| ID | Device | Requirement | Current status |
|---|---|---|---|
| D-11 | Physical Android 11, API 30, arm64 | Required for G-DEVICE | **Missing.** Owner decision D-25 records that no Android 11 phone is available. Do not tag 1.0 until this row passes or the owner changes the gate scope. |
| D-CURRENT | Physical current Android, arm64 | Required for G-DEVICE | **Partial.** Android 14 / API 34 arm64 evidence exists for FFI, storage lease lock with Termux, and parts of ML. Full UI matrix not run. |
| D-EMU30 | API 30 emulator | Compatibility smoke only; never closes D-11 | **Not a gate substitute.** D-25 allows smoke only. |

Existing dated evidence:

- `G-NDK` passed 2026-12-31: `research/unified-android/evidence/2026-12-31-g-ndk-g-ffi.md`
- `G-FFI` passed 2026-12-31 on Android 14 arm64: `research/unified-android/evidence/2026-12-31-g-ffi-device.md`
- `G-STORAGE` unpassed: Android 14 lease lock and real Termux peer passed; physical Android 11 missing. `research/unified-android/16-g-storage-report.md`
- `G-ONNX` and `G-MEMORY` unpassed partial: Android 14 results, 30-minute soak and memory budget decision pending. `research/unified-android/evidence/2026-12-31-r-ml-device.md`

## Matrix checks

Run each applicable check on a clean fixture library and on primary shared
storage. Use both the debug APK and the minified signed release APK. Record
pass or fail per device and check.

| ID | Check | Pass condition |
|---|---|---|
| DM-01 | Install and launch | Debug and minified release APK install, launch, call JNI `hello`, and open a fixture library without crash. |
| DM-02 | Library init and state | App creates a fresh `Sift/.sift/` library on primary shared storage. No legacy state is read or modified. |
| DM-03 | Date sort | Plan, review, apply, and undo a date sort. CLI and Android show the same plan digest for the fixture. |
| DM-04 | Stop after this file | Stop finishes the current item, leaves completed moves undoable, and does not continue to the next item. |
| DM-05 | Refresh stale plan | A CLI change makes the Android plan stale; refresh creates a new plan and does not apply the old one. |
| DM-06 | One by one | Move files through One by one, journal them, and undo them. |
| DM-07 | Cleanup and trash | Duplicate review, clean plan, portable trash, restore, and explicit Empty trash confirmation work. No keeper moves. |
| DM-08 | Cross-surface undo | A plan or operation made in Android is visible in CLI or Termux History and can be undone. A CLI operation is visible in Android. |
| DM-09 | Shared lock | A live lock from the other surface shows a clear busy state. No live claim is stolen. |
| DM-10 | Permission denial | Denying All files access shows a clear permission state and does not touch media. |
| DM-11 | Unsupported storage | A removable volume or unsupported path is read-only with `permission` or `storage_unsupported`. No SD support is claimed. |
| DM-12 | Accessibility | TalkBack and 200% text size do not block Apply or Undo. |
| DM-13 | No network or model downloader | Manifest has no `INTERNET` permission. Semantic mode is disabled when gates are unpassed. No download control exists. |
| DM-14 | Large library | Record startup, plan time, apply throughput, and memory for 10,000 files. Report measured values without a promise. |

## Recording a result

Create a dated evidence file under `research/unified-android/evidence/` that
states the device, build, checks, pass or fail, and command or screen evidence.
Update `research/unified-android/15-open-questions.md` only when the full
required matrix has dated results. `G-DEVICE` stays unpassed while D-11 is
missing.
