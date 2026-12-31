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

## Bundled place data and mode references

- `Photo-Sorter-Android` — `https://github.com/atanucsejgec/Photo-Sorter-Android`,
  commit `0129bd439b25c3ce98b8ef4df23c6d991d7ebbf2` (MIT License).
  Reference for Busy days, Events, Location, Camera, Type, Extension, all-file
  scanning, collision naming, and One by one rules. No Kotlin planner code is
  used at runtime.
- GeoNames city data — `https://www.geonames.org/`, Creative Commons
  Attribution 4.0 International (CC BY 4.0).
  Distributed as `crates/sift-media-core/data/cities.tsv.gz`, reduced to
  country, city, latitude, and longitude. See
  `crates/sift-media-core/data/GEONAMES.md` for the source, modification, and
  attribution notice. This data is not covered by the sift Apache-2.0 license.
