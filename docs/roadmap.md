# Sift Cross-Platform Roadmap

Status: 2026-12-25

## 1. Executive Assessment

Sift is ready for a production-hardening pass of the GPUI Linux desktop and for
architectural Android implementation. It is not yet ready to call macOS, Windows,
or Android a supported platform.

| Area | Readiness | Evidence |
|---|---:|---|
| Rust core engine | Ready for GUI/FFI integration | `crates/sift-core/src/service.rs` exposes `Engine`, typed progress/cancellation, typed errors, history, and mutating operations |
| File safety | Mature, needs real-device/pilot validation | no-overwrite move, source hash revalidation, journal/undo/recovery, SQLite transactions, 11k undo batching |
| CLI | Product-capable | thin CLI over `Engine`, JSON reports, dry-run/apply, doctor/audit/status |
| Linux GPUI desktop | MVP / Linux pilot | `crates/sift-gpui`, GPUI/GPUI Kit and Material 2 MVP; worker thread, model/reducer tests, 10k library limit |
| macOS GPUI desktop | Compile stub only | `sift-gpui` is excluded on non-Linux; core CI compile is required but runtime support is unproven |
| Windows GPUI desktop | Compile stub only | `sift-gpui` is excluded on non-Linux; no native desktop launch, packaging, or sign-off |
| Android / Kotlin / Compose | Not started in source | no Android Gradle module, Kotlin source set, Compose UI, JNI/UniFFI bridge, or Android instrumentation |
| Android storage | Architectural design only | no `MediaStore`, `ContentResolver`, SAF, or platform-media backend implementation |
| Release/distribution | Partial | CLI CI matrix and packages exist; desktop installers/signing/updaters and Android APK/AAB pipeline do not |

## 2. Architecture Decisions That Must Remain Fixed

These rules are not optional UI preferences:

- **Shared kernel:** keep `sift-core` responsible for scanning, plans, catalog,
  journaling, reconciliation, undo, typed errors, and progress/cancellation.
- **Platform adapter:** storage, permissions, thumbnailing, trash/restore, and
  MediaStore/SAF identity belong behind a platform interface.
- **Desktop adapter:** GPUI should call `sift_core::service::Engine` only; it
  should not read/write catalog or journal internals directly.
- **Android adapter:** no Android UI should call POSIX-path assumptions directly.
  The Rust catalog must use stable platform identities plus current locations.
- **Dry-run first:** every mutating operation requires an explicit apply action.
- **No overwrite:** conflict, source-changed, source-missing, and permission
  states must remain typed and visible.
- **Journaling:** every mutation intent is committed before mutation; recovery
  adopts or rolls back interrupted work.
- **Hash verification:** source and destination content are revalidated around
  moves and restores.
- **Offline and local:** no cloud, account, analytics, or remote file transfer in
  the normal product path.
- **Semantic is opt-in:** Android v1 and desktop default builds must not require
  ONNX, model download, or the `semantic` Cargo feature.

## 3. Required Core Improvements

### P0: turn the service API into a true platform boundary

Create or refine these keywords in `sift-core`:

- `MediaBackend`, `MediaHandle`, `MediaIdentity`, `MediaLocation`
- `InventoryItem`, `ThumbnailRequest`, `MediaReadHandle`
- `place(move/copy/hardlink)`, `trash`, `restore`, `verify`, `fsync`
- `MediaErrorCode`, `PermissionErrorCode`, `StorageVolume`
- `CapabilityFlags`: local_fs, content_uri, saf_tree, move_request,
  write_request, trash_request, thumbnail

Required changes:

1. Separate pure catalog/planning logic from direct `std::fs::` mutation.
2. Add a trait or backend dispatch so Android can inventory and mutate through
   Kotlin/MediaStore/SAF while desktop uses `LocalFs`.
3. Replace POSIX-path-only assumptions in public model types with:
   `platform_id`, `uri`, `display_name`, `relative_path`, `volume_id`,
   `mime_type`, `captured_at`, `size`, `hash`.
4. Keep stable content identity by hash and stable platform identity by URI/id;
   do not assume one row means one POSIX path forever.
5. Make cancellation cancelable across Rust, GPUI channels, UniFFI callbacks,
   JNI future handles, and Android `CoroutineScope`/WorkManager.
