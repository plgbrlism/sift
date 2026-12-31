# Acknowledgements

sift builds on these open-source projects and reference implementations.

## sift

sift code and documentation are licensed under the Apache License, Version 2.0.
See `LICENSE`. The Android app and CLI archives include a copy under
`licenses/sift-Apache-2.0.txt`.

## Copied or adapted code

- `videre` — `https://github.com/aegea-dev/videre`, commit `34ca0e7`
  - Files: `src/signature.rs` (orientation-aware decode, `dhash`, `luma`,
    `signature_mad`), `src/dedup.rs` (dHash dedup constants and grouping rules,
    Takeout creation name logic).
  - Local mirror: `source/videre`.
- `img-fp` — `https://github.com/Danielnara24/img-fp`, commit `5bcacb3`
  - Files: `src/heif.rs` (dynamic `libheif` loader, trimmed to in-memory decode).
  - Local mirror: `source/img-fp`.

## Photo Sorter for Android

The Android app uses Photo Sorter for Android as a behavior and UI reference.
Its code is MIT licensed, Copyright (c) 2026 Atanu Biswas. Copied or adapted
files must keep this notice. The full MIT text is in
`licenses/photo-sorter-MIT.txt`.

Source: https://github.com/atanucsejgec/Photo-Sorter-Android

## Icons

Lucide icons are ISC licensed. The copyright and permission notice are in
`licenses/lucide-ISC.txt`.

Source: https://lucide.dev/

## City data

City names and places come from GeoNames, licensed under Creative Commons
Attribution 4.0 International (CC BY 4.0). The city list is reduced to country,
city, and coordinates. No endorsement by GeoNames is implied.

- Attribution: City names and places from GeoNames (https://www.geonames.org/),
  licensed under CC BY 4.0.
- License: https://creativecommons.org/licenses/by/4.0/
- Notice: `licenses/geonames-CC-BY-4.0.txt`

## MobileCLIP2

MobileCLIP2 model weights and ONNX derivatives are not part of sift and are
not included in the source tree, Android APK, CLI archives, or release assets.
They are covered by the Apple Machine Learning Research Model License
(`apple-amlr`), not by sift's Apache-2.0 license or any code license.

- License: Apple Machine Learning Research Model License (`apple-amlr`).
- Attribution: Apple Machine Learning Research Model is licensed under the
  Apple Machine Learning Research Model License Agreement.
- Source model: https://huggingface.co/apple/MobileCLIP2-S2
- OpenCLIP checkpoint: https://huggingface.co/timm/MobileCLIP2-S2-OpenCLIP
- ONNX derivative: https://huggingface.co/RuteNL/MobileCLIP2-S2-OpenCLIP-ONNX
- Notice text: `licenses/apple-amlr.txt`
- `G-LICENSE` remains unpassed. This notice does not grant rights to the model.

The Android app shows the license, attribution, and research-purpose limit
before semantic mode. Model files come from explicit local import only. The app
has no model downloader and no `INTERNET` permission. The CLI model fetch
command shows the license before download.

## ONNX Runtime

ONNX Runtime is MIT licensed, Copyright (c) Microsoft Corporation. The MIT
notice is in `licenses/onnxruntime-MIT.txt`. `ThirdPartyNotices.txt` is
included verbatim and is not translated in
`licenses/onnxruntime-ThirdPartyNotices.txt`.

Source: https://github.com/microsoft/onnxruntime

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
