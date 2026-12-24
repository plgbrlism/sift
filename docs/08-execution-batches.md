# Execution Plan: Batch by Batch

Each batch ends with: code compiles, tests pass, docs updated, `docs/WORKLOG.md` appended, and a small real-archive verification before moving on.

## Batch 0 — Documentation Finalization
- Finalize all docs under `docs/`.
- Record decisions in `WORKLOG.md`.
- Commit.
- **Gate:** user reviews final scope and plan.

## Batch 1 — Crate Scaffold, Catalog, and Scan (done)
- Set up `sift` crate: clap CLI with global flags, JSON envelope, error handling, logging to stderr.
- SQLite catalog with migrations (`files`, `signatures`, `embeddings`, `classifications`, `journal`).
- Media extension table (images incl. HEIC; videos incl. MOV).
- `sift scan <roots...>`: recursive walk, hardlink detection, size/mtime tracking, full BLAKE3 content hash for new/changed files, cache reuse by path + size + mtime.
- `sift status`.
- Unit tests for funnel, cache, extension classification, JSON envelope.
- **Gate:** passed: 358-file subset scanned, JSON and catalog verified; rescan showed 358 reused, 0 hashed; 2 unit tests green; clippy clean.

## Batch 2 — Exact Dedup Plan (done)
- Group by content hash; keeper order by size, oldest mtime, then smallest path.
- `sift dedup plan --kinds exact` writes `manifests/dedup.plan.json` (`groups`, `files_in_groups`, `copies`, `bytes_reclaimable`).
- No file changes; non-`exact` kinds rejected until later batches.
- **Gate:** passed: scanned 2025-pic (1,087 files) with 0 exact dups; fixture with identical copies produced 1 group, keeper `a.jpg`, copy `b.jpg`, no files moved; 5/5 unit tests green, clippy clean.

## Batch 3 — Perceptual Near-Duplicate Plan (done)
- Orientation-aware decode, 64-bit dHash, 64x64 luma signature, aspect/width/height stored in catalog by content hash.
- Multi-index banding candidate search, luma MAD verification, keeper comparison against group head to avoid chaining.
- Kinds: `resized`, `similar` (review-only), `creation` (Takeout suffix names). `similar` excluded from `copies`/`bytes_reclaimable`.
- HEIC/HEIF/AVIF via system `libheif` loaded dynamically (adapted from `img-fp`); decode failures recorded in `plan.errors`.
- **Gate:** passed: 1,445-file subset (2025-pic + 2026-pic) decoded in ~82 s first run (signatures cached), rerun 0.10 s; 1 resized group, 77 similar groups, 0 errors. HEIC + creation fixture: `a.HEIC` + `a-EFFECTS.HEIC` paired as creation, 0 errors. 11/11 tests green, clippy clean.

## Batch 4 — Dedup Apply (Copy/Hardlink) (done)
- Read plan, skip `review_only` groups, copy/hardlink losers into `_quarantine/<kind>/<root-id>/<relpath>` (root id from catalog `roots`, added in schema v3; hardlink first, atomic copy fallback).
- Journal append per placed copy in `manifests/journal.jsonl` and catalog `journal`; `dedup.apply.json` manifest with per-item action/status.
- Idempotent: existing identical destination -> `skipped_exists`; existing different destination -> conflict error, never overwritten.
- **Gate:** passed: 1 resized copy placed from resized plan (cross-device copy fallback), originals intact and byte-identical, quarantine tree correct, journal line written, rerun skipped 1 / placed 0; conflicting destination test covered by unit test; 13/13 tests green, clippy clean.

## Batch 5 — Embedding Model Pipeline
- `sift models fetch` for `MobileCLIP2-S2` via `open_clip_inference` local-dir APIs (`ort`).
- Image preprocessing and batched inference; checkpoint to catalog every batch.
- Benchmark `MobileCLIP2-S2` vs `MobileCLIP2-S3` on target laptop; record timing in `WORKLOG.md`; lock default.
- **Gate:** embed a 100-image sample; verify cache reuse and zero network after fetch.

## Batch 6 — Video Keyframes and Embedding
- `ffprobe`/`ffmpeg` extraction (1-3 frames at 20/50/80%), cached frames.
- Store per-frame vectors and derived mean/max vectors.
- Handle corrupt/unreadable videos as recorded errors.
- **Gate:** test sample mp4/mov files, including rotation and short clips.

## Batch 7 — HNSW Index and Visual Clusters
- `usearch` HNSW (cosine) from cached embeddings; deterministic kNN queries.
- Mutual-neighbor clustering with cosine threshold; output cluster JSON and `_review/clusters/<id>/` links.
- **Gate:** inspect cluster samples for sanity.

## Batch 8 — Taxonomy and Classification
- TOML taxonomy parser + validation; `taxonomy init`.
- Prompt ensemble text embeddings (cached per taxonomy text) + optional example prototypes.
- Score modes: prompts, examples, blended; threshold + margin rule; unknown fallback.
- **Gate:** classify a labeled sample; compare predicted vs known categories; tune thresholds.

## Batch 9 — Organize, Journal, Undo, and Reports
- `sift organize`: copy/hardlink into `sorted/<category>/` and `_review/unknown/`.
- Manifests for embed/cluster/classify/organize; journal for every created entry.
- Undo command that removes only entries created by sift (no originals touched).
- `THIRD_PARTY_LICENSES` and attribution.
- **Gate:** dry-run then apply on subset; verify source roots untouched byte-for-byte.

## Batch 10 — Full Archive Run and Wrap-Up
- Run full pipeline on the local archive with checkpoints.
- Record timings, counts, failures, and tuning in `WORKLOG.md`.
- Finalize docs, CLI help, and JSON schemas.
- **Gate:** user verifies output tree and signs off.
