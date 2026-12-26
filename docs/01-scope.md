# Project Scope

## Problem
Manually sorting thousands of accumulated photos and videos takes too much time. Cloud AI/LLM sorting consumes tokens, runs slowly, and sends private media off-device. Real-archive testing showed that automatic categories are slow and collapse into broad buckets, while users mainly manage media by date.

## Goal
Build a fast, local, CLI-driven Rust sorter that:
1. Cuts down the total volume of files by isolating duplicates first.
2. Recovers trusted capture dates (EXIF, video creation time, validated filename dates) and moves media into year/month/week folders with reversible journaled moves.
3. Keeps semantic grouping and classification as experimental, opt-in commands, not part of the default workflow.

## In Scope
- **Phase 1 (Deduplication):** Recursive scan, exact duplicate detection (images and videos), near-duplicate detection (images), automatic keeper selection, and reversible move of duplicate copies into `<out>/Duplicates/Staged/<plan-hash>/` (JSON manifest + journal).
- **Date Sorter (Default):** Capture date extraction stored in catalog `taken_at`/`taken_src`; dry-run grouping by year, month (default), or ISO week; `--apply` moves files into `<out>/Dates/<label>/` flat by default (`--layout preserve` keeps `<folder-name>/<relative-path>`); readable month labels and nested week folders; undated bucket; no model. Moves revalidate content hash, never overwrite, and are reversible via undo.
- **Path Split:** `--out` holds media only. Reports/catalog/journal/review/doctor go to platform data dir; frames/indices/models go to platform cache dir.
- **Phase 2 (Experimental Semantic Grouping, `--features semantic`):** Video keyframe extraction, local CPU vision embedding generation, incremental on-disk vector caching, HNSW similarity indexing, visual clustering, and taxonomy-driven zero-shot classification. Kept opt-in after real-archive results showed broad categories and heavy runtime.
- **CLI Workflow:** Headless, scriptable, composable commands with JSON output. Dry-run defaults.
- **Configurable taxonomy:** User-supplied categories from prompts and/or example media, defined in an external TOML file.
- **Reversible move output:** Default is dry-run. Apply moves originals with durable intent/status journal, hash revalidation, no-overwrite, and undo back to source. No permanent deletion.

## Out of Scope (Do Not Build Yet)
- Cloud API calls or LLM token usage during normal operation.
- Permanent automatic file deletion. No `unlink`/`remove_file` in normal paths.
- Frame-by-frame video comparison.
- Blur detection, pocket-shot detection, or aesthetic scoring (may be revisited later).
- Non-CLI interfaces. Headless CLI and JSON only.

## Scale Target
- Current local archive basis: 11,196 files (9,143 images, 1,053 videos).
- Design target: 3x current volume, about 33,600 files, with headroom to 50,000 files.
- Structures chosen for this target: content-hash keyed SQLite catalog, `rayon` parallel hashing, multi-index banding perceptual lookup, f16 embedding storage, `usearch` HNSW index.

## Output
- Default media output root: platform pictures directory + `Sift` (for example `~/Pictures/Sift`), overridable with `--out` or `SIFT_OUT`. Data and cache dirs use platform `ProjectDirs` (`sift`) with `--data-dir`/`SIFT_DATA_DIR` and `--cache-dir`/`SIFT_CACHE_DIR` overrides.
- Plan first; explicit `--apply` moves files into the output tree with undo. Source files change only on apply and can be restored.
- Layout is defined in `02-architecture.md`.

## Success Criteria
- Runs completely offline on the target CPU-only laptop without exhausting RAM.
- Never modifies or deletes original files without explicit confirmation.
- Re-running against an already-scanned archive skips unchanged cached files.
- Produces deterministic JSON manifests for every planning and apply step.
- Completes full processing of ~34k mixed photo/video files with resumable checkpoints.
