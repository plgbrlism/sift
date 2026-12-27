# Architecture

sift is a local Rust CLI for fast, reversible date-bucket sorting. Deduplication and optional local vision grouping support manual sorting. The workspace has two crates:

- `crates/sift-media-core`: catalog, scanning, dedup, dates, moves, journal, trash, undo, semantic modules, and `service::Engine`.
- `crates/sift-media`: clap CLI, human output, JSON envelope, progress, manifests.

## Pipeline

```text
scan -> catalog (SQLite + content hashes + capture dates)
  ├─ dates -> dates.json -> apply moves into Dates/<label>/ (flat default; preserve keeps <folder>/<rel>)
  ├─ dedup plan -> dedup.plan.json -> review decisions -> clean --apply (OS trash) / dedup apply (staged moves)
  └─ semantic opt-in -> embeddings -> clusters/taxonomy -> Tags/<tag>/<folder>/<rel>

The date sorter is the primary workflow. Deduplication supports cleanup before or after sorting. Semantic grouping is optional and outside the default build.
```

## Storage

- Media output (`--out`, default platform Pictures `Sift`) contains media only.
- State lives in platform data dir (`sift`): `catalog.sqlite`, `.sift.lock`, `progress.json`, `manifests/`, `doctor/` (bounded, path-redacted support bundle).
- Cache lives in platform cache dir (`sift`): frames, indexes, models.
- Data/cache dirs are separate from output.

## Moves and journal

- Dry-run default.
- Moves revalidate hashes, use atomic no-replace rename when possible, then link+unlink, else copy+fsync+verify+unlink.
- Batched intent rows are committed before mutation; statuses and catalog path updates commit after directory sync.
- Startup reconcile adopts completed intents, fails safe incomplete ones, and removes orphan `.sift-tmp-*` files.
- `journal.jsonl` is rebuilt atomically from SQLite on startup when missing or different.
- `clean` rechecks keeper/copy hashes and moves verified duplicates to platform trash; undo restores after hash checks.
- `fsutil::place_no_replace` copies via synced temp and no-replace rename; it never hardlinks.

## Output tree

```text
<out>/
  Dates/YYYY/<file>
  Dates/YYYY-MM/<file>
  Dates/YYYY-MM/week-N/<file>
  Dates/Undated/<file>
  # --layout preserve: <date-label>/<folder-name>/<relative-path>
  Duplicates/Staged/<plan-hash>/<folder-name>/<relative-path>
  Tags/<tag>/<folder-name>/<relative-path>
  Tags/Unknown/<folder-name>/<relative-path>
  Groups/<group-id>/<folder-name>/<relative-path>
```

Legacy `_staging`, `_quarantine`, `sorted`, and `_review` journals remain undoable.

## Review decisions

- `dedup.plan.json` carries schema v2, policy v1, algorithm v2, sorted scan roots, match thresholds, per-file content hashes, and a BLAKE3 `digest`. Groups carry `kind`, `keeper`, `copies`, `review_only`. Only `exact` groups have `review_only=false`; `creation`, `resized`, `similar`, and `video` are review-only.
- `apply` and `clean` validate plan versions, thresholds, digest, roots, catalog file hashes/size/mtime, and policy consistency before mutation; edited or stale plans fail closed.
- `review list` prints groups with stable ids, keeper/copy resolution, per-copy states, and match distance against the keeper (dHash bits and luma MAD; `null`/unknown without signatures). `review keep|remove` writes schema v4 `keep`/`remove`/`undecided` states with `plan_digest`; old versions (v3 and earlier), digest mismatches, stale groups, invalid paths, or changed kind/keeper/copies fail validation.
- One `ActionPolicy` is shared by `clean`, `dedup apply`, `dates`, and `organize`: exact + undecided removes (even if also in a non-exact group); non-exact + undecided keeps; keep wins conflicting file states; keeper paths in any group are protected. Latest `review keep/remove` applies to every occurrence across groups.
- `review list` warns/shows undecided on stale/old decisions; `review keep/remove` backs them up to `.bak.<timestamp>`, warns, and starts fresh. Mutations still refuse stale decisions with recovery guidance.
- Without a decisions file, exact copies are removable and non-exact copies are kept.

## Errors

- Per-item report errors use `ErrorRecord { code, path, stage, error, retryable, hint }`; module aliases (`ApplyError`, `ScanError`, etc.) share the type.
- `ErrorCode` values originate at operation sites. IO errors map by `io::ErrorKind`; `coded()` carries codes through `anyhow` chains; `error_code()` extracts them. No message-substring classification.

## Service layer

`CoreConfig` and `Engine` own the data-dir lock, catalog, startup reconcile, and journal repair. Methods cover scan, dedup, dates, review groups/decisions, clean, undo/undo_operation, operations, audit, eval, doctor, taxonomy spec/save, and semantic operations. Progress/cancel use `Progress` and `CancelToken`; CLI wires Ctrl+C to cancellation.

## Cross-platform

- Supported CLI targets: Linux x86_64, Linux arm64, macOS (Apple Silicon arm64; default CLI also builds on Intel x86_64), Windows x86_64; MSRV Rust 1.89.
- CI: Linux x86_64/arm64, macOS x86_64/arm64, Windows x86_64; MSRV job; optional semantic tests on Linux and Windows. Release archives: Linux x86_64/arm64, macOS arm64, Windows x86_64.
- Platform trash via `trash` crate: freedesktop on Linux, Finder on macOS, Recycle Bin on Windows.
