# Prior Art and Research Notes

Status: Reference notes from earlier research. Links are for context. Do not treat a tool's README claim as a tested behavior of sift.

## Android tools reviewed

| Tool | Closest feature | Limits found | Link |
|---|---|---|---|
| Photo Sorter for Android | Date buckets, plan, journal, undo, extra modes | New project. 1.0.0, emulator-tested. Separate Kotlin core. Direct root output. | https://github.com/atanucsejgec/Photo-Sorter-Android |
| Camera Date Folders | Date folders, copy or move, revert | Uses file-name dates, not EXIF. Older UI. No plan preview. | https://f-droid.org/packages/de.kromke.andreas.cameradatefolders/ |
| Android Pic Sort | Material 3 date sorter, dry-run, copy or move | Scaffold. No release APK. No undo. Android 15+ claim. | https://github.com/unfinishe/andro-pic-sort |
| Photos To Directories By Date | Date folders on Play, 1M+ installs | Ads, closed source, no advertised preview or undo. Not Material 3 focus. | https://play.google.com/store/apps/details?id=cz.bukacek.photostodirectoriesbydate |
| adityabp721/Photosorter-for-Android | Android photo organizer with on-device VLM and duplicate finder | Different product focus. No releases. Heavy llama.cpp/JNI build. Not date-bucket workflow. | https://github.com/adityabp721/Photosorter-for-Android |

The earlier search did not find a mature stock Material 3 Android app that combines date buckets, preview, safe apply, journal, and undo.

## CLI and desktop tools reviewed

| Tool | Closest workflow | Limits found | Link |
|---|---|---|---|
| ThreeM (`mmm`) | Preview, commit, journal, undo, BLAKE3 dedup, EXIF/video dates | Pre-1.0. Small adoption. No week-of-month scheme documented. Dedup automatic grouping. | https://github.com/t0lkim/ThreeM |
| sortmedia | Preview/copy/move, configurable date folders, duplicates, hash-verified undo | Linux Python tool. No week-of-month buckets. | https://github.com/mfuryto/sortmedia |
| FolderSorter | Dry-run, saved plans, apply, SHA-256 duplicates, undo | Generic file sorter. Not a photo-specific week workflow. Cross-platform Rust. | https://github.com/aurghya-0/foldersorter |

## Distinct sift features

Date bucketing alone is not new. Photo Sorter 1.0.0 already has date grouping, plan, journal, undo, and several extra modes.

sift's defensible combination is:

- Week-of-month buckets for small review batches.
- A managed tree per library root with ownership checks.
- Library-relative, digest-bound plans and stale refusal.
- Re-bucketing owned files without copies.
- Dedup review with a shared action policy and keeper protection.
- A CLI/JSON contract that agents can inspect.
- Optional local semantic grouping.
- Portable shared state between CLI and Android (target).

## License notes for related tools

- Photo Sorter code: MIT.
- Lucide icons: ISC.
- GeoNames data: CC BY 4.0.
- sift: Apache-2.0.
- MobileCLIP2 model weights: Apple Machine Learning Research Model License (`apple-amlr`), research purposes only. The model card license does not cover conversion to ONNX; the ONNX export keeps `apple-amlr`. Do not assume the code license covers the weights or that conversion removes restrictions. See [mobileclip2-license.md](mobileclip2-license.md).
- ONNX Runtime and `ort`: check versions and notices for the Android APK. Their code licenses do not change the MobileCLIP2 weight terms.
- `usearch`: Apache-2.0 as reported in `docs/11-license-audit.md`.

## Research limits

- No user study has been run for the combined app. The five-user test in the UX document is a planned gate.
- No Android device benchmark exists for MobileCLIP2-S2 or S0. S2 real-device performance, memory, and stability are unverified (`G-ONNX`, `G-MEMORY`).
- No ONNX Runtime or usearch Android build has been verified in this repository (`G-ONNX`, `G-USEARCH`).
- The MobileCLIP2 weight license boundaries are recorded in [mobileclip2-license.md](mobileclip2-license.md), but no release permission or legal determination has been recorded (`G-LICENSE`).
- No Photo Sorter Android build was run during this research. The reference checkout was read only.
- No FileProvider/SAF path is designed in 1.0.

Update this file when a new tool is compared. Keep the link and the exact limitation that matters for this product.
