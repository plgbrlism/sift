# Android Bridge

Status: Draft. JNI function names and DTOs are **Proposed** and will be fixed in a contract file before implementation.

## Goal

Connect the Android app to the Rust core with a small boundary that:

- uses the same plans, reports, and rules as the CLI;
- keeps Rust in control of every media change;
- gives the UI progress, cancellation, and paged data;
- survives process death and lock conflicts;
- does not require the Android app to copy the core logic.

## Boundary choice

Use **JNI with a JSON request/response contract**. Do not use UniFFI for the first bridge.

Reasons:

- sift already exposes JSON reports and schema files.
- The same engine operations feed the CLI.
- The contract can be tested with golden JSON without Android.
- A small native API is easier to audit than a large generated binding surface.
- The Android UI needs paged data, not large native object graphs.

The JSON contract is not the CLI's stdout format. It is an internal versioned protocol. It can share Rust report types and field names where practical.

## Crate layout

```text
crates/sift-mobile-ffi/
  Cargo.toml          crate-type = ["cdylib", "rlib"]
  src/lib.rs          JNI entry points, panic guard
  src/protocol.rs     request and response DTOs
  src/jobs.rs         job registry, worker threads, cancel
  src/media.rs        Android media adapter callback
  src/errors.rs       mapping to bridge errors
```

The crate depends on `sift-media-core` and `jni`. Keep Android-specific Rust out of `sift-media-core` except for the injected adapter trait.

## Native API shape

Start with a small set of JNI methods on one Kotlin object.

```kotlin
object SiftNative {
    external fun hello(): String
    external fun open(requestJson: String): String
    external fun call(handle: Long, requestJson: String): String
    external fun startJob(handle: Long, requestJson: String, callback: JobCallback): String
    external fun cancelJob(handle: Long, jobId: String): String
    external fun close(handle: Long): String
}
```

- `hello` returns protocol version, core version, build target, and enabled features. Kotlin refuses an unsupported major protocol.
- `open` creates an engine session for one library. It does not hold a write lock for the whole UI session unless the request is a writer job. A read session is read-only.
- `call` handles plan reads, summaries, edits, history reads, review reads, and status. It returns one JSON response.
- `startJob` starts scan, plan apply, clean, embed, materialize, or undo work on a Rust worker thread. It returns a job id before work ends.
- `cancelJob` requests a cooperative stop. It never force-kills a thread.
- `close` releases the session. Open jobs must finish or stop before close completes.

Trade-off: `call` can be blocking for long scans. Make scan a job, not a `call`. Every operation that can take more than a few hundred milliseconds runs as a job. `call` is for bounded reads and edits.

### Handle rules

- A handle is a Rust `Arc<Session>` registered in a process map. Kotlin never sees a raw Rust pointer.
- A handle is not a library identity. Do not reuse a handle after close.
- Manage one active writer session per library. If another process holds the lock, return `catalog_busy`.
- Read sessions must not expose a changing view without a revision. Every response that reads a plan or operation includes its revision.

## Request and response JSON

Example request:

```json
{
  "version": 1,
  "op": "plan.create",
  "library_id": "4f5c2...",
  "payload": {
    "mode": "date",
    "granularity": "week",
    "layout": "flat"
  }
}
```

Example response:

```json
{
  "version": 1,
  "ok": true,
  "result": {},
  "error": null,
  "warnings": []
}
```

Error response:

```json
{
  "version": 1,
  "ok": false,
  "result": null,
  "error": {
    "code": "source_changed",
    "stage": "plan.apply",
    "message": "Plan is stale. Refresh the plan.",
    "retryable": false,
    "hint": "Create a new plan."
  },
  "warnings": []
}
```

Rules:

- **BR-01:** Unknown `version` is rejected before any library open.
- **BR-02:** Unknown `op` is rejected. Do not fall through.
- **BR-03:** `error.code` uses the same stable codes as the CLI. Android maps those codes to UI messages.
- **BR-04:** The response includes a request id for logging. Logs must not contain file contents.
- **BR-05:** Error details may include paths. They stay in the app and support export. No upload.
- **BR-06:** Response JSON is UTF-8. Paths follow the path rules in [04-library-state.md](04-library-state.md).

### Initial operations

