# UI Architecture Plan: Shared Core, GPUI Desktop, Compose Android

Status: planning document for the post-CLI-finalization phase. Baseline code has the move engine,
reversible staging, review decisions, workspace split (`crates/sift-core`, `crates/sift-cli`),
typed errors, semantic feature gate, license audit, and 11k move/undo safety gate completed.

## 1. Shared Product Contract

Both GPUI desktop and Android Compose follow the same flow:

1. Setup: choose scan roots, media output, data/cache dirs, permissions. On Android use app-private dirs plus MediaStore/SAF grants.
2. Overview: media counts, date range, duplicate plan summary, review-only count.
3. Plan preview: dry-run always first; show counts, groups, conflicts, destination layout, removable vs review-only.
4. Review: keep/approve duplicates; decisions stored in `<data-dir>/manifests/review.decisions.json`.
5. Apply: explicit confirmation; progress with cancel; operation id; per-item result.
6. Result: moved/restored counts and typed errors.
7. History/Undo: operations from journal; undo refuses edited destinations and occupied sources.
8. Settings: granularity year/month/week, output layout, include videos, review policy, dry-run preference.

Invariants:
- Dry-run default; no mutation without explicit apply/confirm.
- No overwrite; source hash revalidation fails closed on changes.
- Move-first; copy only as cross-volume transport; duplicate staging reversible.
- Every apply is journaled with operation id and undoable.
- No cloud/network in normal operation; no semantic model in Android v1.
- Typed error codes and versioned plan/report schemas are the UI contract.

## 2. Core Service API Prerequisite (Phase 9 completed)

Completed in Phase 9 (2026-12-25):
- `sift-core::service::{CoreConfig, Engine}` owns data-dir lock + opened catalog and runs reconcile/JSONL repair in `open`.
- Typed requests/reports: scan, plan dedup, plan dates, review, apply, undo, history (`Engine::history`), dates/clean/run/audit/eval/doctor, semantic wrappers.
- `ProgressEvent { op_id, phase, done, total, unit, message }` via `Progress::events` callback; `CancelToken`; cancellation checked across scan, dedup, dates, moves, undo, review, clean, and semantic entry points; `ErrorCode::Cancelled`.
- No clap in `sift-core`; CLI owns `ValueEnum` wrappers and formats/prints reports. CLI commands now call `Engine`; status remains read-only when lock busy.
- Operation history from SQLite journal is exposed (`Engine::history` -> `HistoryEntry`).

Undo batching (completed in batch 8) is part of this prerequisite: 11k undo dropped from 447.7 s to
127.0 s by batching 256 entries, verifying each source hash once, syncing parent dirs per batch, and
updating journal statuses/paths in one transaction. Reconcile handles `undo:move` intents.

## 3. GPUI Desktop

### One-window Material 3 expressive redesign (2026-12-26)

- Removed the sidebar and side details panel. One window now has a custom title bar: app mark, centered floating pill tabs, hamburger, minimize, maximize, close. Active media expansion replaces tabs with back, filename, and window controls.
- Tabs are Library, Sort, Dedup, History, plus AI only when built with `--features semantic`. Settings, Audit, and Doctor live under the hamburger menu. Settings is an overlay.
- Dynamic color generates Material 3 light/dark tonal roles from a seed color selected in Settings. Theme can follow system or force light/dark. Layout uses tonal surfaces, rounded cards, and pill controls. Grid expansion keeps short ease-out transitions only, with no spring or overshoot.
- New launches do not scan the current directory and do not show the first random image. Library shows `Choose pictures folder`. Choosing a folder starts catalog scan and asks for an output folder. Apply sheets show the destination and allow changing it before confirmation.
- Output folders no longer default to `sift-archive` in the GUI. `fsutil::place_no_replace` copies through a synced temp and no-replace rename; organize and cluster no longer create hardlinks.
- Backend reachability: Library scan, Sort year/month/week preview/apply, Dedup kind toggles/preview/stage/clean/review, AI model download/index/cluster/label/plan/apply (semantic feature), History undo, menu audit/doctor. Video files appear in the bento grid with ffmpeg frame thumbnails.

### Focused workflow pass (2026-12-26)

- Removed persistent logo and app name from the window chrome. The top floating pill bar is always visible: Photos, Duplicates, Dates, optional Tags, History. Hamburger menu: Settings, Audit, Doctor, Close, About sift last. No sidebar.
- Fixed comfortable density and typography: 48 px controls, 64 px title bar, 44 px pills, 16 px body text, 28 px metrics. Tile density setting removed. Photos toolbar removed; folder choice auto-scans, scan/rescan/output buttons removed, one photo/video count only.
- Duplicates: standard labels; auto plan on entry and match-chip changes. In-app review carousel with large keeper/duplicate previews, Keep both / Remove copy per candidate, progress, immediate per-copy decision save, and one Remove N copies action. Core decisions schema v2 and clean now honor per-copy decisions for all groups.
- Dates: granularity changes auto-preview; no Preview button; one Sort files apply.
- Tags: structured tag editor (add name/prompts, remove tag), one explicit model download, one Tag photos action that indexes and classifies, optional Copy tagged. Cluster/plan plumbing removed from primary UI.
- History: grouped operation cards by operation id; selective per-operation undo via `Engine::undo_operation`; no refresh button or per-file table.
- Navigation writes one operation id per move batch or clean run so history groups correctly.

### Linux Material Design 2 desktop MVP (2026-12-25)

