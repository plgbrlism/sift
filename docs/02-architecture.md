# High-Level Architecture

`sift` is a single headless Rust CLI backed by a SQLite catalog. Expensive work happens once per content hash and stays cached.

```text
[Source archive roots]
      │
      ▼
[scan] ──▶ catalog: files(path, size, mtime, taken_at, taken_src) + content hashes (blake3)
      │
      ├──▶ [dates] ──▶ virtual year | month (default) | ISO week groups
      │                  EXIF > MP4/MOV mvhd creation time > filename pattern
      │                  output/manifests/dates.json + output/dates/index.html
      │                  (no files moved, no model)
      │
      ▼
[Phase 1: dedup plan/apply]
      │   exact (size -> 16 KiB prefix -> full blake3)
      │   resized / similar / creation (dHash + 64x64 luma signature)
      │
      ├──(duplicates)──▶ output/_quarantine/<kind>/<root-id>/<relpath>
      │                    + output/manifests/dedup.plan.json + journal.jsonl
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
      ├──▶ [usearch HNSW] ──▶ kNN graph ──▶ visual clusters ──▶ output/_review/clusters/
      │
      └──▶ [taxonomy zero-shot] ──▶ output/sorted/<category>/
           + output/_review/unknown/
           + output/manifests/classify.json
```

## One-Command Run
`sift run <roots...>` chains scan -> dedup plan -> month date view. It needs no model, taxonomy, or network. Writes `manifests/{scan,dedup.plan,dates,run}.json` and `<out>/dates/index.html`; every stage resumes from the catalog. `sift dates --granularity year|month|week` reruns only the virtual date view.

## Catalog
- Single SQLite database (WAL mode), default `<out>/.sift/catalog.sqlite`, overridable with `--catalog`.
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
  - `journal`: id, op_id, ts, op, src, dst, hash, meta, status (`intent`/`ok`/`failed`/`restored`); `op_id` groups one operation; `hash` is the blake3 content hash of the copy; `meta` stores platform trash metadata; catalog uses WAL with `synchronous=FULL`
  - `roots`: id, path (scan roots; id = sanitized basename + 8-char blake3 of canonical root path)
- All writes are transactional per batch. Every long command checkpoints and resumes from the catalog.

## Output Layout
Default output: platform pictures directory + `sift-archive` (for example `~/Pictures/sift-archive`), overridable with `--out`/`SIFT_OUT`. Models default to platform cache `sift/models` (`--model-dir`/`SIFT_MODEL_DIR`); legacy `<out>/.sift/models` stays supported.

```text
<out>/
  .sift/
    catalog.sqlite
    progress.json                  # live state while a command runs; removed on exit
    frames/, hnsw-*.usearch
  sorted/<category>/...            # classified, unique media (copy/hardlink)
  _review/
    unknown/...                    # low-confidence or unmatched
    clusters/<cluster-id>/...      # visually similar group, review only
  _quarantine/
    <kind>/<root-id>/<relpath>     # duplicates, mirrored relative paths
  manifests/
    scan.json
    dedup.plan.json
    dedup.apply.json
    clean.json
    dates.json
    embed.json
    cluster.json
    classify.json
    organize.json
    review.json
    run.json
    journal.jsonl
  dates/index.html                 # virtual date view (year/month/week, lazy previews)
  review/index.html, thumbs/       # static review page + preview thumbnails
  taxonomy.toml                    # optional copy of the taxonomy used
```

## Date View
- `sift dates [--granularity month|year|week]` groups catalog media by capture date; default month.
- Extraction priority: EXIF `DateTimeOriginal` > `DateTimeDigitized` > `DateTime`; MP4/MOV `mvhd` creation time; validated filename patterns (compact/separated calendar dates, 10-digit epoch seconds, 13-digit epoch ms). `mtime` is never used; untrusted/missing dates go to `undated`.
- Week keys are ISO-8601 (`YYYY-Www`, Monday start). Groups sort newest first; undated last.
- Writes `manifests/dates.json` (granularity, counts, source breakdown, groups with items) and `<out>/dates/index.html` (self-contained page, `<img loading="lazy">` and `<video preload="none">` pointing at source `file://` URLs). No files are moved or copied.

