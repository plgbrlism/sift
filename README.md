# sift

A local, zero-token, CPU-friendly CLI pipeline in Rust that trims duplicate photos and videos, then groups the remaining archive using local vision embeddings and vector search.

## Why I Built This
Sorting thousands of accumulated photos and videos by hand takes too much time, and cloud AI/LLM sorting is slow, expensive in tokens, and sends private files online. Simple filename or color rules cannot tell what is actually inside a photo.

`sift` solves this by combining two proven ideas in one local CLI workflow:
1. **Cut the clutter first (Phase 1):** Remove exact duplicates (images and videos) and near-duplicate images before any categorization happens.
2. **Group visually with math, not chatbots (Phase 2):** Run a small local ONNX vision model on CPU to convert remaining photos and video keyframes into numeric vectors, then cluster similar items in milliseconds using an HNSW index.

## Scope

### Phase 1: Safe Deduplication
- Recursively scan target folders for images and videos.
- Detect exact duplicates using a 3-stage funnel: file size → partial `blake3` hash → full `blake3` hash.
- Detect near-duplicate images (resizes, compressed forwards, burst shots) using perceptual hashing.
- Select one "best" keeper per group (highest resolution and largest file size).
- Never delete files automatically—move duplicates to a reversible `quarantine/` folder or emit a dry-run JSON manifest.

### Phase 2: Local Semantic Grouping & Auto-Bucketing
- Extract 1 to 3 keyframes per video via `ffmpeg`.
- Generate 512-dim visual embeddings locally on CPU using `MobileCLIP2-S0` (`FP32` vision + `INT8` text) via `open_clip_inference`.
- Index embeddings incrementally on disk and query with `USearch` / `hnsw_rs` (HNSW graph).
- Auto-move high-confidence matches to user-defined categories and cluster the rest for one-command batch sorting.

### Out of Scope
- Cloud API calls or LLM token usage.
- Automatic permanent file deletion.
- Frame-by-frame video comparison.
- Blur or pocket-shot detection (reserved for later iterations).

## Hardware Target
Designed and tuned to run smoothly on CPU-only laptops:
- **Tested baseline:** Dell Latitude 5490 (Intel Core i5 8th Gen, 16 GB RAM, integrated GPU).

## Upstream Inspiration & Base Repos
- [`MasuRii/RustDupe`](https://github.com/MasuRii/RustDupe) — Multi-phase `blake3` hashing, perceptual hashing, safe trash/script export, and persistent caching.
- [`LowLevelLogic/synology-dedup-photos`](https://github.com/LowLevelLogic/synology-dedup-photos) — `rayon` parallelism, permanent hash/embedding caching, and dry-run-first semantic deduplication.