6. Expand `ErrorCode.classify()` into structured Rust errors instead of matching
   English text in a UI. Keep all UI-facing codes stable:
   `invalid_input`, `not_found`, `conflict`, `source_changed`,
   `source_missing`, `disk_full`, `permission`, `catalog_busy`,
   `cancelled`, `io`, `internal`.
7. Add operation IDs to every UI result and include those IDs in history,
   manifests, logs, and support bundles.
8. Add plan schema versions and backend/schema migration tests.
9. Add retained in-progress operation metadata so UI restart can offer resume,
   recover, or confirm-without-guessing.

### P0: crash and storage safety

Add platform-neutral tests for:

- interrupted move/copy/hardlink;
- crash after journal intent, before status, after status;
- destination appears during apply;
- source edited between plan and apply;
- source removed during apply;
- source and destination on different volumes;
- disk-full and quota-full;
- permissions revoked mid-operation;
- app foreground/background process death;
- stale plan and stale catalog identity;
- catalog lock loss or database busy;
- journal JSONL repair mismatched with SQLite;
- undo after destination edit or recreation.

Exit gate: all safety failures are represented in typed reports, no overwrite,
no silent success, no permanent deletion outside an explicit OS trash request,
and no operation loses a source silently.

### P1: benchmarks and correctness

Automate the existing 1M-file target and publish machine-readable:

- throughput: scan, exact hash, dHash, date plan, dedup plan, apply, undo;
- peak RSS and heap/allocation behavior;
- catalog size and WAL growth;
- 1k/10k/100k/1M row tests;
- Android emulator and physical-device equivalents;
- real-photo precision/recall data, not only synthetic fixtures;
- exFAT/FAT32/SD-card/SAF/MediaStore behavior.

Keep the existing `docs/10-benchmarks.md` and
`docs/benchmarks-results.json` current. Do not report a benchmark as a release gate
unless environment, OS, filesystem, Rust target, and hardware are recorded.

## 4. GPUI Desktop Roadmap

### P0: Linux Wayland MVP to pilot-ready

Target: Linux Wayland, Rust 1.101+, GPUI 0.3.0/GPUI Kit 1.1.0.

Complete:

- real-folder smoke test on at least 10k photos and 1k videos;
- onboarding for root, out, data, and cache directories;
- stable folder picker and validation;
- path redaction or copy controls for support bundles;
- complete confirmation copy showing operation and impact counts;
- one in-flight operation only; disable conflicting navigation/actions;
- cancel at all phases, not only before worker dispatch;
- display partial success with per-item typed errors;
- background worker shutdown on window close;
- startup recovery and stale lock error visible and actionable;
- refresh overview/history after every mutating operation;
- persist user settings;
- keyboard navigation and focus order;
- high-DPI scaling and window resize;
- accessible labels, contrast, screen-reader text where GPUI supports it;
- thumbnail cache limits measured by peak RSS;
- HEIC/HEIF/AVIF decode failure states.

Acceptance gate:

1. fresh install;
2. scan;
3. date dry-run;
4. date apply;
5. duplicate dry-run;
6. duplicate apply;
7. review;
8. undo;
9. restart during/after recovery;
10. cancel;

No data loss or unconfirmed mutation in a pilot workbook of real media.

### P1: macOS and Windows

Before enabling the GPUI crate, prove:

- real build and launch;
- native file picker;
- OS theme/font behavior;
- trash and restore;
- no-replace rename and copy fallback;
- external volume behavior;
- app lifecycle and app data locations;
- code signing;
- installer/uninstaller;
- high-DPI behavior;
- GPU/Wayland/X11 fallback policy.

Deliver OS-specific jobs in CI:

- macOS arm64 runtime smoke and unsigned package;
- Windows x86-64 runtime smoke and signed package;
- Linux x86-64 and arm64 runtime smoke.

Do not use the existing non-Linux stub as evidence of platform readiness.

### P1: desktop packaging and update

Create release artifacts:

- Linux AppImage and `.deb` or Flatpak;
- macOS `.dmg` plus signed/notarized `.app`;
- Windows MSIX or signed installer;
- SHA-256 checksums;
- release notes;
- uninstaller;
- crash/support export;
- app settings migration;
- update channel strategy with signature verification.

