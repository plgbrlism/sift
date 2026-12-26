# sift CLI Roadmap

Status: 2026-12-26. Web UI and Android port plans removed. The bento grid was preserved as the separate `bento-layout` project.

## Done

- Local CLI for photo/video scanning, exact and near duplicate detection, video duplicate confirmation, date sorting, journaling, crash recovery, undo, OS trash cleanup.
- Optional local MobileCLIP2 tagging with user taxonomy.
- Dry-run first, no-overwrite moves, content revalidation, data-dir lock, model/manifest recovery.
- Cross-platform CI and release packaging for Linux, macOS, Windows.
- Line-oriented review workflow: `review list`, `review keep`, `review remove`; no browser review page.
- Readable output folders under `Dates`, `Duplicates/Staged`, `Tags`, `Groups`.
- SIGINT cancellation token wiring and resumable catalog.
- Plain readable CLI output; JSON envelopes for automation.

## Next

1. Verify smart duplicate modes on real libraries and tune thresholds.
2. Add per-phase timing and resume coverage for cancellation during perceptual and video stages.
3. Complete 1M-file benchmark on reproducible hardware.
4. Publish real-photo precision/recall report from `eval`.
5. Improve output-name collision handling tests across multiple roots.
6. Verify release packages on Linux, macOS, Windows.
7. Keep CLI command and JSON manifest docs synchronized with tests.

## Rules

- Dry-run stays default.
- No overwrite.
- Verify content before move, restore, or trash cleanup.
- Journal every action.
- Local and offline in normal runs.
- Semantic model download is explicit only.
- No GUI, Android port, or server in this repository.
