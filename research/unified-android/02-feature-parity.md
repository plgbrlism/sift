# Feature Parity and Gap Analysis

Status: Draft.

This file compares the two baselines with the target product. It does not propose a new feature unless the row says **Target**.

## Source baselines

- **sift 0.3.1:** commit `ccc87b7`. See [references/sift-codebase.md](references/sift-codebase.md).
- **Photo Sorter for Android 1.0.0:** reference code at commit `0129bd4`. All app and core code matches tag `v1.0.0` at `35daaf4`; only README and docs images differ. See [references/photo-sorter-codebase.md](references/photo-sorter-codebase.md).
- **Target:** the unified product in this research tree.

## Date and organization

| Capability | sift 0.3.1 | Photo Sorter 1.0.0 | Target |
|---|---|---|---|
| Year buckets | `Dates/YYYY` | Year folder in `YYYY/MM-Month` | Yes, calendar mode |
| Month buckets | `Dates/YYYY-MM` | `YYYY/MM-Month` | Yes, calendar mode |
| Week-of-month buckets | `Dates/YYYY-MM/week-N` | No | Yes |
| Adaptive day folders | No | 3 or more files on a date get `DD-MM-YYYY` | Yes, Busy days |
| Named busy days | No | 11 or more photos; optional name | Yes, Busy days |
| Existing day folder rule | No | An existing `DD-MM-YYYY [name]` folder takes all files for that date | Yes, within the Busy days tree |
| Undated files | `Dates/Undated` | `No Date` | Yes. Calendar uses `Undated`; Busy days uses `No Date` |
| Flat layout | Default | Always flat | Default for date modes |
| Preserve layout | Optional | No | Keep for calendar date; assess for other modes later |
| Re-bucket managed files | Calendar year/month/week only | No. Existing folder matches stop only some moves | Yes for all owned mode trees |
| All-file date sort | No. Media only | Yes. Media uses capture date; other files use modified or created time | Yes |
| File-source fallback for media | No. Undated stays undated | No. File time is used only in the all-file mode | Match Photo Sorter for all-file mode; normal Date mode stays metadata or filename only |
| Date provenance in output | `taken_src` in reports | No | Yes in plan items and detail UI |
| Time-zone rule | Date string. Video creation uses UTC date | System zone for video and file time | Proposed library time zone. See [06-date-planning.md](06-date-planning.md) |
| Month folder names | Numeric `YYYY-MM` | Month name `MM-Month` | Keep current calendar paths. Put Photo Sorter-like layout in `Dates/SmartDays/` |
| File type support | Media only; video includes WebM and M4V | Media plus all files in two modes | Media plus all regular files in all-file modes |
| Photo extensions | jpg, jpeg, png, webp, heic, gif, bmp, tiff, tif, avif | jpg, jpeg, png, heic, heif, webp | Union. HEIF alias included |
| Video extensions | mp4, mov, mkv, webm, m4v | mp4, mov, 3gp, mkv | Union if the platform decoder supports it. Unsupported decode gives a per-item error |
| Metadata source | Pure Rust EXIF parser, MP4 `mvhd`, file name | AndroidX ExifInterface, own MP4 `mvhd` and tag parser, file name | Rust owns date resolution. Android decoders supply only data that Rust cannot obtain |
| Date validation | Years 1970 to 2099 | Metadata 1990 to tomorrow; file name 2000 to today | Proposed: valid metadata date from 1900 to tomorrow; file name date from 2000 to today. See DATE rules |

## Sort modes

| Mode | sift 0.3.1 | Photo Sorter 1.0.0 | Target |
|---|---|---|---|
| Date | Year, month, week of month | Smart day scheme only | Calendar and Busy days |
| Preview one by one | No | Yes. Each tap moves at once | **One by one.** Rename the mode. Each action moves one file and is journaled |
| Events | No | Yes. Default gap 6 h and minimum 10 files | Yes in Rust. Configurable gap and minimum. Name, merge, split, and skip before plan |
| Location | No | Yes. Offline nearest city within 200 km | Yes in Rust. Same data rules; bundled GeoNames list with attribution |
| Camera | No | Yes from EXIF and video tags | Yes in Rust |
| Type / source | No | Yes: Camera Photos, Screenshots, WhatsApp, Videos, Other | Yes in Rust with the same rule order |
| Extension | No | Yes. All files. Extension upper-cased | Yes in Rust. All files |
| Date, all files | No | Yes. Modified or created file time for non-media | Yes in Rust. Media capture date first |
| Custom target folders | No | Only One by one slots; max 10 | One by one slots only for 1.0. Other modes use managed trees |
| Mode output placement | Managed `Sift/Dates` | Directly below the selected library folder | Proposed: all modes write below managed trees under `Sift/` |

## Safety and history

