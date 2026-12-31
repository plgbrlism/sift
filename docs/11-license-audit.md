# Dependency License Audit

Date: 2026-12-26. Source: workspace default and semantic feature dependency graphs. Workspace crates `sift-media-core` and `sift-media` are Apache-2.0; repository `LICENSE` is Apache-2.0.

## Summary

- No GPL/AGPL dependency in default CLI builds.
- Weak/copyleft expressions: `option-ext 0.2.0` (MPL-2.0, transitive via `directories`); semantic graph includes `colored` (MPL-2.0).
- `r-efi` is triple-licensed including permissive options.
- Semantic opt-in graph adds `open_clip_inference` (MIT), `ort`/`ort-sys` (MIT OR Apache-2.0), `usearch` (Apache-2.0), `hf-hub` (Apache-2.0).

## Notes

- MPL-2.0 crates are file-level weak copyleft. No source modifications; keep notices when redistributing binaries.
- Default builds exclude semantic ONNX/model dependencies. `sift models fetch` downloads model files explicitly and stores them in the cache dir.
- Re-run the license graph after dependency changes before release.

## MobileCLIP2 and ONNX Runtime (checked 2026-12-31)

- MobileCLIP2 weights and ONNX derivatives are under the Apple Machine Learning Research Model License (`apple-amlr`), research purposes only. They are not covered by the Apache-2.0, MIT, or other code licenses. The Android app bundles no weights and shows the license, attribution, and import consent gate. See `research/unified-android/references/mobileclip2-license.md`. `G-LICENSE` remains unpassed.
- Semantic graph pins `ort`/`ort-sys 2.0.0-rc.15` (MIT OR Apache-2.0), `open_clip_inference 0.5.0` (MIT), and `usearch 2.26.6` (Apache-2.0). `hf-hub 1.0.0` (Apache-2.0) is CLI-only and must not be in the Android app.
- `ort-sys` with `download-binaries` fetches ONNX Runtime 1.31.0 for `aarch64-linux-android+nnapi` from `cdn.pyke.io`. The archive reports commit `402979a`. ONNX Runtime is MIT (`Copyright (c) Microsoft Corporation`), and binary distribution also requires `ThirdPartyNotices.txt` (SHA-256 `143764b952fdb1a7c69ce653bfba74a7744d6a8a573bfb73e235fba356c83de3`), shipped verbatim and untranslated. Both texts are app assets and in `licenses/` in CLI archives.
- The `cdn.pyke.io` prebuilt archive is not source compilation or a trusted Maven artifact for F-Droid. `G-FDROID` needs a source-built ONNX Runtime or trusted Maven artifact path, or a build without semantic mode. `G-FDROID` remains unpassed.

## Release notice assets (2026-12-31)

- Notice files are in `android/app/src/main/assets/licenses/` and are copied into CLI archives as `licenses/`.
- The files cover sift Apache-2.0, Photo Sorter MIT, Lucide ISC, GeoNames CC BY 4.0, MobileCLIP2 `apple-amlr`, ONNX Runtime MIT, and ONNX Runtime `ThirdPartyNotices.txt`.
- `scripts/verify-release-artifacts.sh` checks required notices in every CLI archive and the APK, rejects model files and directories in every asset, and rejects an APK with `android.permission.INTERNET` or a non-arm64 ABI.
- These notice files are transparency artifacts. They do not grant MobileCLIP2 rights and do not pass `G-LICENSE`.
