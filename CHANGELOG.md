# Changelog

## [0.3.1] - 2026-12-28

### Changed

- `install.ps1` now accepts `-Features` (including `semantic`), installs the PowerShell completion under `<prefix>\share\powershell\sift.ps1`, and is exercised by Windows CI installer smoke tests.
- README documents Windows semantic install via `.\install.ps1 -Features semantic`.

## [0.3.0] - 2026-12-28

### Added

- `sift sort` primary workflow command (`run` remains an alias) with `--granularity`.
- In-place date sorting by default into `<root>/Sift/` managed libraries; `--out` remains explicit external output.
- `--root DIR` library selector for multi-root catalogs.
- Digest-bound `dates.plan.json`; `dates --plan FILE --apply` refuses stale plans.
- `--config-dir`/`SIFT_CONFIG_DIR`, canonical `--state-dir`/`SIFT_STATE_DIR`; `--data-dir`/`SIFT_DATA_DIR` remain aliases.
- `taxonomy init` defaults to the config directory; `classify`/`organize` resolve config taxonomy by default with legacy fallback warning.
- `status` and `doctor` report library managed paths, config/state paths, and out mode.

### Changed

- Managed `<root>/Sift/` trees are excluded from scans and planning; re-bucketing moves managed date files when granularity or layout changes.
- Unowned existing `<root>/Sift/` fails with conflict exit `4`; legacy trees require journal ownership proof.
- Undo handles chained moves and multi-output histories.
- Human dry-run previews show bounded bucket samples, plan manifest, and next command.
- CI smoke tests cover in-place sorting, hidden managed-tree exclusion, re-bucketing, undo, state/config separation, and the semantic taxonomy config default.

### Fixed

- Chained undo (date sort followed by re-bucketing) restores original paths newest-first.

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