Existing `scripts/package.sh` and `scripts/release.sh` cover CLI release work,
not desktop distribution and need desktop-specific variants.

## 5. Android / Kotlin / Compose Roadmap

### P0: storage spike

Create an Android module that proves all APIs before UI implementation.

Minimum SDK decision:

- recommended: API 29/Android 10 as baseline;
- API 30+ for scoped storage semantics;
- API 33+ for granular photo/video read permissions;
- API 34/35 for device behavior and request policies.

Storage spike keywords:

- `MediaStore.Images.Media`, `MediaStore.Video.Media`
- `_ID`, `_DATA` where available only for diagnostics, `DATE_TAKEN`,
  `DATE_ADDED`, `SIZE`, `MIME_TYPE`, `RELATIVE_PATH`, `VOLUME_NAME`
- `ContentResolver.openTypedAsset`
- `ContentUris.withAppendedId`
- `MediaColumns.GENERATE_MIPMAPS` and thumbnail APIs
- `READ_MEDIA_IMAGES`, `READ_MEDIA_VIDEO`, `READ_EXTERNAL_STORAGE`
- `READ_MEDIA_VISUAL_USER_SELECTED`
- `ACTION_OPEN_DOCUMENT_TREE`
- `DocumentFile`
- `createWriteRequest`, `createTrashRequest`
- `IS_PENDING`, `IS_TRASHED`
- app-private cache and no-manage-media policy

Exit gate:

1. enumerate 1k+ files;
2. hash via `ContentResolver` stream;
3. obtain platform thumbnails and dHash input;
4. move within an owned location;
5. trash and restore one file;
6. deny, grant, partially grant, and revoke permissions;
7. survive API 29/30/33/34/35 emulator flows;
8. cancel and interrupt WorkManager.

### P0: Rust/Android bridge

Choose one bridge and document it:

- Preferred: UniFFI generated Kotlin bindings for typed records, callbacks,
  error enums, and cancellation.
- Fallback: JNI only for a deliberately small ABI.

Create these crates/modules:

- `crates/sift-android` or `crates/sift-ffi`
- Android target configuration for `aarch64-linux-android`
- optional emulator ABI `x86_64-linux-android`
- Android NDK/CMake/Clang toolchain
- bundled SQLite build for Android
- dependency feature matrix with `semantic = false`

Bridge requirements:

- no high-frequency callback per file; aggregate progress and checkpoint updates;
- export typed models rather than JSON strings;
- cancellation is an object or handle, not a detached thread;
- one service instance owns the engine lock;
- WorkManager or ForegroundService invokes one operation at a time;
- Android process death must leave journal/catalog recoverable;
- bridge calls do not hold JNI/UniFFI callbacks across blocking operations;
- all backend mutations occur through Kotlin/JVM-owned MediaStore/SAF or are
  passed as explicit operations to Rust for local app-private storage.

Do not start by calling desktop POSIX paths from Kotlin. Implement the storage
adapter first.

### P1: Compose module

Create:

```text
android/
  app/
  core/design/
  core/storage/
  feature/onboarding/
  feature/overview/
  feature/plan/
  feature/review/
  feature/history/
  feature/settings/
  instrumentation/
```

Package names and public classes should use clear product boundaries:

- `MainActivity`
- `SiftApplication`
- MVVM or MVI `StateFlow`/`UiState`
- `SiftRepository`
- `MediaStoreBackend`
- `SafBackend`
- `PermissionStateMachine`
- `SiftWorker`
- `SiftForegroundService`

Mirror the GPUI flow:

1. onboarding and permission state;
2. overview;
3. dry-run plan preview;
4. conflicts and review;
5. explicit confirmation;
6. progress and cancel;
7. partial/result summary;
8. history/undo;
9. settings.

Compose implementation requirements:

- Material 3 or product-specific design system;
- edge-to-edge and 15/16dp content;
- dynamic color plus fixed light/dark accessibility tokens;
- responsive phone/tablet layouts;
- large media grid with paging and thumbnail cache;
- `rememberSaveable` and ViewModel state recovery;
- no mutation in ViewModel alone;
- `StateFlow`/`Flow` progress;
- ForegroundService notification for long operations;
- notification permission is separate and not required for core operation;
- WorkManager resume/retry only for resumable operations;
- preserve confirmation across process restart.

