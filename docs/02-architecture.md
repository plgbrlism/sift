# High-Level Architecture

`sift` is a single headless Rust CLI backed by a SQLite catalog. Expensive work happens once per content hash and stays cached.

```text
[Source archive roots]
      │
      ▼
[scan] ──▶ catalog: files(path, size, mtime, taken_at, taken_src) + content hashes (blake3)
      │
      ├──▶ [dates] ──▶ year | month (default) | ISO week folders on --apply
      │                  EXIF > MP4/MOV mvhd creation time > filename pattern
      │                  move engine: revalidate hash, no overwrite, batch journal
      │                  <out>/<key>/<root-id>/<relpath> moved originals
      │                  <data-dir>/manifests/dates.json (no model)
      │
      ▼
[Phase 1: dedup plan/apply]
      │   exact (size -> 16 KiB prefix -> full blake3)
      │   resized / similar / creation (dHash + 64x64 luma signature)
      │
      ├──(duplicates)──▶ <out>/_staging/<op-id>/<root-id>/<relpath> (move)
      │                    + <data-dir>/manifests/dedup.plan.json + journal.jsonl
      │
  (experimental, opt-in)
      │
      ▼
[Phase 2: keyframes + embeddings]
      │   images: direct decode
      │   videos: ffprobe duration + ffmpeg 1-3 frames at 20/50/80%
      │   MobileCLIP2-S2 (ONNX via ort) on CPU, local model files only
      │
      ▼
catalog: embeddings (f16, 512-dim, L2 normalized)
      │
      ├──▶ [usearch HNSW] ──▶ kNN graph ──▶ visual clusters ──▶ <out>/_review/clusters/
      │
      └──▶ [taxonomy zero-shot] ──▶ <out>/sorted/<category>/
           + <out>/_review/unknown/
           + <data-dir>/manifests/classify.json
```

## One-Command Run
`sift run <roots...> [--apply]` chains scan -> dedup plan -> month date sort. It needs no model, taxonomy, or network. Default is dry-run; `--apply` moves files into `<out>/<YYYY-MM>/<root-id>/<relpath>`. Writes `<data-dir>/manifests/{scan,dedup.plan,dates,run}.json`; every stage resumes from the catalog. `sift dates --granularity year|month|week [--apply]` reruns only the date sort.

## Catalog
- Single SQLite database (WAL mode), default `<data-dir>/catalog.sqlite`, overridable with `--catalog`.
- Keyed by `blake3` content hash so renamed or moved files keep cached analysis.
- Embedding decode is memory-bounded (default batch 4, 2 decode workers, images capped at 1024px before batching, ORT memory pattern disabled); clustering uses f16 vectors directly without cloning to f32. See `10-benchmarks.md`.
- Tables:
  - `files`: path, hash, size, mtime_ns, ext, kind (image/video), identity, taken_at (`YYYY-MM-DD`), taken_src (`exif`/`video`/`filename`/`none`), first_seen, last_seen
  - `signatures`: hash, dhash (u64), width, height, luma (64x64 blob)
  - `embeddings`: model_id, hash, dim, dtype (`f16`), vector, created_at
  - `frame_embeddings`: model_id, hash, frame_idx, ts_ms, dim, dtype, vector (per video keyframe)
  - `classifications`: taxonomy_hash, model_id, hash, category, score, margin, source, classified_at
  - `text_embeddings`: model_id, text_hash, dim, dtype, vector (prompt cache)
  - `prototype_embeddings`: model_id, cache_key, dim, dtype, vector (example centroid cache)
  - `journal`: id, op_id, ts, ts_epoch, op, kind, src, dst, hash, meta, status (`intent`/`ok`/`failed`/`restored`); `op_id` groups one operation; `hash` is the blake3 content hash of the copy; `meta` stores platform trash metadata; `kind` and `ts_epoch` feed JSONL repair; catalog uses WAL with `synchronous=FULL`
  - `roots`: id, path (scan roots; id = sanitized basename + 8-char blake3 of canonical root path)
- All writes are transactional per batch. Every long command checkpoints and resumes from the catalog.