| Capability | sift 0.3.1 | Photo Sorter 1.0.0 | Target |
|---|---|---|---|
| Dry-run preview by default | Yes for CLI planning | Yes, except One by one | Yes on both surfaces |
| Plan digest | Date plan digest; dedup plan digest | No | Yes for sort, dedup, clean, and undo plans |
| Stale plan refusal | Dates and dedup plans refuse digest mismatch | No. The file can be missing at apply | Yes. Library revision, source hash, size, and mtime checks |
| Plan editing before apply | No. Re-run the command with new flags | Naming and event edits occur before the summary. The summary is not editable | Yes: exclude, include, rename group, merge group, skip group, split event |
| No overwrite | Yes, including hash-checked races | Yes in normal disk state, with one job and an existence check. A race is possible | Yes. The no-replace requirement is in the core and tested |
| Move before intent | No | No. Intent is flushed and synced first | No |
| Content verification | Full BLAKE3 hash on source before moves and undo | SHA-256 only for cross-volume copies. Undo checks disk presence and size for files made by the app | Full BLAKE3 hash before move and undo. Portable trash also checks the hash |
| Cross-volume move | Verified temp copy then unlink | SHA-256 copy, fsync, verify, unlink | Same rule. No hardlink fallback for moves on Android |
| Crash recovery | Reconcile intents; journal SQLite is authoritative | Undo trusts disk; no startup reconcile record | Reconcile intents and rebuild derived index |
| Undo one operation | `--op ID` and `--dry-run` exist | Undo from the run card. Newer run blocks older run | Undo plan plus apply. Newer dependent operation blocks |
| Undo of an undo (redo) | Journaled undo rows exist; not a first-class UI flow | No | First-class integrity rule. UI exposes Redo when valid |
| Undo after changed target | Refuses by hash | Moves the file back if present; no hash check | Refuse changed files and report them |
| Undo after occupied original | Refuses; no overwrite | Restores under `name (1).ext` | Refuse by default. Offer explicit alternative-name restore in the undo plan |
| History survives reinstall | CLI state is in the OS state folder | Yes. Run files are on shared storage | Yes. Portable state lives in the library |
| Delete history record | No API | `Forget` deletes the run record, so undo is impossible | Do not delete active records. "Archive" only hides a record from the default list |
| Shared state across surfaces | No Android surface | No CLI surface | Yes: one library state |
| Trash | Platform trash for `clean` | No duplicate cleanup | Portable trash for libraries. No legacy OS-trash state import. Trash UI lives under Library tools |
| Audit | CSV and HTML | History list only | Portable journal, audit export, operation detail |

## Product features outside the main sort workflow

| Feature | sift 0.3.1 | Photo Sorter 1.0.0 | Target |
|---|---|---|---|
| Exact duplicates | Yes by BLAKE3 | No. Mode labels exist in source, but no UI or core implementation | Yes |
| Near duplicates | creation, resized, similar, video. Review-only | No | Yes. Review-only |
| Review decisions | CLI per-copy keep, remove, undecided | No | Yes in Rust, CLI, and Android review UI |
| Semantic visual clustering | Opt-in `cluster`; copies to `Groups` | No. Dormant job labels only | Yes. MobileCLIP2-S2 default. Virtual groups by default. License gate unpassed |
| Taxonomy classification | Opt-in `classify` and `organize`; copies to `Tags` | No | Yes. Virtual tags by default. Optional materialization plan |
| Model delivery | Explicit `models fetch` over network on desktop | No model | Android: explicit local import only; no in-app downloader and no `INTERNET` permission. CLI keeps explicit `models fetch`. No model files in release assets |
| Android default model | Not applicable | No model | MobileCLIP2-S2. S0 is optional only; never a silent downgrade |
| VLM captions or chat | No | No in 1.0.0 | No |
| Blur, compression, metadata removal, faces | No | Dormant labels only | No |
| JSON contract for agents | Yes. Schema v1 and typed errors | No | Yes with additive extensions and shared fixtures |
| Android UI | No | Compose Material 3 calls with a fixed GitHub-dark palette | Material 3 Expressive. Compose |
| Onboarding | No | No | Required |
| M3 dynamic colour | No | No | Yes, with a sift fallback palette |
| Adaptive layout | No | Portrait locked | Yes. No orientation lock |

## Key differences that cause unsafe merges

1. **Two planners would create two truth sources.** Photo Sorter's `core` owns destinations and its `app` owns Android behaviour. The target core owns destinations; the Android module owns platform behaviour only.
2. **Photo Sorter writes below the chosen root.** The target writes below `Sift/` and treats the managed tree as owned. Existing Photo Sorter folders are ordinary folders to sift.
3. **Photo Sorter has no plan digest.** A summary shown to the user is not bound to what the executor will do. The target plan is sealed and checked at apply.
4. **Photo Sorter Undo has no content hash check.** The target checks hashes. Do not port that undo path unchanged.
5. **Photo Sorter does not share state with a CLI.** Its run records are simple JSON and JSONL files. The target can reuse that idea for portable records, but not its folder ownership.

## Resolved user-facing gaps and remaining gates

Resolved by the owner on 2026-12-31:

- **Photo Sorter libraries:** No automatic import of run records. Existing media is scanned normally.
- **0.3.1 multi-root state:** Replace and reset the old catalog/state. No legacy bridge or workspace migration. Do not touch user media.
- **Model delivery:** Android uses explicit local import only, with no in-app downloader and no `INTERNET` permission. Desktop CLI keeps explicit `models fetch`.
- **Android default model:** MobileCLIP2-S2 is the default. S0 is optional only and never a silent downgrade.
- **Android identity:** Display name `sift`, application ID `app.sift.android`.
- **Trash location:** Library tools, with an optional Settings shortcut and count.

Still unverified gates, not owner questions:

- **G-ONNX / G-MEMORY:** S2 performance, peak memory, and stability on real Android arm64 devices.
- **G-LICENSE:** MobileCLIP2 weights and ONNX derivatives are under the Apple Machine Learning Research Model License (research only). Conversion does not remove the limits. A commercial or general-product release needs separate permission or a different model. See [references/mobileclip2-license.md](references/mobileclip2-license.md).
- **G-STORAGE:** Android primary shared-storage lock, rename, fsync, recovery, and cache behavior with Termux.
- **G-FDROID:** F-Droid build and policy verification, including ONNX Runtime and usearch.
- **G-SD:** Removable SD support only after device validation. 1.0 targets primary shared storage first.
