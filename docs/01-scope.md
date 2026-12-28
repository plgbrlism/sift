# Project Scope

## Problem

Large mixed photo and video archives are hard to sort by hand. A single pass over thousands of files is slow and loses context. Automatic categories also tend to collapse into broad buckets and do not replace user judgement.

## Goal

Give people a fast local CLI that turns a large archive into small date-based review batches. The user sorts those batches. Deduplication and an optional local vision model reduce noise and help the user find related files.

## Primary Workflow

1. Scan local media once and recover capture dates from EXIF metadata, video metadata, and validated filename dates.
2. Group files into flexible date buckets by year, month, or week of month.
3. Keep week buckets small so manual sorting keeps its context.
4. Preview every bucket before moving files.
5. Move files into date folders with explicit `--apply`.
6. Restore changes with the journal and `undo`.

The date sorter is the primary workflow. It needs no model and no network.

## Supporting Features

- **Duplicate cleanup:** Plan exact and optional non-exact duplicate groups, review decisions, and move approved copies to the OS trash. Deduplication supports sorting and is not the primary purpose.
- **Local vision grouping:** Optional, opt-in commands for embeddings, clusters, taxonomy classification, and tagged copies. The default build excludes this feature. It supports manual sorting and does not make sorting decisions for the user.
- **Storage split:** media goes to `<root>/Sift/` (or explicit `--out`). Catalog, reports, journal, and decisions go to the state directory. Taxonomy config goes to the config directory. Frames, indexes, and models go to the cache directory.
- **Automation:** Stable JSON output, typed errors, exit codes, dry-run defaults, digest-bound date plans, and explicit apply authorization.
- **Reversible moves:** No-overwrite placement, hash revalidation, durable journal, and undo.

## Out of Scope

- Cloud API calls or LLM token use during normal operation.
- Automatic permanent deletion. The normal path uses reversible moves, undo, and OS trash.
- Face recognition, person identification, or family identification.
- Fully autonomous sorting without user review and explicit approval.
- Frame-by-frame video comparison.
- Blur detection, pocket-shot detection, and aesthetic scoring.
- Non-CLI interfaces. Headless CLI and JSON only.

## Scale Target

- Current local archive basis: 11,196 files (9,143 images, 1,053 videos).
- Design target: 3x current volume, about 33,600 files, with headroom to 50,000 files.
- Structures chosen for this target: content-hash keyed SQLite catalog, parallel hashing, multi-index perceptual lookup, f16 embedding storage, and HNSW indexing for optional semantic work.

## Output

- Default media output: each sorted library root sorts in place under `<root>/Sift/Dates/`. `--out DIR` or `SIFT_OUT` selects an explicit external destination with the same `Dates/`, `Duplicates/`, `Tags/`, and `Groups/` layout.
- Catalog, manifests, journal, and review decisions live in the platform state directory (`--state-dir`, `SIFT_STATE_DIR`; `--data-dir`/`SIFT_DATA_DIR` compatibility aliases). Taxonomy config lives in the platform config directory (`--config-dir`, `SIFT_CONFIG_DIR`). Frames, indexes, and models live in the cache directory (`--cache-dir`, `SIFT_CACHE_DIR`).
- Preview first. Explicit `--apply` moves files into the managed date tree. The journal can restore them, including chained re-bucketing moves.
- Layout is defined in `02-architecture.md`.

## Success Criteria

- Runs completely offline on the target CPU-only laptop without exhausting RAM.
- Never changes media without explicit confirmation.
- Re-running against an already scanned archive skips unchanged cached files.
- Produces deterministic JSON manifests for planning and apply steps.
- Completes full processing of about 34k mixed photo and video files with resumable checkpoints.
- Makes manual sorting of thousands of files practical through small date buckets and reversible moves.