### P1: Android catalog and storage identity

Catalog schema additions:

- `platform_id`
- `content_uri`
- `volume_id`
- `relative_path`
- `display_name`
- `mime_type`
- `is_pending`
- `is_trashed`
- `last_seen_uri`
- `identity_conflict`

Rules:

- hash is content identity;
- MediaStore ID/URI is platform identity;
- captured date fallback uses `DATE_TAKEN`, EXIF, filename, then `unknown`;
- `_DATA` is not a stable primary key;
- URI moves, SAF moves, and app-private moves must update or invalidate identity
  safely;
- if Android refreshes a URI, the catalog records a location transition, not a
  silent new file.

### P1: Android permission UX

Implement one explicit state machine:

- read denied;
- read granted;
- partial visual selection;
- write/trash consent needed;
- SAF tree required;
- storage unavailable;
- selected tree revoked;
- MediaStore return pending.

For Android v1:

- request image/video read only for the selected scope;
- prefer MediaStore write/trash requests over broad storage access;
- do not request `MANAGE_EXTERNAL_STORAGE`;
- if SAF is necessary, explain and remember the exact tree grant;
- partial access must clearly state which media is excluded;
- no apply action while required write/trash consent is absent.

### P1: Android acceptance gates

Build and run on:

- API 29 emulator;
- API 30 emulator;
- API 33 emulator;
- API 34 emulator;
- API 35 emulator;
- at least one physical arm64 phone;
- internal storage;
- removable SD card if available;
- downloaded/DCIM/Pictures/Screenshots trees;
- app-private storage.

Hard gate:

- 1k+ media end-to-end;
- exact and near-duplicate plan;
- date plan/apply/undo;
- denied/regranted/revoked permissions;
- interrupted WorkManager;
- process restart during apply;
- MediaStore trash consent;
- SAF tree revoke;
- no duplicate, overwrite, or silent loss.

### P2: Android release

- Play/App Bundle signing;
- API 35 compatibility;
- Play policy audit;
- privacy/data safety;
- permission declarations;
- 64-bit native libraries;
- AAB size and startup time;
- Play Console internal/closed tracks;
- signed APK for sideload build;
- ProGuard/R8 and native symbol retention;
- deterministic reproducible build;
- Play backcompat and scoped storage test matrix.

No Play submission until a real-device zero-loss gate passes.

## 6. Cross-Platform UI Contract

All frontends should consume the same view-model concepts:

- `SetupState`
- `OverviewState`
- `PlanState`
- `ReviewState`
- `ConfirmationState`
- `ProgressState`
- `ResultState`
- `HistoryState`
- `SettingsState`
- `ErrorState`

Stable payload fields:

- operation id;
- phase;
- done/total/unit;
- plan counts;
- apply counts;
- conflict count;
- skipped count;
- error count and typed code;
- cancellation state;
- recovery state;
- history entry status.

GPUI and Compose may differ in navigation and visual framework, but they must not
invent different safety semantics or report success where the core reports partial
failure.

## 7. Testing Matrix

### Unit

- `sift-core` planning, catalog, journal, move, undo, error, progress;
- GPUI headless `AppModel` and worker tests;
- Kotlin ViewModel/permission state machine;
- bridge serialization and cancellation;
- schema migrations.

### Integration

- CLI black-box;
- GPUI Linux launch and worker end-to-end;
- Android instrumentation;
- cross-volume and external storage;
- signed package install/uninstall.

### Pilots

Start with a user-controlled, reversible dry-run-first workbook:

- 10k+ mixed photo library;
- raw/HEIC/HEIF/AVIF;
- videos;
- duplicate directories;
- renamed files;
- external drive;
- cloud-synced folders;
- offline roots;
- mixed date metadata.

Record every conflict and error; no issue can be closed solely by a unit test.

## 8. Release Phases

### Phase 0: complete and verify

- core contract and safety;
- Linux GPUI pilot;
- macOS/Windows core parity;
- benchmark baseline.

### Phase 1: GPUI desktop beta

- Linux Wayland real-photo pilot;
- Windows runtime preview;
- macOS runtime preview;
- package/sign each supported OS;
- support bundle and crash reporting policy.

