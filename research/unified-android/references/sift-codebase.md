# sift Codebase Analysis

Baseline: `ccc87b7376f4b065f921b4b1c553983510f03d178fdf56c2d585885dd14caec9` (v0.3.1), 2026-12-28.

This file records what exists. Target changes are proposals in the numbered design documents.

## Workspace

```text
Cargo.toml
  members = ["crates/sift-media-core", "crates/sift-media"]
  edition 2024, rust-version 1.89, version 0.3.1

crates/sift-media-core/
  library crate. No clap or CLI dependency.
  feature: semantic = hf-hub + open_clip_inference + usearch

crates/sift-media/
  binary crate: sift
  feature: semantic forwards to core
  tests/contract.rs, tests/move_safety.rs
```

Dependencies that matter for Android:

- `rusqlite` with bundled SQLite.
- `blake3`, `rayon`, `walkdir`, `image`, `kamadak-exif`, `libloading`, `serde`, `serde_json`, `toml`, `half`.
- Target-specific `trash` crate for platform trash.
- Semantic feature adds `hf-hub`, `open_clip_inference` (which brings `ort`), and `usearch`.
- `directories` is used by the CLI for OS paths, not by core.
- The `image` crate lists jpeg, png, gif, webp, bmp, tiff features. HEIC/AVIF use the dynamic libheif fallback in `heif.rs`.
- Video frame extraction uses `ffmpeg` and `ffprobe` child processes in `video.rs`. A small MP4 box parser provides duration and creation date fallback.

## Core modules

| File | Current role | Notes |
|---|---|---|
| `lib.rs` | Module exports | No Android or FFI layer. |
| `dates.rs` | Capture-date extraction | `extract` tries EXIF, MP4 creation, then file name. `week_of_month_parts` and `week_of_month_key` implement day 1-7 week 1. `date_from_name` scans many numeric forms. Range is 1970 to 2099, no future-date guard. Video date is UTC via `unix_date`. |
| `timeline.rs` | Date grouping and apply | `Granularity { Year, Month, Week }`; `Layout { Flat, Preserve }`. `build_with_options` groups media, plans paths, writes `dates.plan.json`, and moves with `mover`. Re-bucketing only permits managed `Dates`; other managed dirs are excluded. The digest covers payload fields and sorted items. `--plan` apply reads only the digest and recomputes the plan. |
| `apply.rs` | Reconcile and generic duplicate apply | `reconcile_with_outs` settles intents and removes temp files. Dedup apply handles copy staging. Date moves use `mover`. |
| `mover.rs` | Move engine | `MoveRequest`, hash checks, move/copy paths, no-overwrite temp handling, atomic-write helpers. |
| `fsutil.rs` | File primitives | Atomic writes, directory sync, no-replace copy placement, path helpers, temp-name detection. |
| `scan.rs` | Walk catalog | Media extensions only. BLAKE3 full hash. Caches by size/mtime and file identity for hardlinks. Excludes managed dirs. Does not handle all regular file types. |
| `media.rs` | Extension to Kind | Image: jpg, jpeg, png, webp, heic, gif, bmp, tiff, tif, avif. Video: mp4, mov, mkv, webm, m4v. |
| `catalog.rs` | SQLite catalog | Tables: `files`, `journal`, `roots`, plus derived signature/embedding/classification tables. WAL and `synchronous=FULL`. `journal` holds intents and results. `roots` has `managed_dir`. Paths are absolute strings. No plan/operation source files. |
| `lock.rs` | Writer lock | `DataDirLock` uses std `File::try_lock` on `<data-dir>/.sift.lock`. Crash releases OS lock. |
| `dedup.rs` | Duplicate matcher and plan | Kinds exact, creation, resized, similar, video. Plan schema v2, policy v1, algorithm v2. BLAKE3 digest. Exact is the only auto-action kind. |
| `review.rs` | Review decisions | Decisions schema v4 with plan digest. Per-copy keep/remove/undecided. `ActionPolicy` shares policy across clean/apply/dates/organize. Stale decisions are refused on mutation; review update backs up. |
| `clean.rs` | Trash approved duplicates | Validates plan, decisions, keeper/copy hashes; moves copies with platform `trash::move_to_trash`; writes intent first. |
| `trash.rs` | Platform trash adapter | Unix freedesktop, macOS, Windows implementations behind cfg. No portable trash. |
| `undo.rs` | Undo journal | Undo moves and clean restores. Uses absolute journal paths and output roots. Undo rows are journaled. `undo --op` and dry-run exist. Handles chained moves. |
| `organize.rs` | Taxonomy copy plan | Copies/hardlinks classified media into `Tags`. Journaled. No sealed plan file or stale check beyond manifest data. |
| `cluster.rs` | HNSW clustering | `usearch` index; copies cluster members into `Groups`. Journaled. No sealed plan file. |
| `classify.rs` | Taxonomy classification | Prompt and example centroids; writes classifications table; consumes `text_embeddings` and prototype cache. |
| `embed.rs` | Embeddings | `open_clip_inference`; images decode; videos use ffmpeg frames; f16 embeddings keyed by model and hash. Batch limits, memory pattern disabled. |
| `models.rs` | Model fetch | `default_model` is `RuteNL/MobileCLIP2-S2-OpenCLIP-ONNX`. `fetch` downloads nine files via HF API. `ensure_model` verifies local files. |
| `taxonomy.rs` | TOML taxonomy | Version 1 categories with prompts, examples, thresholds. |
| `service.rs` | Engine layer | `CoreConfig`, `Engine`, exclusive lock on open, catalog, reconcile, journal repair, methods for scan, dedup, dates, review, clean, undo, audit, doctor, semantic, organize. Intended as the reusable service layer. `Progress::events` is available for UI callers. |
| `progress.rs` | Progress and cancel | `ProgressEvent` has op id, phase, done, total, unit, message. `CancelToken` is atomic. Progress file and stderr output exist. |
| `audit.rs` | Audit export | CSV/HTML from journal and manifests. |
| `doctor.rs` | Diagnostics | Reports tools, model, roots, counts, manifests; writes bounded bundle. |
| `eval.rs` | Dedup evaluation | Labeled media set evaluation, not runtime. |
| `error.rs` | Typed errors | Stable codes: invalid_input, not_found, conflict, source_changed, source_missing, disk_full, permission, catalog_busy, cancelled, io, internal. `ErrorRecord` has code/path/stage/error/retryable/hint. |
| `signature.rs` | Perceptual signature | Orientation-aware decode, dHash, 64x64 luma, MAD. `load_image` uses image crate then libheif fallback. |
| `heif.rs` | Dynamic libheif | `libloading`, platform library names, decode to `DynamicImage`. Not available on Android without a supplied library. |
| `video.rs` | Video helper | ffprobe duration with MP4 fallback; ffmpeg frame extraction for signature/embed; `mp4_creation_secs`. |
| `run.rs` | One-command workflow | scan, exact dedup plan, date timeline; writes `run.json`. `sort` is its alias. |

