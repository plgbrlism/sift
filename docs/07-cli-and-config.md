# CLI, JSON Output, and Configuration

## Global Flags
```text
sift [--out <DIR>] [--data-dir <DIR>] [--cache-dir <DIR>] [--catalog <FILE>] [--json] [--jobs <N>] [--model-dir <DIR>] [--progress auto|always|never] <command> ...
```
- `--out`: media output root only, for dated moves. Default platform pictures `sift-sorted`; env `SIFT_OUT`.
- `--data-dir`: state directory for catalog, manifests, journal, review, doctor. Default platform data dir `sift` (`~/.local/share/sift` Linux, `~/Library/Application Support/sift` macOS, `%APPDATA%\sift` Windows); env `SIFT_DATA_DIR`.
- `--cache-dir`: cache directory for frames, HNSW index, models. Default platform cache `sift` (`~/.cache/sift` Linux, `~/Library/Caches/sift` macOS); env `SIFT_CACHE_DIR`.
- `--catalog`: catalog path. Default `<data-dir>/catalog.sqlite`.
- `--json`: emit machine-readable JSON on stdout. Human logs and progress go to stderr.
- `--jobs`: worker threads. Default number of logical CPUs.
- `--model-dir`: local model directory. Default `<cache-dir>/models`; env `SIFT_MODEL_DIR`.
- `--progress`: `auto` (default: TTY bar on stderr, plain 10s lines otherwise), `always` (forced progress on stderr), `never` (silent, no progress file).

## Live Progress
- Long commands (`scan`, `dedup plan`, `dedup apply`, `embed`, `cluster`, `classify`, `organize`, `models fetch`, `undo`) update stderr progress: phase, done/total, %, rate, ETA, frames/failed, RSS (Linux).
- stdout stays clean: JSON envelope or final human summary unchanged.
- `<data-dir>/progress.json` written atomically, throttled to ~2s and phase changes; removed on finish/exit. Fields: `pid`, `command`, `phase`, `done`, `total`, `unit`, `frames`, `failed`, `rate_per_sec`, `eta_sec`, `elapsed_ms`, `rss_bytes`, `updated_at`.
- A stale file means a crashed/killed job.
- `sift status` shows catalog counts plus models (embeddings/frames/pending), classifications per taxonomy/model (done/unknown), and active job from `progress.json`.

## Commands
```text
sift scan <roots...>              Walk roots, record files, capture dates, compute content hashes
sift run <roots...> [--apply]     Default workflow: scan, dedup plan, month date sort (dry-run unless --apply; no model)
sift dates [--granularity month|year|week] [--apply]  Date sort manifest; --apply moves into <out>/<key>/<root-id>/<rel>
sift dedup plan [--kinds ...]     Kinds: exact,creation,resized,similar,video (default all); writes manifests/dedup.plan.json, no changes
sift dedup apply [--plan <FILE>]  Move duplicates into <out>/_staging/<op-id>/; default plan is <data-dir>/manifests/dedup.plan.json
sift clean [--plan <FILE>] [--apply]  Dry-run list verified duplicates; --apply moves them to OS trash/recycle; undo restores
sift eval --set <DIR>              Measure dedup accuracy against DIR/labels.json; writes manifests/eval.json
sift review [--plan FILE]          Static HTML review page for review-only matches; writes <data-dir>/review/index.html + thumbs/
sift audit [--format html|csv] [--file FILE]  Export audit report from journal + manifests (default <data-dir>/manifests/audit.<ext>)
sift doctor [--model ID]           Write support bundle (<data-dir>/doctor/report.json, summary.txt, journal-tail.jsonl) and print tool/model/root checks
sift undo                          Remove sift-created files from journal (quarantine/dates/organize/cluster) and restore trashed clean copies; never originals
sift status                        Show catalog counts, embeddings/frames/pending, classifications, active progress job
```

Experimental semantic commands (not built by default; build CLI with `--features semantic`; model/taxonomy required):
```text
sift models fetch [--model ID]    Download/verify model files into local model dir (default MobileCLIP2-S2)
sift embed [--model ID] [--limit N] [--batch-size N]  Embed pending images + videos (keyframes), checkpoint per batch
sift cluster [--model ID] [--threshold 0.80] [--k 10]  Build HNSW index, mutual-neighbor clusters, copy/hardlink to _review/clusters/
sift taxonomy init [--file FILE] [--force]  Write starter taxonomy.toml
sift classify --taxonomy <FILE> [--model ID]  Zero-shot / prototype classify against taxonomy
sift organize --taxonomy <FILE> [--model ID] [--apply]  Dry-run plan by default; --apply copies/hardlinks into sorted/ and _review/unknown/
```

