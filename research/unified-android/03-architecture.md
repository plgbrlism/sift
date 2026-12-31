# Architecture

Status: Draft. The target architecture uses proposed component boundaries.

## Current code layout

### sift 0.3.1

```text
crates/
  sift-media-core/   Rust library, catalog, plans, moves, journal, undo, semantic
  sift-media/        CLI, clap parsing, human and JSON output, manifests
docs/                Product documents and JSON schemas
scripts/             Packaging and release scripts
```

`service::Engine` wraps the catalog, lock, reconcile, and operation methods. `Progress` can emit events to a callback. The CLI uses the same engine through direct calls.

### Photo Sorter 1.0.0

```text
core/    Pure Kotlin sorting rules, plans, journal, executor, undo, tests
app/     Android Compose UI, Jobs, JobService, MediaReader, settings, gallery refresh
```

The `core` module has no Android imports. The `app` module owns all Android APIs. `Jobs` keeps one job at a time. `JobService` holds a wake lock and shows a progress notification.

## Target component model

```text
                         +-----------------------------------+
                         |        sift-media-core            |
                         |  Rust library                     |
                         |  scan, metadata policy, catalog   |
                         |  plans, validation, moves         |
                         |  journal, undo, trash, semantic   |
                         +-----------------+-----------------+
                                           |
                 +-------------------------+-------------------------+
                 |                                                   |
      +----------v-----------+                            +----------v-----------+
      | sift-media (CLI)     |                            | sift-mobile-ffi      |
      | clap, text, JSON,    |                            | JNI + JSON facade    |
      | exit codes           |                            | progress and cancel  |
      +----------------------+                            +----------+-----------+
                                                                     |
                                                          +----------v-----------+
                                                          | Android app          |
                                                          | Compose, permissions |
                                                          | media decode adapter |
                                                          | jobs, notifications  |
                                                          | thumbnails, file UI  |
                                                          +----------------------+
```

### Ownership rules

| Concern | Owner | Rule |
|---|---|---|
| Media rules and mode selection | Rust core | Android sends input facts and options. Rust returns groups and destinations. |
| Destination path and collision | Rust core | Android must not compute target paths. |
| Capture-date policy | Rust core | Android decoders supply raw metadata or frames when needed. |
| Plan sealing and validation | Rust core | Android displays the plan and sends explicit edit operations. |
| Move, rename, copy, fsync | Rust core | Rust uses portable file APIs. No Android file move in shared modes. |
| Journal and undo | Rust core | Kotlin reads reports and event records. It does not write journal rows. |
| Library lock | Rust core | One writer per library. |
| Foreground service and wake lock | Android app | Kotlin keeps the process alive. Rust does the work. |
| Permissions and folder picker | Android app | Kotlin handles Android storage access and system UI. |
| Thumbnails and media playback | Android app | Kotlin decodes display thumbnails. Cache only. |
| Decoding for metadata, signatures, and frames | Rust core, with Android adapter | Rust defines inputs and algorithms. The Android adapter supplies pixels or frame files when the platform decoder is necessary. |
| Notifications and background lifecycle | Android app | Kotlin owns notifications and service state. |
| Translation of errors and state to copy | Android app | Android maps stable codes to user text. It must not invent new meanings. |
| Journal/task persistence | Rust core | Android can cache view state but not authoritative records. |

## Engine boundary

The shared core is the current `sift-media-core::Engine` plus new plan and library modules. Do not expose raw internal types to JNI. Use a versioned JSON facade.

```text
Kotlin SiftEngine
  -> JSON request with op and contract_version
  -> JNI nativeCall or nativeStartJob
  -> Rust facade validates the request
  -> Rust Engine method
  -> Rust report struct serializes to JSON
  <- Kotlin decodes into typed DTOs
```

Reasons for JSON over JNI:

- The CLI already serializes the same reports.
- The Android app and CLI can share golden fixtures.
- A contract test can compare plans and reports from both surfaces.
- The bridge can stay small when core types evolve.
- The JNI boundary can be limited to a few functions.