### Phase 2: Android storage spike

- MediaStore inventory;
- exact hashing;
- thumbnail/dHash;
- SAF write/trash;
- bridge target builds;
- emulator and physical device safety proof.

### Phase 3: Compose MVP

- setup/permissions;
- overview;
- plans;
- review;
- confirmation;
- progress/cancel;
- history/undo;
- settings.

### Phase 4: Android beta

- signed APK/AAB;
- internal test track;
- API 29-35 matrix;
- 1k+ real-device gate;
- accessibility and battery review.

### Phase 5: releases

- desktop beta and Android beta;
- support and issue triage;
- benchmark 1M;
- real-photo accuracy report;
- updater and package channels;
- production sign-off.

## 9. Immediate Next 30 Days

1. Run the Linux GPUI app against a real 10k+ photo folder and record every bug.
2. Add screenshot/screen review coverage to every GPUI screen.
3. Add GPUI package metadata, Linux desktop entry/icon, AppImage packaging,
   and Linux arm64 build.
4. Replace or supplement message-string error classification with structured
   backend errors.
5. Add Android Gradle and `cargo ndk`/Cargo target scaffolding.
6. Implement a read-only MediaStore inventory spike before mutation code.
7. Implement the Rust `MediaBackend` abstraction and `LocalFs` adapter.
8. Implement UniFFI proof for one read-only operation and one progress callback.
9. Implement Android permission state and SAF grant state UI.
10. Build 1k-, 10k-, 100k-, and 1M-file benchmarks into CI artifacts or a
    dedicated benchmark workflow.

## 10. Go/No-Go Criteria

### GPUI Linux

Go when: real-folder pilot passes, cancel and recovery are proven, package installs,
and there are no overwrite or hash-revalidation regressions.

### GPUI macOS/Windows

Go when: each OS launches a real build, performs apply/undo safely, packages
sign and install, and passes the platform CI matrix.

### Android Compose

Go when: MediaStore/SAF behavior is proven in the emulator matrix and on a
physical arm64 device, the bridge cancels/process-death safely, and apply/undo
has a zero-loss gate.
# Roadmap

Status: 2026-12-25.

## Done

- Command-line sorter for photos and videos.
- Exact and near-duplicate detection. Video check.
- Date sort by year, month, or week.
- Dry-run first. Apply needs confirmation.
- Hash check before move and restore.
- No-overwrite moves. Safe rename, hardlink, and copy paths.
- Journal, crash recovery, and undo.
- Data folder lock for one writer at a time.
- Core service layer that the command line and desktop app share.
- Progress events, cancel token, typed errors, and action history.
- Bento-style photo grid with background thumbnail cache.
- Search, filters, tile size, floating details card, and one-window pill tabs (sidebar removed 2026-12-26).
- Light, dark, and system themes. Saved UI settings.
- Keyboard shortcuts and focus states.
- Linux, macOS, and Windows CI for the default build.

## Next

1. Test the desktop app on a real photo folder with a pilot user.
2. Fix issues from the pilot.
3. Build the Android app. Use MediaStore for media and dates.
4. Add release packages for Linux and Windows.
5. Add a 1M file benchmark.
6. Add desktop app support for macOS and Windows.

## Open checks

- Test moves on a real exFAT or FAT32 drive.
- Check the desktop app with a manual screen review.
- Test a full release package install.
- Add more real-photo accuracy checks.

## Rules

- Keep dry-run as the default.
- Ask before an apply action.
- Do not overwrite a file.
- Check content before a move or restore.
- Record every file action in the journal.
- Keep the command line as a fallback.
- Do not use a server or cloud service.

## Update 2026-12-25: icon sidebar, asymmetric bento, photo preview

- The sidebar uses icons. It shows icons and labels at 224 px when open. It shows icons only at 56 px when closed. The sidebar does not resize.
- The header has only the light and dark theme button. Open Settings from the sidebar.
- The Library grid uses asymmetric bento bands with mixed tile sizes. The layout is stable for each filter and column count.
- Select a photo to open a large preview. Use the arrow keys or Previous and Next to move between photos. Press `Esc` or Close to return to the grid.
- UI settings save the theme, sidebar open state, tile size, details panel, and last screen. Old `sidebar_width` fields are ignored.

