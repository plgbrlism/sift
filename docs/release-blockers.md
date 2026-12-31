# Release Blockers

Date: 2026-12-31. Branch: `phase2/integration`.

## Passed on Android 14 / API 34 physical device

- G-NDK: arm64 cross-build.
- G-FFI: JNI protocol and Android app integration.
- G-STORAGE: host, Android 14, and real Termux peer pass; Android 11 physical evidence still open under D-25.
- G-ONNX: S2 local indexing, latency, memory, and 30-minute soak.
- G-USEARCH: Android arm64 search and save/load.
- G-VIDEO: MP4/MOV/3GP/MKV/WebM frame extraction.
- G-MEMORY: 30-minute soak max VmHWM 435.3 MiB, max PSS 98.8 MiB within D-26 budget.
- Device bridge workflow: scan, date sort/undo, Events plan, duplicates, clean, portable Trash, Trash restore, One by one, model validation, semantic index, Smart groups, materialization copy.
- UI smoke: onboarding, SAF onboarding picker, Library home, Duplicates, Plan review, Trash, More ways, One by one, Settings, Smart groups, materialization plan/apply, SAF model import picker.

## Open blockers

- G-LICENSE: Apple `apple-amlr` limits model use to research purposes; owner deferred the determination under D-24. No release gate pass. No weights in APK/git.
- G-STORAGE: physical Android 11 device evidence missing (D-25); Android 14 and real Termux pass.
- G-DEVICE: Android 11 tier not tested; Android 14 device workflow passes.
- G-FDROID: blocked by build environment, ONNX Runtime build-time download, and MSRV/toolchain constraints; GitHub releases first. Material Kolor 5.0.1 added for dynamic palettes; verify dependency policy before any F-Droid build.
- G-FORMAT: AVIF returned unsupported on the Android 14 test device; HEIC passed.

## Release rule

Do not tag 1.0 while G-LICENSE, G-STORAGE Android 11, G-DEVICE, or G-FDROID remain open. Semantic release additionally requires owner license determination.
