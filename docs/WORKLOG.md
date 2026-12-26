# Worklog

## 2026-12-26 — Baseline, MSRV, and support matrix

- Baseline verified: `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings`, `cargo test --locked` (83 tests), and release build pass on stable.
- Tested MSRV: `cargo test --locked` and release build pass on Rust 1.89.0. Workspace metadata sets `rust-version = "1.89"`; CI runs an MSRV job.
- Supported default CLI targets: Linux x86_64, Linux arm64, macOS arm64 (Apple Silicon), Windows x86_64. Prebuilt archives: Linux x86_64, macOS arm64, Windows x86_64; Linux arm64 builds from source.
- CI matrix aligned with the support matrix: Linux x86_64/arm64, macOS arm64, Windows x86_64; semantic tests on Linux and Windows; MSRV job on Linux.
- Default build tree verified: `cargo tree -p sift-cli` includes only CLI/core default dependencies; semantic/model crates stay behind the `semantic` feature.
- Workspace is CLI-only (`sift-core` + `sift-cli`); docs describe the CLI product and supported targets.
- Added CLI review commands (`sift review list|keep|remove`) with schema v2 per-copy decisions.
- Default media output root is platform Pictures `Sift`; state and cache use platform data/cache dirs.
- `sift dedup plan` and `sift run` default to fast `exact`; smart modes use `--kinds all` or explicit kinds.
- SIGINT sets `CancelToken`; cancellation reports cleanly and rerun resumes from the catalog.

## Earlier milestones

- Core Engine service layer, typed error codes, progress events, cancellation.
- Safety engine: no-overwrite moves, hash revalidation, durable intent journal, crash reconcile, batched undo, OS trash cleanup and restore.
- Dedup: exact hash, resized, creation-name, perceptual similar, video keyframe confirmation.
- Dates: EXIF/MP4/filename capture date, year/month/week grouping, undated bucket.
- Semantic opt-in: MobileCLIP2 embeddings, HNSW visual clusters, taxonomy classification/organize.
- Benchmarks and eval harness; cross-platform CI and release packages.