## Output Layout
Media output (`--out`, default platform pictures `sift-sorted`; `SIFT_OUT`) holds media only. State lives in the platform data dir (`~/.local/share/sift` on Linux, `~/Library/Application Support/sift` on macOS, `%APPDATA%\sift` on Windows; `--data-dir`/`SIFT_DATA_DIR`). Cache lives in the platform cache dir (`~/.cache/sift` on Linux, `~/Library/Caches/sift` on macOS; `--cache-dir`/`SIFT_CACHE_DIR`).

```text
<out>/                             # media root only
  2024-01/<root-id>/<relpath>      # date-sorted moves (month default)
  undated/<root-id>/<relpath>
  _staging/<op-id>/<root-id>/<relpath>  # reversible duplicate staging
  sorted/<category>/...            # experimental classified media
  _review/
    unknown/...                    # low-confidence or unmatched
    clusters/<cluster-id>/...      # visually similar group, review only
  _quarantine/                     # legacy old-version duplicate copies

<data-dir>/
  catalog.sqlite
  progress.json                    # live state while a command runs; removed on exit
  manifests/
    scan.json, dedup.plan.json, dedup.apply.json, clean.json, dates.json,
    embed.json, cluster.json, classify.json, organize.json, review.json,
    run.json, eval.json, audit.csv|html, journal.jsonl
  review/index.html, thumbs/       # static review page + preview thumbnails
  doctor/report.json, summary.txt
  taxonomy.toml                    # optional copy of the taxonomy used

<cache-dir>/
  frames/, hnsw-*.usearch, models/
```

## Date Sorter
- `sift dates [--granularity month|year|week] [--apply]` groups catalog media by capture date; default month, dry-run unless `--apply`.
- Extraction priority: EXIF `DateTimeOriginal` > `DateTimeDigitized` > `DateTime`; MP4/MOV `mvhd` creation time; validated filename patterns (compact/separated calendar dates, 10-digit epoch seconds, 13-digit epoch ms). `mtime` is never used; untrusted/missing dates go to `undated`.
- Week keys are ISO-8601 (`YYYY-Www`, Monday start). Groups sort newest first; undated last.
- Destination: `<out>/<key>/<root-id>/<relative-path>`, where key is `YYYY`, `YYYY-MM`, `YYYY-Www`, or `undated`. Removable dedup copies from `dedup.plan.json` are skipped (`skipped_dedup`). `--out` may be inside a scan root; scan excludes the output tree.
- Move engine: revalidate source hash immediately before mutation, never overwrite, same-fs atomic no-replace rename first (Linux `renameat2(RENAME_NOREPLACE)`, macOS `renamex_np(RENAME_EXCL)`, Windows `MoveFileExW`), then hardlink+unlink, then cross-volume copy+fsync+verify+unlink source, batched journal intents/statuses, catalog path update, drop batch sync before status commit. Journaled as `move:dates:<key>`; `sift undo` moves files back to source (hash-checked, refuses edited destinations/occupied sources). Old `dates:` copy journals still remove links. Dry-run only writes `<data-dir>/manifests/dates.json`.
- Dedup apply moves duplicate copies into `<out>/_staging/<op-id>/<root-id>/<relative-path>` (`move:staging:<kind>`), deterministic op id per plan for idempotency, undo restores originals. Old `quarantine:` journals remain undoable as copy removal.

## Safety Rules
- No permanent deletion. Default dry-run; moves are journaled and reversible. Experimental organize/cluster copy files; they do not create output hardlinks.
- `--out` must not overlap a scan root (either direction); scan also filters the
  output tree if it sits under a root.
- Place never replaces an existing destination: placement copies to a synced temp, fsyncs, then renames into place without overwrite. It never creates a hardlink.
- Durable intent journal: intent row committed (`synchronous=FULL`) before any
  file is placed, status set to `ok`/`failed` after. Startup reconciler adopts
  completed intents and marks failed ones; orphan temp files are removed.
- `sift undo` removes only journaled sift-created files inside `--out` and only
  when the file content still matches the journaled blake3 hash. A file changed
  or recreated by the user is refused.
- Data-dir lock: mutating commands acquire an exclusive advisory lock on
  `<data-dir>/.sift.lock` before opening the catalog and fail fast with
  `catalog busy` when another process holds it. The OS releases the lock on exit
  or crash. `sift status` is read-only and may run while a job is active to read
  progress and catalog state; audit/doctor/undo and all writers require the lock.
