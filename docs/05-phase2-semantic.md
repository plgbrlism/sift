# Phase 2: Local Semantic Grouping (Experimental, Opt-in)

> **Status:** Experimental and opt-in behind Cargo feature `semantic` (default off). Not part of `sift run`; default builds exclude it.
> Real-archive run (11,195 media, MobileCLIP2-S2) took ~32.5 min to embed pending
> files and produced broad buckets: people 5,193 (51%), memes 3,209 (32%),
> screenshots 1,989 (20%), unknown 293, documents 240, food 161, scenery 110.
> Visual clusters mostly collected same-meme/screenshot templates and burst shots;
> 950/1,298 clusters were already in one source folder. The primary product workflow
> is date-bucket sorting. Deduplication supports cleanup. Local vision grouping is
> an optional aid for manual sorting (`05` kept as reference for reuse).

## Objective
Group and categorize deduplicated photos and videos using local CPU vision embeddings with zero cloud calls.

## 1. Video Keyframes
- Probe duration with `ffprobe -show_entries format=duration` (fallback to in-house MP4 `moov/mvhd` box parser in `src/video.rs` for duration when ffprobe fails or is absent).
- Positions: videos under 3 seconds -> 1 frame at 50%; otherwise 3 frames at 20%, 50%, 80%.
- Extract via `ffmpeg`, one frame per position, using the model's input size (`vision_cfg.image_size`, 256 for MobileCLIP2-S2) with shortest-side scale + center crop to match `open_clip_inference` preprocessing:
  `scale=S:S:force_original_aspect_ratio=increase,crop=S:S`.
- Cache frames on disk by video content hash: `<cache-dir>/frames/<hash>/<idx>-<size>.jpg`; reused on rerun/re-embed.
- Missing ffmpeg/ffprobe, corrupt video, or zero duration -> recorded in `embed.errors` (stage `video`), other media continue.
- Use frames for both embeddings and optional review thumbnails.

## 2. Local Embeddings
- Implementation: `open_clip_inference` 0.5 (`ort` ONNX Runtime), `VisionEmbedder` + `TextEmbedder`.
- Default model: `RuteNL/MobileCLIP2-S2-OpenCLIP-ONNX` (MobileCLIP2-S2, ~405 MB; fast CPU model). Optional: S0 (smaller/faster), S3 (larger/slower) via `--model`. Model dir is the platform cache `sift/models/<model-id>` by default, overridable with `--model-dir` (legacy model-dir fallback).
- Embedding memory bounds (Batch 20): default `--batch-size 4` (was 8), decode pool 2 workers, `bound_image` downscales decoded images to <=1024px longest side (still well above model input); ORT built with `with_memory_pattern(false)`; cluster loads catalog f16 vectors directly and computes dot products without a second f32 copy.
- Benchmark on target laptop (i5-8250U, 100 images, batch 8; historical pre-Batch-20 numbers):
  - S2: 24.1 s (0.24 s/image), 405 MB model dir.
  - S3: 35.1 s (0.35 s/image), 1.0 GB model dir.
  - S2 remains the default; S0/S3 available via `--model`.
- No implicit downloads: `sift models fetch [--model ID]` downloads/validates the 9 required files into the local model dir using Hugging Face Hub; normal commands fail clearly if files are missing and never hit the network.
- Embeddings: 512-dim, L2-normalized, stored as f16 with a `dtype` column in the catalog keyed by `(model_id, content_hash)`.
- Batch size: default 8 (`--batch-size`), single ORT session; decode/video extraction in parallel per batch, SQLite checkpoint after every batch.
- `sift embed [--model ID] [--limit N] [--batch-size N]` handles both images and videos; skips hashes already in `embeddings` for the model; `--limit` for sample runs.
- Decode/extraction/inference failures are recorded in `embed.errors`, non-fatal; other media continue. Failed media remain pending for a later retry; fix or remove the source to clear them.
- Video aggregation: per-keyframe normalized vectors stored in `frame_embeddings` (with `frame_idx`, `ts_ms`); mean of frame vectors (re-normalized) stored in `embeddings` for clustering; per-label max cosine will use `frame_embeddings` in classification.

## 3. Incremental Vector Cache
- Embeddings keyed by content hash, so moving/renaming files does not re-embed.
- Model change creates a new `model_id` row set without invalidating the old one.

## 4. Similarity Indexing
- `usearch` 2.26 HNSW (cosine metric, F16 quantization, connectivity 16), built from cached f16 embeddings (`embeddings` table).
- Target ~34k vectors x 512 dims x 2 bytes ≈ 35 MB of vector data; HNSW index stays well under 16 GB.
- Index saved to `<cache-dir>/hnsw-<sanitized-model-id>.usearch` for inspection/reuse; rebuilt from catalog each `cluster` run for now.
- Supports kNN lookup for clustering and category prototype matching.