- `crates/sift-gpui` is now the Linux Wayland GPUI desktop MVP using pinned `gpui-kit = 1.1.0`
  (`gpui = 0.3.0`, `gpui-component = 1.1.0`; requires Rust 1.101+) and `sift_core::service::Engine`.
  Non-Linux targets compile a stub so the required CI matrix stays slim.
- Worker thread owns `Engine` (data-dir lock + catalog) and receives commands; UI foreground polls the
  message channel and receives `ProgressEvent`s. Cancel token cancels in-flight operations; operations
  return typed `UiError` codes; startup recovery note and sync of overview/history are shown.
- Google Material Design 2 tokens (`design.rs`): primary `#6200EE`, primary variant `#3700B3`,
  secondary `#03DAC6`, error `#B00020`, Roboto, 4dp corners, primary app bar, tabs, elevated cards/shadows,
  bounded 48-image LRU cache, and MD2 colors pushed into the GPUI theme global.
- Screens: Library (virtualized 10k thumbnail grid, filter tabs, OPEN FOLDER/RESCAN), Overview (catalog and
  plan/date/history counts, SCAN ROOT), Plan (Dates / Duplicates / Review tabs, dry-run plans, confirm before
  apply dates or dedup staging, review page generation), History (journal rows, confirm before undo),
  Settings (year/month/week granularity, paths, policy notes), plus progress sheet with CANCEL.
- Headless model tests cover navigation, confirmations, progress/payload transitions, cancellation/error
  handling, overview/history sync; worker test covers open/scan/cancel/plan/apply/undo/history end to end.
- Still pending: Windows/macOS GPUI, release packaging, Android UI; no semantic model UI in GPUI v1.

### Target Plan

- New workspace crate `crates/sift-gpui` depending directly on `sift-core` (default slim features, no FFI).
- Background executor or worker thread runs core operations; progress events flow over a channel to GPUI foreground.
- Screens: onboarding/roots, overview, plan preview (Dates/Duplicates/Review tabs), progress sheet with cancel,
  result/history with undo, settings.
- Reuse data-dir manifests/catalog; never write UI files into media output.
- Verify GPUI support on Linux/Wayland, macOS arm64, and Windows before promising all three; keep CLI fallback.
- Tests: view-model/state reducer tests headless; smoke launch; no semantic in v1.

## 4. Compose Android

Prerequisite phases:
- Storage spike: MediaStore query (dates, size, MIME, relative path, volume), ContentResolver BLAKE3 streaming,
  platform thumbnail/dHash decode, permissions API 29-35, `createTrashRequest`/`createWriteRequest`, SAF tree move/copy.
- Core storage abstraction: `MediaBackend` trait for inventory, content read, signature/thumbnail, move, trash,
  verify, fsync capability. Desktop `LocalFs`, Android adapter. Exclude Android from Freedesktop `trash` cfg.
- Catalog identity: stable MediaStore id/content URI plus current location; do not key Android on POSIX path.
- FFI: prefer UniFFI for typed API + progress callbacks; fallback JNI if build/toolchain issues.
  Build `aarch64-linux-android` and emulator `x86_64`, bundled SQLite, no semantic feature.
- Background: WorkManager/ForegroundService; Flow/StateFlow progress; cancel on scope cancel.

Compose MVP screens mirror GPUI: permissions/roots, overview, plan preview, apply confirmation with progress/cancel,
result/history/undo, settings. Permissions state machine: read media, SAF grant, MediaStore write/trash consent;
never request MANAGE_EXTERNAL_STORAGE for Play unless unavoidable. No ONNX/model; video perceptual dedup deferred;
exact dedup streams full hash. Emulator tests API 29/30/33/34/35, permission denied/granted, trash consent,
interrupted WorkManager, undo conflicts, multi-volume. Gate: 1k+ media full flow on device/emulator with 0 data loss.

## 5. Roadmap After CLI Finalization

- Phase 8 (completed): undo batching + safety tests; 11k undo 127 s.
- Phase 9 (completed): core service API (`service::{CoreConfig, Engine}`), progress events, cancellation, history, typed errors, clap removed from core; CLI migrated to thin consumer.
- Phase 10: GPUI desktop MVP (state model, screens, workers, tests, release builds). Linux SVG/Bento MVP done (2026-12-25); one-window Material 3 expressive shell with dynamic color and optional AI tab done (2026-12-26). Windows/macOS/release packaging remain.
- Phase 11: Android MediaStore/SAF storage adapter + FFI bridge + instrumentation.
- Phase 12: Compose MVP + signed APK/AAB + device gate.
- Phase 13: release industrialization (CI Linux/macOS/Windows/Android, signed desktop/Android, 1M benchmark, pilots).

## 6. Open Questions for Review

1. GPUI OS priority and Windows GPUI maturity; start GPUI before or after core service API? Linux Wayland one-window Material 3 shell done (2026-12-26); fill pilot usability findings and platform packaging next.
2. UniFFI vs JNI; Kotlin-owned MediaStore moves vs Rust trait callbacks.
3. Android v1 scope: MediaStore-only or SAF trees; min SDK 29 vs 30; exact hash only or image dHash.
4. Confirm semantic UI excluded from GPUI v1 too? Yes, GPUI desktop MVP has no semantic screens; CLI semantic commands remain opt-in.
5. macOS CI runner: required `macos-15-intel` slim job only; advisory `macos-15` arm64 job removed after queuing stale repeatedly.
6. Confirm restore/update of `docs/benchmarks-results.json` (now refreshed with slim release results).