The JSON facade must not return one huge plan document to the UI. A 50,000-file plan is too large for one Compose state object. The facade exposes summaries and pages:

```text
library.open                 -> library summary
plan.create                  -> plan id, digest, counts
plan.summary(plan_id)        -> counts, warnings, groups page 0
plan.groups(plan_id, cursor) -> page of groups
plan.items(plan_id, cursor)  -> page of items and preview metadata
plan.edit(plan_id, edit)     -> updated plan summary and digest
plan.apply(plan_id)          -> job id
job.status(job_id)           -> state, progress, result summary
job.cancel(job_id)           -> accepted or conflict
undo.prepare(operation_id)   -> undo plan id, conflicts
undo.apply(plan_id)          -> job id
history.list(cursor)         -> operations
history.detail(operation_id) -> operation rows
review.list(cursor)          -> duplicate groups
review.decide(group, copy)   -> updated group
```

The names are proposals. The contract requirements are stable:

- **ARCH-01:** Every response has a `contract_version` and a stable result code.
- **ARCH-02:** Large collections are paged. The UI can request one page without loading all items.
- **ARCH-03:** Plan edits go through Rust validation and return a new digest.
- **ARCH-04:** A mutating job has a stable job id. Status reads do not mutate.
- **ARCH-05:** A job returns one final result even after cancellation or an error.
- **ARCH-06:** Kotlin must not write plan or journal files.

## Core modules and target changes

The current module map is in [references/sift-codebase.md](references/sift-codebase.md). The target adds or changes these areas:

| Area | Target work |
|---|---|
| `library` | New. Create, open, lock, validate, and identify a library root. No legacy-state migration path. |
| `paths` | New. Library-relative paths for catalog, plans, and journal. External paths are explicit exceptions. |
| `plan` | New. Shared sort-plan schema, seal, validate, edit, revision checks, and apply handoff. |
| `dates` and `timeline` | Keep calendar rules. Add Busy days. Move plan build into the shared plan model. |
| `modes` | New. Events, Location, Camera, Type, Extension, all-file date, and One by one queues. |
| `probe` | New trait boundary for raw media metadata and frame supply. Native default for CLI. Android adapter for platform decoders. |
| `scan` | Add all-file scanning, non-media rows, symlink and hidden rules, relative storage, and library rev. |
| `catalog` | Treat as derived index. Add plan/operation tables only if they can be rebuilt from portable records. |
| `dedup` | Keep algorithms. Rebase paths and integrate portable trash and review. |
| `review` | Keep decision schema and policy. Store decisions in portable library state. |
| `clean` and `trash` | Add portable trash. The old platform trash code may remain for an explicit desktop option, not as a legacy-state bridge. |
| `undo` | Add undo plans, dependency checks across operations, redo, and portable path records. |
| `semantic` | Keep `open_clip_inference`, `usearch`, and MobileCLIP2. Remove external-process assumptions for Android. Add virtual groups and materialization. |
| `organize` | Treat as a materialization plan. Copies or links only. Journal and undo removal of created copies. |
| `service` | Expose operations for CLI, FFI, and the job runner. Remove CLI-specific assumptions from progress and reports. |
| `progress` | Keep event callback and cancel token. Add job ids and serializable progress snapshots. CLI still uses stderr. |
| `ffi` | New `sift-mobile-ffi` crate. JNI, request validation, callback bridge, panic catch, and Android media adapter calls. |

## Media and metadata boundary

Do not try to run `ffmpeg`, `ffprobe`, or system `libheif` on Android. They are not present in the app sandbox. Do not port date policy into Kotlin.

Use this split:

| Data | Rust native path | Android path |
|---|---|---|
| File bytes and BLAKE3 hash | Rust direct file reader | Rust direct file reader |
| JPEG/PNG/WebP/TIFF/BMP/GIF EXIF date | Rust `kamadak-exif` | Same Rust reader |
| HEIC/HEIF/AVIF EXIF date and GPS | Rust EXIF reader; optional HEIF parser | Supported through the Android adapter if Rust cannot read the container |
| MP4/MOV creation date, duration, basic tags | Rust MP4 box parser in `video.rs` | Same Rust parser |
| Other video container metadata | Native tools where available | Android adapter returns probe fields |
| Image decode for signature and embedding | Rust `image`; dynamic `libheif` on desktop | Rust `image` first; Android adapter supplies normalized pixels for formats Rust cannot decode |
| Video keyframe extraction | `ffmpeg` on desktop | Android adapter uses `MediaMetadataRetriever` or `MediaCodec` and writes normalized frames to cache |
| Thumbnail display | Not applicable | Kotlin decodes and caches thumbnails for UI |
| One by one media viewer | Not applicable | Kotlin uses `VideoView` or Media3 and bitmap decode |

### Probe data, not policy

The Android adapter returns raw facts. Examples:

```json
{
  "path": "relative/path",
  "size": 12345,
  "mtime_ns": 0,
  "probe_recipe": "android-media-v1",
  "exif_date_time": "2026:12:30 14:05:00",
  "exif_date_time_original": "2026:12:30 14:05:00",
  "gps": {"lat": 0.0, "lon": 0.0},
  "camera_make": "Example",
  "camera_model": "Phone",
  "video_creation_seconds": 0,
  "has_time": true
}
```

Rust applies all precedence, range checks, time-zone rules, and source labels. The adapter cannot choose a date source or bucket.

### Frame recipe versions

Embedding and perceptual signatures depend on decode and frame extraction. The same file can produce different pixels with Rust and Android decoders. Store a recipe identifier with every signature and embedding key. Example: `android-video-frames-v1` or `ffmpeg-video-frames-v1`.

- **ARCH-07:** Exact dedup keys use only file content hash. They must be identical across surfaces.
- **ARCH-08:** Perceptual and embedding rows include `recipe_id`. A changed recipe creates new rows. It does not invalidate exact dedup data.
- **ARCH-09:** A failed platform decode records a per-item error. It does not stop the plan or drop the file silently.

## Data flow

### Sort plan

```mermaid
flowchart TD
    A["Select library"] --> B["Acquire library lock when work starts"]
    B --> C["Scan or update catalog"]
    C --> D["Plan mode in Rust"]
    D --> E["Seal sort plan"]
    E --> F["Android or CLI shows plan"]
    F --> G{"User chooses"}
    G -->|"Edit"| H["Rust validates edit and reseals"]
    H --> F
    G -->|"Apply"| I["Validate revision and sources"]
    I --> J["Write intents to journal"]
    J --> K["Move files with no overwrite"]
    K --> L["Record results and operation"]
    L --> M["Show result and Undo"]
    G -->|"Discard"| N["Plan remains in history as discarded"]
```

### Apply state

```mermaid
stateDiagram-v2
    [*] --> Sealed
    Sealed --> Applying: apply
    Applying --> Applied: all planned items complete
    Applying --> Partial: item errors or stop
    Applying --> Failed: fatal error before or during work
    Partial --> Undoable: operation recorded
    Applied --> Undoable
    Failed --> Undoable: some moves may exist
    Undoable --> Undoing: undo plan applied
    Undoing --> Undone: all items restore
    Undoing --> PartiallyUndone: some items fail
    Undone --> Redone: undo of undo applied
```

The operation record, not the plan state, is the source for History and Undo.

### Cross-surface flow

```mermaid
sequenceDiagram
    participant U as User
    participant A as Android UI
    participant F as JNI facade
    participant E as Rust Engine
    participant L as Library state

    U->>A: Review date plan and tap Apply
    A->>F: plan.apply(plan_id)
    F->>E: Validate revision, digest, sources
    E->>L: Write journal intents
    E->>E: Move files
    E->>L: Save operation and results
    F-->>A: job events and final result
    A->>F: history.list()
    F->>E: Read operations from library
    E-->>A: Shared CLI and Android history
```

## Concurrency and process model