## Behavior Contract
- Plan/classify commands never modify media files.
- Dry-run default. Dates/dedup apply moves are hash-revalidated, no-overwrite, journaled, and undoable; same-fs moves prefer atomic no-replace rename, then hardlink+unlink, with copy+fsync+verify+unlink fallback for filesystems without hardlinks or atomic no-replace rename. Old copy/journal ops remain undoable. Experimental organize/cluster may copy/hardlink. `clean --apply` moves verified duplicates to OS trash/recycle; `undo` restores. `--out` may be inside a scan root; scan excludes it.
- `--out` overlapping a scan root is rejected for scan and for commands that write into `--out`; scan skips the output tree even if reached.
- Data-dir lock: mutating commands acquire `<data-dir>/.sift.lock` before opening the catalog and fail fast with `catalog busy` if another process holds it; crash releases the OS lock. `sift status` is read-only and may run while a job is active (it reports the active progress job); audit/doctor/undo and all writers require the lock.
- Startup recovery runs before command work: `reconcile` settles intent rows, then `journal.jsonl` is repaired atomically from SQLite journal rows when missing or different.
- Unavailable roots: `scan` records stage `offline_root` and continues other roots; `embed` skips missing paths (reported as `skipped_missing`) and leaves them pending for resume; `doctor` flags offline roots.
- Every command exits non-zero on fatal error and reports partial progress in JSON.
- Long commands are resumable; re-run skips cached work.
- JSON payloads are deterministic (sorted keys/order where applicable).
- Core service API: `sift_core::service::{CoreConfig, Engine}` owns the data-dir lock and catalog; CLI commands are thin consumers. `Progress::events` emits typed progress events to callbacks without stderr/progress files; `CancelToken` cancels operations (error code `cancelled`). `Engine::history` exposes SQLite journal rows for UI history. `clap` is a CLI-only dependency; core types use CLI wrapper enums for `--progress`, `--granularity`, and `--format`.

## JSON Envelope
All `--json` command output uses one top-level object:
```json
{
  "command": "dedup plan",
  "version": 1,
  "ok": true,
  "errors": [{"code": "conflict", "path": "...", "stage": "...", "error": "..."}],
  "data": {}
}
```
`data` shape is command-specific. Errors carry typed `code` (e.g. `conflict`, `source_changed`, `source_missing`, `disk_full`, `permission`, `invalid_input`, `io`, `internal`), path, stage, and message. Core reports (`dates.json` move errors, `mover::MoveError`) also carry `code`.