## CLI (`crates/sift-media`)

- `main.rs` is about 1,535 lines. It owns command dispatch, state path resolution, human text, JSON envelopes, and exit codes.
- `cli.rs` defines clap commands: `scan`, `status`, `dedup plan|apply`, `review list|keep|remove`, `doctor`, `dates`, `audit`, `run`, `sort`, `clean`, `eval`, semantic commands with the feature, and `undo`.
- `style.rs` handles color. Progress goes to stderr. JSON goes to stdout as one envelope.
- Exit codes: 0 ok, 1 fatal, 2 usage, 3 partial, 4 conflict/stale, 130 cancelled.
- `default_out()` picks the platform Pictures/Sift folder when no in-place root is used. `default_state_dir`, `default_config_dir`, and `default_cache_dir` follow OS directories. `resolve_state_dir` keeps a legacy data-dir fallback.
- State is a platform state directory by default. In-place libraries have media under each root's `Sift/`, but state remains global.
- `--root` selects a root from a multi-root catalog. `--out` explicitly sets an external output.
- Date preview writes `manifests/dates.plan.json`; apply reads `--plan` as a digest only and recomputes from the current catalog.

## Existing storage and output paths

```text
<root>/Sift/
  Dates/YYYY/...
  Dates/YYYY-MM/...
  Dates/YYYY-MM/week-N/...
  Dates/Undated/...
  Duplicates/Staged/<plan-hash>/...
  Tags/<tag>/<source-folder>/<rel>/
  Groups/<cluster-id>/<source-folder>/<rel>/

<state-dir>/
  catalog.sqlite
  .sift.lock
  progress.json
  manifests/
    scan.json dates.json dates.plan.json dedup.plan.json ...
    review.decisions.json journal.jsonl
  doctor/
```

- The catalog records the managed dir for each root. An existing unowned `Sift` is a conflict.
- Calendar re-bucketing reads managed files in `Dates`, checks hashes, and can move them to a new date bucket.
- Unknown or edited managed files stay.
- Undo resolves allowed output roots from the catalog managed dirs and journal history.
- Journal rows in the DB are authoritative for reconcile. `journal.jsonl` is rebuilt from the DB when missing or different.

## Safety behaviors already present

