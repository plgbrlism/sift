# High-Level Architecture

`sift` is a single headless Rust CLI backed by a SQLite catalog. Expensive work happens once per content hash and stays cached.

```text
[Source archive roots]
      │
      ▼
[scan] ──▶ catalog: files(path, size, mtime) + content hashes (blake3)
      │
      ▼
[Phase 1: dedup plan/apply]
      │   exact (size -> 16 KiB prefix -> full blake3)
      │   resized / similar / creation (dHash + 64x64 luma signature)
      │
      ├──(duplicates)──▶ output/_quarantine/<kind>/<root-id>/<relpath>
      │                    + output/manifests/dedup.plan.json + journal.jsonl
      │
  (unique media)
      │
      ▼
[Phase 2: keyframes + embeddings]
      │   images: direct decode
      │   videos: ffprobe duration + ffmpeg 1-3 frames at 20/50/80%
      │   MobileCLIP2 (ONNX via ort) on CPU, local model files only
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

## Catalog
- Single SQLite database (WAL mode), default `<out>/.sift/catalog.sqlite`, overridable with `--catalog`.
- Keyed by `blake3` content hash so renamed or moved files keep cached analysis.
- Tables:
  - `files`: path, hash, size, mtime_ns, ext, kind (image/video), identity, first_seen, last_seen
  - `signatures`: hash, dhash (u64), width, height, luma (64x64 blob)
  - `embeddings`: model_id, hash, dim, dtype (`f16`), vector, created_at
  - `frame_embeddings`: model_id, hash, frame_idx, ts_ms, dim, dtype, vector (per video keyframe)
  - `classifications`: taxonomy_hash, model_id, hash, category, score, margin, source, classified_at
  - `text_embeddings`: model_id, text_hash, dim, dtype, vector (prompt cache)
  - `prototype_embeddings`: model_id, cache_key, dim, dtype, vector (example centroid cache)
  - `journal`: id, ts, op, src, dst, hash, status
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
    embed.json
    cluster.json
    classify.json
    organize.json
    journal.jsonl
  taxonomy.toml                    # optional copy of the taxonomy used
```

## Safety Rules
- No permanent deletion.
- Copy/hardlink first; originals untouched.
- `apply` commands write an append-only journal and support an explicit undo.
- Dry-run is the default for plan/classify commands. Apply commands require an explicit flag or manifest path.

## Module Boundaries and Code Reuse
- Own thin crate, borrowing selected modules from permissive upstreams (see `06-references.md`).
- Keep `THIRD_PARTY_LICENSES` updated with repo, commit, license, and copied files.
- Do not copy code from GPL-only `rupphash`. Algorithm reference only.
- Primary upstream patterns:
  - `videre`: SQLite library schema, orientation-aware decode, dHash + 64x64 luma signature, dedup kinds/constants, zero-shot margin rule, MP4/MOV box parsing.
  - `RustDupe`: exact hash funnel, hardlink skipping, cache structure.
  - `czkawka`: perceptual hash variant ideas, later video similarity reference.
  - `open-clip-inference-rs`: ONNX MobileCLIP2 vision/text inference, local model dir loading.
  - `img-fp` / `hoshihash`: optional later deep near-duplicate matching.
  - `vid-fp`: optional later video dedup by keyframe fingerprints.
