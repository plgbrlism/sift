# Project Scope

## Problem
Manually sorting thousands of accumulated photos and videos takes too much time. Simple rule-based sorting (filenames, dates, color histograms) cannot understand image content. Cloud AI/LLM sorting consumes tokens, runs slowly, and sends private media off-device.

## Goal
Build a fast, local, CLI-driven Rust tool that:
1. Cuts down the total volume of files by isolating duplicates first.
2. Groups and categorizes the remaining unique media accurately on CPU using local vision embeddings and vector search.

## In Scope
- **Phase 1 (Deduplication):** Recursive scan, exact duplicate detection (images and videos), near-duplicate detection (images), automatic keeper selection, and non-destructive output (JSON manifest plus copy/hardlink into quarantine tree).
- **Phase 2 (Semantic Grouping):** Video keyframe extraction, local CPU vision embedding generation, incremental on-disk vector caching, HNSW similarity indexing, visual clustering, and taxonomy-driven zero-shot classification.
- **CLI Workflow:** Headless, scriptable, composable commands with JSON output. Dry-run defaults.
- **Configurable taxonomy:** User-supplied categories from prompts and/or example media, defined in an external TOML file.
- **Non-destructive output:** Copy or hardlink first. Originals stay untouched unless an explicit move command is requested later.

## Out of Scope (Do Not Build Yet)
- Cloud API calls or LLM token usage during normal operation.
- Permanent automatic file deletion. No `unlink`/`remove_file` in normal paths.
- Frame-by-frame video comparison.
- Blur detection, pocket-shot detection, or aesthetic scoring (may be revisited later).
- GUI, TUI, or web dashboard. Headless CLI and JSON only for now.

## Scale Target
- Current local archive basis: 11,196 files (9,143 images, 1,053 videos).
- Design target: 3x current volume, about 33,600 files, with headroom to 50,000 files.
- Structures chosen for this target: content-hash keyed SQLite catalog, `rayon` parallel hashing, multi-index banding perceptual lookup, f16 embedding storage, `usearch` HNSW index.

## Output
- Default output root: platform pictures directory + `sift-archive` (for example `~/Pictures/sift-archive`), overridable with `--out` or `SIFT_OUT`.
- First pass copies or hardlinks into the output tree. Source files are not modified.
- Layout is defined in `02-architecture.md`.

## Success Criteria
- Runs completely offline on the target CPU-only laptop without exhausting RAM.
- Never modifies or deletes original files without explicit confirmation.
- Re-running against an already-scanned archive skips unchanged cached files.
- Produces deterministic JSON manifests for every planning and apply step.
- Completes full processing of ~34k mixed photo/video files with resumable checkpoints.
