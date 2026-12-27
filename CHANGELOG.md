# Changelog

## [0.2.0] - 2026-12-27

### Added

- Optional local ONNX vision grouping and classification behind the `semantic` feature.
- AI agent onboarding in README and `docs/12-ai-agent-onboarding.md`.
- Release automation for crates.io and draft GitHub releases.

### Changed

- Date sorting is the primary workflow. Deduplication and vision grouping support manual sorting.
- Week date buckets use `Dates/YYYY-MM/week-1` through `week-5`.
- Month date buckets use `Dates/YYYY-MM`.
- Week is the default granularity for `sift dates` and `sift run`.
- Flat file layout remains the default. `--layout preserve` is optional.
- Packages are `sift-media-core` and `sift-media`. The binary remains `sift`.
- CI smoke tests use the numeric week layout.

## [0.1.0] - 2026-12-24

### Added

- Initial crates.io release of `sift-media`.