## Safety Rules
- No permanent deletion. Apply commands copy/hardlink; originals untouched.
- `--out` must not overlap a scan root (either direction); scan also filters the
  output tree if it sits under a root.
- Place never replaces an existing destination: hardlink first; copy fallback
  writes a synced temp, fsyncs, then links into place without overwrite.
- Durable intent journal: intent row committed (`synchronous=FULL`) before any
  file is placed, status set to `ok`/`failed` after. Startup reconciler adopts
  completed intents and marks failed ones; orphan temp files are removed.
- `sift undo` removes only journaled sift-created files inside `--out` and only
  when the file content still matches the journaled blake3 hash. A file changed
  or recreated by the user is refused.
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
| `<out>/_quarantine/...`, `sorted/...`, `_review/...` | `fsutil::place_no_replace` via dedup apply / cluster / organize | Intent journal row before place; hardlink or synced temp + no-replace link; parent fsync; existing destination never overwritten; orphan temp cleaned by reconciler |
| `<catalog>` SQLite | `Catalog` (scan, embeddings, signatures, classifications, journal) | WAL, `synchronous=FULL`, transactional batches; busy timeout 10s |
| `<out>/manifests/*.json` | `fsutil::atomic_write` | Temp + fsync + rename + parent fsync; old manifest intact on failure |
| `<out>/manifests/journal.jsonl` | `apply::journal_finish` | Audit line appended after committed journal status; SQLite journal is the source of truth |
| `<out>/.sift/progress.json` | `progress::write_state` | Best-effort atomic temp + rename; throttle; removed on exit; stale file signals crash |
| `<out>/.sift/frames/...` | `video::extract_frames` | Regenerable cache; ffmpeg writes hidden `.sift-tmp-<pid>.jpg`, fsync, rename; failure removes temp |
| Model cache `<model-dir>/...` | `models::fetch` | Regenerable cache; temp + rename; verified model dir |
| User taxonomy file | `taxonomy::init` | Writes only with `--force` when the file exists |
| File removal | `undo` | Canonical path inside `--out`, not the source, content hash matches journal, intent journal row before unlink, empty parent dirs pruned only inside `--out` |
| Trash move (`clean`) | `clean` + `trash` platform backends | Catalog hash + actual file hash check, keeper exists and hash-checked, exact copies equal keeper; intent journal row before OS trash move; trash location/meta committed before `ok`; post-move hash verified where exposed (Linux/macOS) and rolled back on mismatch; Windows Recycle Bin via `IFileOperation` |
| Trash restore (`undo`) | `undo` + `trash` | Original path must be free (existing matching file treated as already restored); trashed hash re-verified before move; restore uses no-replace move; hash verified after restore; clean entry marked `restored`. macOS stores a hidden sidecar recording the original path for exact rollback |

## Review and Audit
- `sift review` reads `manifests/dedup.plan.json`, renders review-only groups (`similar`) into a self-contained `<out>/review/index.html` (embedded CSS/JS, no server/network) with 360px JPEG thumbnails under `review/thumbs/`. Approve/reject state lives in browser localStorage; the page downloads `review.decisions.json` for the user to save at `<out>/manifests/review.decisions.json`.
- `sift organize` validates approved decisions against the current plan (group id = blake3 of kind + keeper + copies) and adds approved copies to its skip set.
- `sift audit --format csv|html` reads the catalog journal plus `dedup.plan.json` and `classify.json` to attach a reason to every action (duplicate of keeper, classification score/margin/source, cluster membership, clean/undo) and summarizes other manifests.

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