## Update 2026-12-25: in-grid photo expansion

- Remove the full-window photo preview overlay and arrow-key preview navigation.
- Select a photo to expand its tile inside the bento grid. The tile spans up to 5x5 cells and uses a cached 1024 px thumbnail.
- Select another photo to move the expansion. Select the expanded tile again or press `Esc` to collapse it.
- Bands before the expanded tile keep their layout. Tiles after it flow below the expanded band.

## Update 2026-12-25: smooth dynamic bento expansion

- Choose the expanded tile span from the column count, cell size, gap, and visible grid height. Cap at 5x5 cells, fit rows to the window, and keep neighbor columns when possible.
- Anchor the expanded tile around the clicked tile center. Pack neighbors into free strips beside the expanded tile, then continue normal bands below. Bands before the clicked band keep their normal layout.
- Animate each layout change with a 220 ms ease-out transition. The expanded tile grows from the clicked tile rect. Visible neighbors slide from old rects to new rects. Entering and leaving tiles fade. Scroll eases to center the expanded band.
- Click another photo to retarget the expansion. Click the expanded tile or press `Esc` to collapse it with the reverse animation. Filter, search, navigation, resize, and density changes cancel the transition.

## Update 2026-12-26: focused duplicate, date, tag workflow

- Remove logo and persistent app name. Tabs renamed Photos, Duplicates, Dates, Tags, History; floating pill bar never hides. Menu adds Close and About sift last.
- Fixed comfortable Material 3 sizes; remove tile density setting and Photos toolbar actions (scan, rescan, output, search, filters). One media count.
- Duplicates review carousel with per-copy Keep both / Remove copy, schema v2 decisions, clean honors decisions. Auto plan on tab entry and match-chip changes. Dates auto-preview on granularity change. Tags structured editor and single Tag photos pipeline. History grouped operations with selective undo.
- Core adds review group API, per-copy decision validation, operation summaries, filtered undo, structured taxonomy load/save.

## Update 2026-12-26: one-window Material 3 expressive shell

- Remove the sidebar and fixed right details panel. Add a custom title bar with app mark, centered floating pill tabs, hamburger, and working minimize, maximize, and close controls. Media expansion replaces tabs with back, filename, and window controls.
- Tabs: Library, Sort, Dedup, History, plus AI when built with the optional `semantic` feature. Settings, Audit, and Doctor are in the hamburger menu. Settings opens as an overlay.
- Dynamic color settings generate Material 3 light and dark tonal roles from a selected seed color. Remove MD2 hardcoded palette. Keep short ease-out grid transitions; no spring or overshoot.
- Fresh launches never scan the current directory or show the first arbitrary photo. Empty Library says `Choose pictures folder`. Choosing a library folder starts scan and asks for an output folder. Every apply confirmation shows the destination and offers Change.
- Remove GUI output default. `fsutil::place_no_replace` copies to a synced temp and renames without overwrite; organize and cluster no longer create output hardlinks. UI hides internal move-link counts.
- Video files join the bento grid with ffmpeg thumbnails. Labels stay under three words. Backend reachability: scan, Sort granularity preview/apply, Dedup kind toggles/preview/stage/clean/review, AI download/index/cluster/label/plan/apply, History undo, Audit, Doctor.
- UI settings migrate to seed color and folder choices; old sidebar fields are ignored. Output folder is required before Sort, Dedup Stage, and AI label apply.

## Update 2026-12-25: dimension-aware bento expansion

- Expanded tile shape follows photo orientation. Landscape photos grow wide, portrait photos grow tall, and square photos stay near square.
- Span selection tries candidate rectangles within the visible grid footprint. Landscape requires more columns than rows, portrait requires more rows than columns, and square stays near equal. Selection picks the largest candidate within 15% aspect error, then closest aspect as fallback.
- Image dimensions come from the thumbnail decode cache or a header-only probe on first click. Cache keys use path and modified time. Rescan clears the cache. Details panel shows dimensions and orientation.
- Expanded tile uses `Contain` to show the full photo. Normal grid tiles stay `Cover`. Expanded thumbnails use 1024 px, or 1536 px when the tile is wider than 1024 px.
- Animation, side-strip packing, scroll centering, and collapse stay the same with wide and tall shapes.