- Dry-run default for planning commands. Explicit `--apply` or subcommand.
- No overwrite. Same-filesystem no-replace rename; link+unlink or temp copy+hash verify+unlink fallback.
- Hash revalidation before moves and undo.
- Intent journal before mutation; completion after; startup reconcile; temp cleanup.
- One writer lock on the state dir.
- Managed tree ownership checks.
- Stale plan and decision refusal for dedup/review; date plan digest check.
- Chained undo newest first.
- Portable JSON schema files under `docs/schemas/v1/`.

## Gaps against the target

| Gap | Current state | Target need |
|---|---|---|
| Root-local shared state | Global OS state dir; absolute paths | Portable state and library-relative paths |
| Cross-surface API | `Engine` exists but CLI owns path defaults and dispatch | Versioned FFI facade, operation sessions, paged reads |
| Unified plans | Date plan is a digest over a recomputation; dedup plan separate | Stored sealed sort plans; apply stored items; plan edits |
| Date scheme | Year, month, ISO-like week-of-month only | Add Busy days and naming rules |
| All-file modes | Media only | All-file scan and Extension/Date all files |
| Other modes | None | Events, Location, Camera, Type, One by one |
| More capture data | `taken_at` date and source | Date-time, zone, camera, GPS, all-file times |
| Trash | Platform trash | Portable trash and cross-surface undo |
| Undo UI | CLI operations and dry-run | Undo plans, blockers, redo, conflict choice |
| Android metadata | None | Platform decode adapter for HEIC/AVIF and video frames |
| No ffmpeg/libheif on Android | External processes and dynamic system library | Adapter boundary and decode error handling |
| Semantic model delivery | HF fetch and local dir | Android explicit local import only; no downloader and no `INTERNET` permission. CLI keeps explicit `models fetch`. S2 is the Android default. |
| Model licensing | Not documented in the 0.3.1 tree; model is downloaded from Hugging Face | MobileCLIP2 weights and ONNX derivatives are under `apple-amlr` (research only); `G-LICENSE` is unpassed. See [mobileclip2-license.md](mobileclip2-license.md). |
| Materialized views | Cluster/organize copy without sealed plan | Materialization plan, copy-only, undo |
| Format support on phone | Some formats need unavailable tools | Per-format capability reporting |
| UTF-8 paths | `to_string_lossy` in several paths | Reject invalid names safely or store exact bytes |
| Android package | None | Android module and build gates |

## Existing bugs and risks to address in design

These are observations from the code, not confirmed production failures.

- `progress.rs` has event support, but progress is still a CLI-shaped type with a state dir and a progress file. FFI should not write a progress file unless the session is a writer. Refactor or wrap it.
- `Engine::open` takes the writer lock for its lifetime. An Android UI session must not hold an Engine open for the whole browsing session. Open per operation, and use read-only snapshots for display.
- `dates.rs` uses UTC for video creation. It does not store capture time of day. Events and time-zone consistency require new catalog fields.
- `timeline::build_with_options` recomputes plans during apply. A reviewed plan edit cannot work with its `--plan` digest-only check. Apply-from-stored-plan is required.
- `organize` and `cluster` copy/hardlink without a sealed plan. They need a materialization plan wrapper for shared UI.
- `video.rs` invokes `ffmpeg`/`ffprobe`; Android cannot. The adapter must supply decoded frames while Rust owns the algorithms.
- `heif.rs` uses dynamic system library names. Android does not provide a usable `libheif.so` to the app.
- `trash.rs` depends on desktop trash conventions. Android needs portable trash.
- `image::load_image` calls `libheif` only after the `image` crate fails. HEIC on Android must be tested.
- The CLI default-out path and global state do not map to a single library. The accepted 1.0 behavior resets old multi-root state; there is no legacy bridge or migration. New state is one library at a time.
- No existing code writes `Sift/.sift`, plan IDs, operation files, portable trash, or per-library revisions. These are new modules.
- Current `date_from_name` accepts years through 2099 and future file-name dates. The target adds tighter bounds. This will change some outputs.

## Reusable parts

Keep and refactor, do not rewrite without need:

- `dedup` math, signatures, review policy, and greedy grouping.
- `mover` and `fsutil` no-overwrite placement, with Android tests.
- `error` codes and `ErrorRecord`.
- `scan` hashing, prune rules, and media classification.
- `progress::CancelToken` and event model.
- `service::Engine` as the facade seed.
- `dates` parsing tests and `week_of_month_parts`.
- `audit`, `doctor`, and redaction patterns.
- Semantic inference core and taxonomy parser.
- JSON schema and envelope conventions.

## Codebase conclusion

sift already has the safety primitives—hash checks, intents, reconcile, lock, no overwrite, undo, review policy, and a service layer. The hard part is not a new file mover. It is making one portable state model, one plan model, and one cross-surface engine while preserving the existing safety tests.