## 5. Visual Clustering
- Query k nearest neighbors per vector (`--k`, default 10); keep neighbors with cosine `>= --threshold` (default `0.80`).
- Edge is mutual only when both vectors select each other as neighbors.
- Greedy BFS from an unvisited seed over mutual edges; a candidate joins only if its cosine to the seed AND to the running centroid are both `>= threshold`. This prevents chain/bridge growth; cluster size is bounded by the seed's neighborhood connectivity. Tunable via `--k`/`--threshold`.
- Singletons are counted, not emitted as clusters.
- Cluster id: `cluster-` + first 12 hex chars of blake3 over sorted member hashes.
- Output fields per cluster: `id`, `size`, `representative_hash`, `representative` (path with highest average cosine to other members; ties by first sorted order), `mean_similarity` (mean pairwise cosine), `members` (`{hash, paths}`).
- Copy/hardlink all member paths into `Groups/<cluster-id>/<folder-name>/<relative-path>`; existing destinations skipped (`skipped`), originals untouched. Errors (missing file, unmatched root) recorded in `cluster.json` `errors`.
- Writes `manifests/cluster.json`; report counts `vectors`, `clusters`, `clustered_vectors`, `singletons`, `copied`, `hardlinked`, `skipped`, `index_path`, `elapsed_ms`.

## 6. Taxonomy Classification
Config comes from a user-provided TOML file (`--taxonomy`). No hard-coded category list is required.

- TOML: `version = 1`, `[[categories]]` entries with:
  - `name`: category name (unique, not `unknown`).
  - `output`: optional output folder override (unique, single path component).
  - `prompts`: list of text descriptions for zero-shot classification.
  - `examples`: optional list of folders/files for prototype embeddings (few-shot centroids).
  - `threshold`: minimum top probability to accept (default `0.25`).
  - `margin`: minimum top-1 minus top-2 probability gap (default `0.05`).
  - `prompt_weight`: optional 0..1 weight for prompt score when both prompts and examples exist (default `0.5`).
  - `description`: optional user note, ignored by scoring.
- Validation rejects unknown keys, missing prompts+examples, duplicate names/outputs, invalid output paths, reserved `unknown`, out-of-range threshold/margin/weight, unsupported version.
- Score modes:
  - `prompts` only: text prompt ensemble, best prompt cosine per category.
  - `examples` only: cosine similarity to category centroid (mean of example embeddings, normalized).
  - both: blended `prompt_weight * prompt + (1 - prompt_weight) * example`.
- Prompt embeddings cached in `text_embeddings` keyed by `(model_id, blake3(text))`; only uncached prompts load `TextEmbedder`.
- Example files: images/videos under listed paths; content hash looked up in catalog embeddings first, otherwise embedded via `embed::embed_files` (videos use keyframes). Centroid cached in `prototype_embeddings` keyed by model + blake3 of sorted example paths/sizes/mtimes.
- Category scores -> logits (`score * logit_scale + logit_bias` from `model_config.json`), softmax across categories (or sigmoid when `activation_function = "sigmoid"`).
- Decision rule: accept top category only if `top_prob >= threshold` AND `top_prob - second_prob >= margin`. Otherwise category `unknown`, source `threshold`.
- Video classification uses per-keyframe vectors from `frame_embeddings` with max cosine per category; images use the mean embedding row.
- Store taxonomy file hash in `classifications` so results are reproducible; reruns skip hashes already classified for `(taxonomy_hash, model_id)`.
- Writes `manifests/classify.json` with full current classification items (`hash`, `category`, `score`, `margin`, `source`), counts, pending/classified stats, errors.

Starter taxonomy is created only by `sift taxonomy init [--file FILE] [--force]`; it is not embedded in the binary.

## 7. Organize / Output
- `sift organize --taxonomy <FILE> [--model ID] [--apply]`:
  - Default is dry-run: computes items and writes `manifests/organize.json` (`applied: false`), creates no files, no journal entries.
  - `--apply` copies/hardlinks classified media into:
    - `Tags/<output>/<folder-name>/<relative path>` for accepted categories (`output` from taxonomy, default category name).
    - `Tags/Unknown/<folder-name>/<relative path>` for `unknown`.
  - Existing destinations are skipped (`skipped_exists`); originals stay untouched; hardlink first, atomic copy fallback.
  - If `manifests/dedup.plan.json` exists, removable dedup copies (`exact` groups plus approved copies from `review.decisions.json`) are skipped (`skipped_dedup`) so only unique media is sorted.
  - Every placed file is journaled (`organize:<category>`) in catalog `journal` and `manifests/journal.jsonl`.
  - Manifest `manifests/organize.json` includes `applied`, counts, `skipped_dedup`, items (`hash`, `category`, `output`, `src`, `dst`, `action`, `status`), errors.
- `sift undo` removes only files sift created (journaled `quarantine:*`, `dates:*`, `organize:*`, `cluster:*` entries), verifying each path is inside `--out` and not the original source; removes empty parent dirs; appends `undo` journal entries. Originals are never touched.
- `embed`, `cluster`, `classify`, `organize`, `scan` write their manifests under `<data-dir>/manifests/`.

## CLI Sketch
```bash
sift models fetch
sift embed --json
sift cluster --json
sift classify --taxonomy taxonomy.toml --json
sift --out ~/Pictures/Sift organize --json
```

## Open Items
- Exact threshold and margin defaults after trying on real archive.
- Whether to keep `videre`-style coarse pre-pass classes separately from user taxonomy.