| Operation | Kind | Notes |
|---|---|---|
| `library.summary` | call | Name, root, state version, file counts, last scan, lock state |
| `plan.create` | call or job | Create and seal a plan from mode options |
| `plan.summary` | call | Counts, warnings, groups page 0 |
| `plan.groups` | call | Cursor page of groups and preview item ids |
| `plan.items` | call | Cursor page by group and status |
| `plan.edit` | call | Exclude, include, rename, merge, skip, split, day name |
| `plan.discard` | call | Mark discarded |
| `plan.apply` | job | Validate and execute a sealed plan |
| `job.status` | call | Current state and last progress snapshot |
| `job.cancel` | call | Cooperative stop request |
| `history.list` | call | Cursor page of operations |
| `history.detail` | call | Operation items and error pages |
| `undo.prepare` | call | Build an undo plan for one operation |
| `undo.apply` | job | Apply an undo plan |
| `redo.prepare` | call | Build a redo plan from an undo operation |
| `dedup.plan` | job | Create a dedup plan |
| `review.list` | call | Paged duplicate groups |
| `review.decide` | call | Update keep/remove for a copy |
| `trash.list` | call | Paged trash items |
| `trash.empty` | job | Permanently delete selected trash items after UI confirmation |
| `semantic.status` | call | S2 default model readiness, license notice state, index counts, stale recipes |
| `semantic.import` | job | Copy and verify a user-selected local model folder or archive. No network source. |
| `semantic.index` | job | Embed pending media |
| `semantic.groups` | call | Virtual cluster and tag results |
| `materialize.prepare` | job | Create a copy-only materialization plan |

The exact names are not final. The operation set and behavior are final for the slice that implements them.

The bridge has no model download operation in 1.0. Android has no `INTERNET` permission. A request for a network model source returns `invalid_input`. S0 is returned as an available option only after an explicit model selection; it is not an automatic fallback from S2.

## Jobs and progress

### Job states

```text
queued -> running -> (succeeded | failed | stopped | partial)
```

- One mutating job per library.
- One scan or semantic job per library. Do not run two index jobs at once.
- A job has an operation id when it writes to the journal. A plan job that fails before apply has no operation id.
- The job registry survives only for the process. The durable record is the journal and operation file. After process death, the next open reconciles and History shows the interrupted operation.

### Progress events

Each progress event has:

```json
{
  "job_id": "j-1",
  "operation_id": null,
  "phase": "scan",
  "done": 120,
  "total": 1480,
  "unit": "files",
  "message": "Checking files",
  "stopping": false
}
```

- Emit at most about 10 events per second to the UI. The core may sample or debounce.
- Use `total = 0` when the count is unknown. The UI then shows an indeterminate indicator.
- Emit a final event before the result.
- Android maps `phase` to localized copy. Do not show raw phase ids.

### Cancellation

- Use the core cancel token. Set it on `cancelJob`.
- The plan apply loop checks before each item. The current item finishes.
- The scan loop checks between files and stops cleanly. A partial scan does not prune the catalog.
- Embedding checks between batches. Completed batches stay cached.
- After a stop, the job still emits a final result with the operation id when one exists.

## Android media adapter

Rust cannot use `ffmpeg`, `ffprobe`, or the desktop `libheif` on Android. The app supplies a Kotlin adapter for platform decode and frame extraction. The adapter returns data, not decisions.

### Adapter interface

```kotlin
interface SiftMediaAdapter {
    fun probe(request: ProbeRequest): ProbeResponse
    fun normalizeImage(request: ImageRequest): ImageResponse
    fun extractVideoFrames(request: VideoRequest): VideoResponse
}
```

Requests are batched. Do not make one JNI call per pixel row or per small operation.

`ProbeRequest` has library-relative path, file size, mtime, and extension. `ProbeResponse` may contain raw EXIF strings, GPS, camera make and model, container duration, video creation timestamp, and a recipe id. Rust validates every field.

`normalizeImage` returns a cache path to a normalized image or a typed error. `extractVideoFrames` returns a list of cache paths, timestamps, and the recipe id.

### Registration