- Startup recovery: `reconcile` settles intents, then `repair_journal_jsonl`
  rebuilds `journal.jsonl` atomically from SQLite when missing or different, so a
  crash between a DB commit and JSONL append cannot hide or corrupt history.
- `sift clean` (dry-run unless `--apply`) moves only applied-plan duplicate copies
  to OS trash/recycle: keeper and copy must exist as regular files, match their
  catalog hashes, and exact copies must hash-match the keeper. Intent is journaled
  before the move; trash path/meta are recorded atomically with `ok`. Unfinished
  clean intents are rolled back on startup (Linux: matched by hash in trash).
  `sift undo` restores trashed files only if the original path is free and the
  trashed content still matches the journaled hash; it never overwrites.
- Manifests are written atomically (temp + fsync + rename + parent fsync).
- Dry-run is the default for plan/classify commands. Apply commands require an
  explicit flag or manifest path.

## Write Paths and Crash Safety

| Path | Writer | Guarantee |
|---|---|---|
| `<out>/<date-key>/...`, `<out>/_staging/...` | `mover::execute_moves` via dates / dedup apply | Batched intent rows before move; hash revalidation; no-replace; same-fs no-replace rename or link+unlink, else copy+fsync+verify+unlink; dirs synced before status commit; reconcile adopts/fails; catalog paths updated |
| legacy `<out>/_quarantine/...`, experimental `sorted/...`, `_review/...` | `fsutil::place_no_replace` via cluster / organize | Intent journal row before place; synced temp copy + no-replace rename; never hardlinks; existing destination never overwritten; orphan temp cleaned by reconciler |
| `<catalog>` SQLite | `Catalog` (scan, embeddings, signatures, classifications, journal) | WAL, `synchronous=FULL`, transactional batches; busy timeout 10s |
| `<data-dir>/manifests/*.json` | `fsutil::atomic_write` | Temp + fsync + rename + parent fsync; old manifest intact on failure |
| `<data-dir>/manifests/journal.jsonl` | `apply::append_journal_line` + `apply::repair_journal_jsonl` | Audit line appended after committed journal status; SQLite journal is the source of truth; startup reconciles/rewrites the file atomically when missing, stale, or partially written |
| `<data-dir>/.sift.lock` | `lock::DataDirLock` | Exclusive advisory OS file lock held for mutating command lifetime; fail-fast `catalog busy`; released by drop or process death |
| `<data-dir>/progress.json` | `progress::write_state` | Best-effort atomic temp + rename; throttle; removed on exit; stale file signals crash |
| `<cache-dir>/frames/...` | `video::extract_frames` | Regenerable cache; ffmpeg writes hidden `.sift-tmp-<pid>.jpg`, fsync, rename; failure removes temp |
| Model cache `<model-dir>/...` | `models::fetch` | Regenerable cache; temp + rename; verified model dir |
| User taxonomy file | `taxonomy::init` | Writes only with `--force` when the file exists |
| File removal | `undo` | Canonical path inside `--out`, not the source, content hash matches journal, intent journal row before unlink, empty parent dirs pruned only inside `--out` |
| Trash move (`clean`) | `clean` + `trash` platform backends | Catalog hash + actual file hash check, keeper exists and hash-checked, exact copies equal keeper; intent journal row before OS trash move; trash location/meta committed before `ok`; post-move hash verified where exposed (Linux/macOS) and rolled back on mismatch; Windows Recycle Bin via `IFileOperation` |
| Trash restore (`undo`) | `undo` + `trash` | Original path must be free (existing matching file treated as already restored); trashed hash re-verified before move; restore uses no-replace move; hash verified after restore; clean entry marked `restored`. macOS stores a hidden sidecar recording the original path for exact rollback |