## Manifests
Written under `<data-dir>/manifests/`:
- `scan.json`: `{report, errors}`; report includes `dated` count.
- `dates.json`: `granularity`, `applied`, `total_files`, `dated`, `undated`, `sources`, `placed`/`copied`/`hardlinked`/`skipped`/`skipped_dedup`, groups with per-item `dst`/`action`/`status`, `errors`, `manifest`, `elapsed_ms`.
- `dedup.plan.json`: kinds, groups (`kind`, `hash`, `keeper`, `copies`, `review_only`), counts, `bytes_reclaimable`, `errors`. Kinds: `exact`, `creation`, `resized`, `similar` (review-only), `video`.
- `dedup.apply.json`: groups, copies, placed(moved)/skipped/conflicts, copied(cross-volume copy)/hardlinked(link-move; same-fs rename also reports `move`), bytes, items, errors; staging path `<out>/_staging/stage-<plan-hash>/<root-id>/<rel>`.
- `embed.json`: model, total_media, already_embedded, pending, attempted, embedded, images_embedded, videos_embedded, frames_embedded, failed, batches, elapsed_ms, errors.
- `cluster.json`: model, vectors, k, threshold, clusters (id, size, representative_hash, representative, mean_similarity, members `{hash, paths}`), clustered_vectors, singletons, copied/hardlinked/skipped, index_path, elapsed_ms, errors.
- `classify.json`: taxonomy, taxonomy_hash, model, total_embedded, already_classified, pending, classified, unknown, counts, items (`hash`, `category`, `score`, `margin`, `source`), errors.
- `organize.json`: taxonomy, taxonomy_hash, model, applied, classified_hashes, unknown_hashes, planned_files, placed/copied/hardlinked/skipped/skipped_dedup, errors, items (`hash`, `category`, `output`, `src`, `dst`, `action`, `status`).
- `review.json`: plan, html, decisions_path, groups, copies, thumbs_ok, thumbs_missing, elapsed_ms.
- `audit.csv` / `audit.html`: exported journal actions with reasons + manifest summaries; generated on demand by `sift audit`.
- `run.json`: default workflow summary (applied, out, roots, scan counts/errors, dedup groups/copies/bytes/errors, date total/dated/undated/groups, placed/copied/hardlinked/skipped/skipped_dedup, dates_manifest, elapsed_ms).
- `<data-dir>/doctor/`: support bundle from `sift doctor` — `report.json`, `summary.txt`, `journal-tail.jsonl` (last 200 lines if journal exists), `progress.json` (if active).
- `clean.json`: applied, groups, planned, moved, skipped, bytes_planned, bytes_moved, items (`kind`, `src`, `keeper`, `hash`, `size`, `action`, `status`, `trash`), errors, elapsed_ms.
- `eval.json`: eval report (see `09-eval.md`).
- `journal.jsonl`: audit projection of created/removed/restored files (`ts`, `op_id`, `op`, `kind`, `src`, `dst`, `hash`, `meta` when present, `status`). `hash` is the blake3 content hash; `op_id` groups one journaled operation; `meta` carries platform trash metadata. Lines are appended after the SQLite status commit; at startup the file is atomically rebuilt from SQLite when missing, stale, or partially written.
- All manifest writes are atomic (temp + fsync + rename).
- On startup, `reconcile` settles `intent` journal rows left by a crash and removes orphan `.sift-tmp-*` files under `<out>`; nothing else is deleted. Then `repair_journal_jsonl` reconciles `<data-dir>/manifests/journal.jsonl` from SQLite before history/status/audit work runs.

## Taxonomy File (`taxonomy.toml`)
User-supplied, not stored in the repository by default.

```toml
version = 1

[[categories]]
name = "memes"
output = "memes"                     # optional folder override
prompts = [
  "a meme image with text captions overlaid",
  "a funny internet reaction image",
]
examples = []                        # optional folders/files for prototypes
threshold = 0.25
margin = 0.05
prompt_weight = 0.5                  # optional, only when prompts + examples both set

[[categories]]
name = "family"
prompts = ["a photo of family members"]
examples = ["/path/to/labeled/family"]
threshold = 0.22
margin = 0.04
```

Rules:
- At least one of `prompts` or `examples` is required per category.
- `threshold` and `margin` default from config (`0.25` and `0.05` initially, tuned after real runs).
- Categories with neither enough confidence nor margin go to `_review/unknown/`.
- Different categories must have unique output folder names.
- Taxonomy hash is stored with classifications so reruns are traceable.
- Unknown keys are rejected; `description` is allowed as a note.
- `sift taxonomy init --file <FILE>` writes a starter taxonomy (does not overwrite without `--force`).
- `sift review` renders only `review_only` dedup groups (`similar`) with side-by-side keeper/copy previews. Decisions file format: `{version:1, groups:[{id, kind, keeper, copies, decision:"approve"|"reject"}]}`; save as `<data-dir>/manifests/review.decisions.json`. `sift dedup apply`, `sift dates`, and `sift organize` validate group ids/keeper/copies against the current dedup plan: apply moves approved copies to staging, dates skip them, organize skips them; stale or malformed decisions fail.
- `sift run` needs no taxonomy and no model. Semantic commands remain explicit opt-in: `models fetch`, `embed`, `cluster`, `taxonomy init`, `classify`, `organize`; models are local-only. `sift dates` uses only catalog capture dates; run `scan` after upgrading an older catalog to populate `taken_at`/`taken_src`.

## Resolution Order
1. CLI flags
2. Environment: `SIFT_OUT`, `SIFT_DATA_DIR`, `SIFT_CACHE_DIR`, `SIFT_MODEL_DIR`
3. Platform defaults: `Pictures/sift-sorted` for media output; platform data dir for state; platform cache dir for frames/indices/models

Model files are local-only; no network unless `sift models fetch` is invoked.