- Kotlin creates one adapter object for the app process and registers it with `setMediaAdapter`.
- Rust holds a `GlobalRef` to the adapter and calls it from a worker thread. The worker attaches to the JVM.
- If no adapter is registered, Rust uses the native path. If native decode fails for a format requiring an adapter, it reports `unsupported` or `decode_failed`.
- The adapter must not call back into a session that holds a lock.

### Cache paths

- Adapter frames go in the app cache, not in library state.
- Path format: `<app cache>/sift/frames/<content-hash>/<recipe-id>/<index>.<ext>`.
- The adapter computes or receives the content hash. It must not invent paths in `Sift/`.
- Rust owns the content hash. Kotlin passes a hash returned by a prior Rust call, or Rust later associates the cache file with the computed hash. Choose the second to avoid a duplicate hash pass. The adapter request includes a temporary job id; Rust verifies the path is under its cache root.

### Pipeline rules

- All actual file moves stay in Rust.
- Kotlin does not call `File.renameTo` for a media move or undo operation.
- Kotlin can use platform code to refresh the media store after a move, as Photo Sorter's `Gallery.refresh` does.
- Thumbnails for UI are Kotlin-only and do not enter the core.
- Thumbnails and normalized frames are never authoritative. Deleting them must not break plans.

## Threading and lifecycle

- All JNI entry points are safe to call from any Java thread. `call` runs on the caller thread. `startJob` returns after queueing.
- Kotlin uses a single-threaded job dispatcher for job state. Do not update Compose state from a JNI callback thread.
- JNI callbacks post events to a `StateFlow` through a coroutine dispatcher owned by the app.
- The Android foreground service holds the process and a partial wake lock while a job runs. Photo Sorter's `JobService` is the reference.
- Do not use WorkManager for long file moves. User-initiated work needs a visible foreground service and an explicit Stop action.
- On process death, do not restart an in-flight move automatically. Open the library, reconcile, then show the interrupted operation to the user.
- The Android app can start a new job only after the old job is terminal in the same process.

## Session and lock flow

```mermaid
sequenceDiagram
    participant UI as Compose UI
    participant Repo as SiftRepository
    participant JNI as JNI Facade
    participant Core as Rust Engine
    participant FS as Library files

    UI->>Repo: open library
    Repo->>JNI: open(root, mode=read)
    JNI->>Core: read session
    Core-->>Repo: library summary
    UI->>Repo: apply plan
    Repo->>JNI: startJob(plan.apply, plan id)
    JNI->>Core: create writer session
    Core->>FS: acquire lock and preflight
    Core->>FS: journal intent, move, result
    JNI-->>Repo: progress events
    Core-->>JNI: final result
    JNI-->>Repo: job result, close writer
    Repo->>JNI: history.list
```

- A read session must not keep a writer lock. If the library is locked, it can show the last committed summary or a busy notice.
- A plan edit is a short writer job. It takes the lock, writes the plan atomically, and closes.
- An apply job takes the lock for the full operation. Do not release it between files.

## Media store refresh

After a move or restore, Android's media database can show stale paths. The app should call the platform media scanner for changed files, as Photo Sorter does in `Gallery.kt`, but only after the Rust result is committed. If refresh fails, the files are still moved and the result is valid. Log a warning. Do not fail the operation because a thumbnail did not update.

## FFI safety checklist

- Catch panics at every JNI entry. Return an `internal` error and a support id.
- Reject null strings, invalid UTF-8, bad handle ids, and oversized payloads.
- Do not log full JSON requests by default. They can contain private paths.
- Do not pass user path strings into format strings.
- Use the core path validation; do not trust Kotlin paths.
- Load the native library from the APK's `jniLibs` or Gradle packaging output. Do not load from app data.
- Test with a Java/Kotlin JVM harness for protocol tests where possible, and instrumented tests for JNI and adapter callbacks.

## Contract tests

- Kotlin DTO tests decode every golden response.
- Rust protocol tests reject unknown versions, unknown ops, bad handles, and malformed JSON.
- A shared fixture library produces the same plan digest through CLI and JNI.
- JNI job cancellation stops before the next item. The final result has an operation id.
- Killing the app process after a move leaves a journal that the next CLI session can reconcile.
- The adapter is never called for a move or undo.
- A missing adapter reports decode errors without crashing.
- No bridge method returns a mutable native object to Kotlin.
