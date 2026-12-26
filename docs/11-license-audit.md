# Dependency License Audit

Date: 2026-12-26. Source: workspace default and semantic feature dependency graphs. Workspace crates `sift-core` and `sift-cli` are Apache-2.0; repository `LICENSE` is Apache-2.0.

## Summary

- No GPL/AGPL dependency in default CLI builds.
- Weak/copyleft expressions: `option-ext 0.2.0` (MPL-2.0, transitive via `directories`); semantic graph includes `colored` (MPL-2.0).
- `r-efi` is triple-licensed including permissive options.
- Semantic opt-in graph adds `open_clip_inference` (MIT), `ort`/`ort-sys` (MIT OR Apache-2.0), `usearch` (Apache-2.0), `hf-hub` (Apache-2.0).
- GPUI/GPUI-Kit/GPUI-Component and Android port dependencies removed with the GUI crate and dropped from audit scope.

## Notes

- MPL-2.0 crates are file-level weak copyleft. No source modifications; keep notices when redistributing binaries.
- Default builds exclude semantic ONNX/model dependencies. `sift models fetch` downloads model files explicitly and stores them in the cache dir.
- Re-run the license graph after dependency changes before release.