- One library has one writer lock. Find the lock in `Sift/.sift/lock`.
- The lock covers a scan that writes the catalog, plan create, plan edit, apply, semantic indexing, review updates, and trash changes.
- Read-only status and plan display should not hold the lock if they can read a stable snapshot. Use atomic file reads. If a consistent catalog read needs the lock, use a short read-only lock or snapshot file.
- Android runs one mutating job at a time. Photo Sorter's `Jobs` single-job rule is a good default.
- CLI can read status while a job runs only if it does not need the writer lock. If it needs the lock, it returns `catalog_busy`.
- Android foreground service runs while a job is active. The Rust call runs on a worker thread. Kotlin never calls a blocking engine method on the main thread.
- On app process death, the journal and intents remain. The next open runs reconcile.

### Error boundary

- **ARCH-10:** No Rust panic crosses the JNI boundary. The facade catches panics and returns `internal` with a stable message.
- **ARCH-11:** Android maps Rust error codes to UI states. It must not parse error message text for logic.
- **ARCH-12:** Paths in JSON are UTF-8. Files with invalid UTF-8 names are reported with `invalid_input` and are not moved. CLI can offer a separate future tool for such names.

## Module dependencies and platform gates

The current `sift-media-core` has platform and tool assumptions that must move behind boundaries:

- `ffmpeg` and `ffprobe` process calls in `video.rs`.
- Dynamic `libheif` loading in `heif.rs`.
- `trash` crate target dependencies for platform trash.
- SQLite `rusqlite` bundled and migrations.
- `open_clip_inference`/`ort` and `usearch` native builds.
- `directories` is only in the CLI. Keep it out of core.

### Gates before code depends on these choices

| Gate | Question | Fallback if gate fails |
|---|---|---|
| G-STORAGE | Do file locks, atomic rename, fsync, recovery, and SQLite cache behavior work on Android primary shared storage and Termux? | Portable JSON/JSONL is already authoritative. Keep the catalog cache per surface if needed. Never move authority to app-private storage. |
| G-FFI | Can the core build as `aarch64-linux-android` and run through JNI on API 30+? | Split optional modules. Do not ship reduced date scope without a new scope decision. |
| G-ONNX | Does MobileCLIP2-S2 run on real Android arm64 API 30+ through `ort` and `open_clip_inference` within latency, memory, and stability budgets? | Do not enable Android semantic mode. S0 is not a silent fallback. A scope change needs an owner decision. |
| G-USEARCH | Does `usearch` build and run for Android arm64? | Use a compatible replacement behind the same result model, or disable semantic mode. |
| G-DECODE | Can Android decode HEIC, AVIF, and video keyframes into a stable frame recipe? | Mark those items unsupported for semantic/dedup; exact dedup and date sort still work. |
| G-FDROID | Can F-Droid build the Rust core, ONNX Runtime, and the APK with no build-time network and under its policy? | Release GitHub APK first. F-Droid stays a target; do not claim readiness. |
| G-LICENSE | Do MobileCLIP2 weight terms and ONNX derivative terms permit the release, and can notices be met? | Block MobileCLIP2 integration in release builds. Do not add a downloader or assume conversion grants permission. See [09-mobileclip2.md](09-mobileclip2.md). |

No UI promise can depend on an unpassed gate. There is no model downloader in 1.0. Do not show an enabled semantic control before G-ONNX and G-LICENSE pass.

## Architecture decisions confirmed and remaining

- **Accepted:** Library root state is portable and authoritative. Portable JSON/JSONL records are authoritative; SQLite is a rebuildable cache. See [04-library-state.md](04-library-state.md).
- **Accepted:** One writer and one library root per library. Old multi-root state is reset; there is no workspace migration.
- **Proposed:** Sort plan applies from the stored plan, not by recomputing the plan from the current catalog. This is required for plan edits and stale checks.
- **Accepted:** Android media decode is an adapter to Rust algorithms. No Kotlin planner remains for shared modes.
- **Accepted:** Android model import is local only; no in-app downloader and no `INTERNET` permission in 1.0.
