# Acknowledgements

sift builds on these open-source projects and reference implementations.

## Copied or adapted code

- `videre` — `https://github.com/aegea-dev/videre`, commit `34ca0e7`
  - Files: `src/signature.rs` (orientation-aware decode, `dhash`, `luma`,
    `signature_mad`), `src/dedup.rs` (dHash dedup constants and grouping rules,
    Takeout creation name logic).
  - Local mirror: `source/videre`.
- `img-fp` — `https://github.com/Danielnara24/img-fp`, commit `5bcacb3`
  - Files: `src/heif.rs` (dynamic `libheif` loader, trimmed to in-memory decode).
  - Local mirror: `source/img-fp`.

## Reference and basis for the design

- `RustDupe`, `synology-dedup-photos`, `czkawka`, `fastembed-rs`,
  `open-clip-inference-rs`, `vid-fp`, `hoshihash`, `rupphash`.
- `open_clip_inference` — OpenCLIP ONNX inference, MobileCLIP2 models.
- `usearch` — HNSW vector index.
- `kamadak-exif` — pure-Rust EXIF parsing for capture dates (BSD-2-Clause).
- `ffmpeg` / `ffprobe` — video keyframes.
