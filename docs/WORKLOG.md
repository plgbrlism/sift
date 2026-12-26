# Worklog

## 2026-12-26 — CLI-only cleanup

- Removed `sift-gpui` workspace crate and UI/Android port plans. Bento grid behavior extracted to separate `/home/paul/projects/bento-layout` project.
- Replaced HTML duplicate review page with CLI commands: `sift review list|keep|remove`, backed by validated schema v2 per-copy decisions.
- New readable output paths: `Dates/`, `Duplicates/Staged/`, `Tags/`, `Tags/Unknown/`, `Groups/`. Legacy journals remain undoable.
- Default media output root is platform Pictures `Sift`. GUI-specific defaults removed.
- `sift dedup plan` and `sift run` default to fast `exact`; smart modes use `--kinds all` or explicit kinds.
- SIGINT now sets `CancelToken`; cancellation reports cleanly and rerun resumes.
- CLI docs rewritten as CLI-only reference; UI docs removed; CI desktop GPU dependencies removed.

## Earlier milestones

- Core Engine service layer, typed error codes, progress events, cancellation.
- Safety engine: no-overwrite moves, hash revalidation, durable intent journal, crash reconcile, batched undo, OS trash cleanup and restore.
- Dedup: exact hash, resized, creation-name, perceptual similar, video keyframe confirmation.
- Dates: EXIF/MP4/filename capture date, year/month/week grouping, undated bucket.
- Semantic opt-in: MobileCLIP2 embeddings, HNSW visual clusters, taxonomy classification/organize.
- Benchmarks and eval harness; cross-platform CI and release packages.