## Review and Audit
- Review decisions now support schema v2 per-copy `remove` lists, validated against the current plan; `clean` honors v2 decisions as an allowlist for every group (and legacy v1 approvals for review-only groups). `sift review` still reads `<data-dir>/manifests/dedup.plan.json` and renders review-only groups (`similar`) into a self-contained `<data-dir>/review/index.html` (embedded CSS/JS, no server/network) with 360px JPEG thumbnails under `review/thumbs/` (2-thread pool). Approve/reject state lives in browser localStorage; the page downloads `review.decisions.json` for the user to save at `<data-dir>/manifests/review.decisions.json`.
- `sift dedup apply` moves approved copies to staging; `sift dates` skips approved copies; `sift organize` validates approved decisions against the current plan (group id = blake3 of kind + keeper + copies) and adds approved copies to its skip set. Stale/malformed decisions fail loudly.
- `sift audit --format csv|html` reads the catalog journal plus `dedup.plan.json` and `classify.json` to attach a reason to every action (duplicate of keeper, classification score/margin/source, cluster membership, date bucket, clean/undo) and summarizes other manifests.

## Workspace Layout
- `crates/sift-core`: library engine (`catalog`, `scan`, `dates`, `dedup`, `mover`, `timeline`, `apply`, `clean`, `review`, `audit`, `undo`, `doctor`, `run`, `service::Engine`, typed `error`, `progress` events/cancel). Default features: none; no clap/stdout/env configuration reads in service path.
- `crates/sift-cli`: thin clap CLI binary `sift`; depends on `sift-core`, owns flags, env, formatting, JSON envelopes, progress display.
- `crates/sift-gpui`: Linux Wayland desktop MVP using pinned `gpui-kit = 1.1.0` (`gpui = 0.3.0`, `gpui-component = 1.1.0`) and fixed comfortable Material 3 expressive tokens generated from a seed color; worker thread owns `service::Engine`, progress events/cancel, one window with always-visible floating pill tabs Photos/Duplicates/Dates/Tags (optional semantic feature)/History, hamburger menu with Close and About sift, duplicate review carousel, grouped history with selective undo, tag editor, explicit destination confirmation, virtualized 10k photo/video bento grid, and bounded image cache. Other targets compile a stub.
- Cargo feature `semantic` (default off): adds `models`, `taxonomy`, `embed`, `cluster`, `classify`, `organize` and optional `hf-hub`/`open_clip_inference`/`usearch` dependencies. Android target builds without it.
- Typed errors: `sift_core::error::{ErrorCode, ErrorInfo}`; CLI JSON envelope errors include `code` alongside path/stage/message; move/timeline errors serialize `code`; cancelled operations classify as `cancelled`, lock contention as `catalog_busy`.
- Service layer (`sift_core::service`): `CoreConfig` (data/cache/out dirs, roots, optional catalog/model dir, jobs) and `Engine` (owns data-dir lock plus opened catalog, runs startup reconcile and JSONL repair in `open`). Methods: `scan`, `plan_dedup`, `plan_dates`, `apply_dedup`, `dates`/`apply_dates`, `review`, `review_groups`, `save_review_decisions`, `clean`, `undo`, `undo_operation`, `operations`, `run`, `audit`, `eval`, `doctor`, `history`, `taxonomy_init`, `taxonomy_spec`, `taxonomy_save`, and semantic wrappers (`models_fetch`, `embed`, `cluster`, `classify`, `organize`). CLI commands are thin consumers of `Engine`; `status` remains a read-only path that may run while a job is active. Service progress uses `Progress::events` (no stderr, no progress file) with `ProgressEvent { op_id, phase, done, total, unit, message }` and `CancelToken`; no clap derives remain in core (CLI owns `ValueEnum` wrappers).

## Module Boundaries and Code Reuse
- Own thin crate, borrowing selected modules from upstream references (see `06-references.md`).
- Keep `ACKNOWLEDGEMENTS.md` updated with repo, commit, and copied files when code is reused.
- `rupphash`: algorithm reference only, no code copied.
- Primary upstream patterns:
  - `videre`: SQLite library schema, orientation-aware decode, dHash + 64x64 luma signature, dedup kinds/constants, zero-shot margin rule, MP4/MOV box parsing.
  - `RustDupe`: exact hash funnel, hardlink skipping, cache structure.
  - `czkawka`: perceptual hash variant ideas, later video similarity reference.
  - `open-clip-inference-rs`: ONNX CLIP-family vision/text inference, local model dir loading.
  - `img-fp` / `hoshihash`: optional later deep near-duplicate matching.
  - `vid-fp`: optional later video dedup by keyframe fingerprints.
