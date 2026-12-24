# Phase 2: Local Semantic Grouping

## Objective
Group and categorize deduplicated photos and videos using local CPU vision embeddings with zero cloud calls.

## 1. Video Keyframes
- Probe duration with `ffprobe -show_entries format=duration` (fallback to in-house MP4 `moov/mvhd` box parser in `src/video.rs` for duration when ffprobe fails or is absent).
- Positions: videos under 3 seconds -> 1 frame at 50%; otherwise 3 frames at 20%, 50%, 80%.
- Extract via `ffmpeg`, one frame per position, using the model's input size (`vision_cfg.image_size`, 256 for S2) with shortest-side scale + center crop to match `open_clip_inference` preprocessing:
  `scale=S:S:force_original_aspect_ratio=increase,crop=S:S`.
- Cache frames on disk by video content hash: `<out>/.sift/frames/<hash>/<idx>-<size>.jpg`; reused on rerun/re-embed.
- Missing ffmpeg/ffprobe, corrupt video, or zero duration -> recorded in `embed.errors` (stage `video`), other media continue.
- Use frames for both embeddings and optional review thumbnails.

## 2. Local Embeddings
- Implementation: `open_clip_inference` 0.5 (`ort` ONNX Runtime), `VisionEmbedder` + `TextEmbedder`.
- Default model: `RuteNL/MobileCLIP2-S2-OpenCLIP-ONNX` (FP32 vision + INT8 text), model dir `<out>/.sift/models/<model-id>` by default, overridable with `--model-dir`.
- Benchmark on target laptop (i5-8250U, 100 images, batch 8):
  - S2: 24.1 s (0.24 s/image), 405 MB model dir.
  - S3: 35.1 s (0.35 s/image), 1.0 GB model dir.
  - S2 locked as default; S3 optional via `--model RuteNL/MobileCLIP2-S3-OpenCLIP-ONNX`.
- No implicit downloads: `sift models fetch [--model ID]` downloads/validates the 9 required files into the local model dir using Hugging Face Hub; normal commands fail clearly if files are missing and never hit the network.
- Embeddings: 512-dim, L2-normalized, stored as f16 in the catalog keyed by `(model_id, content_hash)`. `dtype` column added in schema v4.
- Batch size: default 8 (`--batch-size`), single ORT session; decode/video extraction in parallel per batch, SQLite checkpoint after every batch.
- `sift embed [--model ID] [--limit N] [--batch-size N]` handles both images and videos; skips hashes already in `embeddings` for the model; `--limit` for sample runs.
- Decode/extraction/inference failures are recorded in `embed.errors`, non-fatal; other media continue. Failed media remain pending for a later retry; fix or remove the source to clear them.
- Video aggregation: per-keyframe normalized vectors stored in `frame_embeddings` (with `frame_idx`, `ts_ms`); mean of frame vectors (re-normalized) stored in `embeddings` for clustering; per-label max cosine will use `frame_embeddings` in classification.

## 3. Incremental Vector Cache
- Embeddings keyed by content hash, so moving/renaming files does not re-embed.
- Model change creates a new `model_id` row set without invalidating the old one.

## 4. Similarity Indexing
- `usearch` HNSW (cosine metric), built from cached vectors.
- Target ~34k vectors x 512 dims x 2 bytes ≈ 35 MB of vector data; HNSW index stays well under 16 GB.
- Supports kNN lookup for clustering and category prototype matching.

## 5. Visual Clustering
- Build kNN graph (k ≈ 10-20) from HNSW.
- Cluster by mutual-neighbor cosine threshold (default cosine `>= 0.80`, tunable) rather than naive connected components, to avoid bridge chaining.
- Emit cluster ids, member paths, mean similarity, and representative member.
- Copy/hardlink cluster groups into `_review/clusters/<cluster-id>/` for optional human review.

## 6. Taxonomy Classification
Config comes from a user-provided TOML file (`--taxonomy`). No hard-coded category list is required.

- Each category may define:
  - `name`: output folder name.
  - `prompts`: list of text descriptions for zero-shot classification.
  - `examples`: optional list of folders/files for prototype embeddings (few-shot centroids).
  - `threshold`: minimum cosine/score to accept.
  - `margin`: minimum top-1 minus top-2 gap.
  - `output`: optional folder name override.
- Score modes:
  - `prompts` only: text prompt ensemble, take best prompt per category.
  - `examples` only: cosine similarity to category centroid.
  - both: blended score (default 50/50, configurable).
- Decision rule: accept top category only if `top_score >= threshold` AND `top_score - second_score >= margin`. Otherwise route to `_review/unknown/`.
- Classification is never run on videos without embeddings; video classification uses keyframe vectors.
- Store taxonomy hash in catalog so results are reproducible.

Starter taxonomy is created only by `sift taxonomy init`; it is not embedded in the binary.

## 7. Organize / Output
- `sift organize` copies or hardlinks unique media into:
  - `sorted/<category>/<relative path>` for accepted classifications.
  - `_review/unknown/...` for low-confidence items.
- Originals stay untouched. A journal allows undoing created entries.
- Default behavior is copy/hardlink; move requires an explicit later flag.

## CLI Sketch
```bash
sift --out /home/paul/Pictures/paul-archive models fetch
sift --out /home/paul/Pictures/paul-archive embed --json
sift --out /home/paul/Pictures/paul-archive cluster --json
sift --out /home/paul/Pictures/paul-archive classify --taxonomy taxonomy.toml --json
sift --out /home/paul/Pictures/paul-archive organize --json
```

## Open Items
- Exact threshold and margin defaults after trying on real archive.
- Whether to keep `videre`-style coarse pre-pass classes separately from user taxonomy.
