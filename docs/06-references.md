# References & Upstream Repositories

All repositories below are cloned under `source/` (gitignored) for study and selective reuse.

| Local path | Upstream | Commit | License | Role |
|---|---|---|---|---|
| `source/RustDupe` | `MasuRii/RustDupe` | `28ff5c6` | MIT | Exact dedup funnel, SQLite cache, hardlink handling, BK-tree perceptual pattern |
| `source/synology-dedup-photos` | `LowLevelLogic/synology-dedup-photos` | `7900a8a` | MIT | 127-bit dual-gradient dHash, `ort` CLIP vision, compressed embedding cache |
| `source/czkawka` | `qarmin/czkawka` | `65cfd4f` | MIT (icons CC-BY-4.0) | Exact dup, similar images (multiple hash algorithms/sizes, BK-tree), similar videos via ffmpeg/similario |
| `source/rupphash` | `Safari77/rupphash` | `da0b872` | `GPL-3.0-only AND Apache-2.0` | PDQ hash, MIH Hamming index, RAW/HEIC/JXL decode — algorithm reference only, no code copy |
| `source/img-fp` | `Danielnara24/img-fp` | `5bcacb3` | `MIT OR Apache-2.0` | Local-feature near-dup with geometric verification, packed cache, dynamic libheif |
| `source/hoshihash` | `viyh/hoshihash` | `4c16e3b` | MIT | Star-keypoint hash and quad matching (rotation/crop/flip tolerant), experimental |
| `source/fastembed-rs` | `Anush008/fastembed-rs` | `5c44c91` | Apache-2.0 | ONNX embedding API reference; default image model is older CLIP ViT-B/32 |
| `source/videre` | `aegea-dev/videre` | `34ca0e7` | Apache-2.0 | Closest architecture: Rust CLI + SQLite, dedup kinds, dHash + 64x64 luma signature, per-model embeddings, zero-shot classify margin, MP4/MOV box parsing |
| `source/open-clip-inference-rs` | `RuurdBijlsma/open-clip-inference-rs` | `ae9d82a` | MIT | `open_clip_inference` 0.5.0: OpenCLIP ONNX via `ort 2.0.0-rc.15`, MobileCLIP2-S2/S3 models, local-dir loading |
| `source/vid-fp` | `Danielnara24/vid-fp` | `30b54d5` | `MIT OR Apache-2.0` | Video keyframe perceptual fingerprints, re-encode/trim/clip detection, JSON reports |

## Primary Code Reuse Plan
- **`videre`** (Apache-2.0): catalog structure, orientation-aware image decode, dHash, 64x64 luma pixel signature, dedup kind constants (`RESIZED_MAX_BITS = 4`, `RESIZED_MAX_MAD = 0.5`, `ASPECT_TOLERANCE = 0.01`, `SIMILAR_MAX_BITS = 10`), top-1/top-2 margin classification rule, video box probing.
- **`RustDupe`** (MIT): size -> prefix -> full BLAKE3 funnel, hardlink skip, cache keyed by size + mtime.
- **`czkawka`** (MIT): perceptual hash algorithm references, BK-tree search, later video similarity reference.
- **`open-clip-inference-rs`** (MIT): MobileCLIP2 ONNX inference and preprocessing (`fast_image_resize` feature).
- **`img-fp` / `hoshihash`** (MIT/Apache-2.0): optional deep near-duplicate matching later.
- **`vid-fp`** (MIT/Apache-2.0): optional later video duplicate matching.
- **`fastembed-rs`** (Apache-2.0): alternative embedding API reference.
- **`synology-dedup-photos`** (MIT): embedding cache compression reference.
- **`rupphash`** (GPL-3.0-only AND Apache-2.0): read only; do not copy code.

Keep `THIRD_PARTY_LICENSES` updated with exact file list whenever code is copied.

## Used Crates
- Core: `clap`, `serde`, `serde_json`, `rusqlite` (bundled), `rayon`, `walkdir`, `blake3`, `anyhow`, `toml`
- Phase 1: `image`, `libloading` (dynamic `libheif`), `half` (f16 storage)
- Phase 2: `open_clip_inference`, `hf-hub` (blocking, fetch only), `ndarray`, `usearch`, `ffmpeg`/`ffprobe` CLI
- Tests: built-in test harness; temporary directories under system temp

## Not Used
- `bk-tree`: replaced by `videre`-style multi-index banding (no dependency).
- `jwalk`, `kamadak-exif`, `thiserror`, `tracing`, `directories`: not needed in current single-binary CLI; standard error handling and explicit paths used.
- `fast_image_resize`: enabled through `open_clip_inference` feature only.
