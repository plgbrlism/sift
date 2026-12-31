# Worklog

## 2026-12-31 - Materialization apply and undo

- Added materialization plan creation/validation and feature-gated `semantic`/`model_manifest` modules.
- Added apply and undo support for Copy, Link, RemoveCopy, and RemoveLink actions, including crash reconcile rules and inode/hash checks.
- Updated `plan-v1.schema.json` for materialize modes, metadata, and actions.
- Verified with `cargo test -p sift-media-core --features semantic --test materialize_plan` (4 passed) and workspace tests.

## 2026-12-31 - B-CORE library, plan, and reset hardening

- Scan cache now replays journal moves on sequence mismatch and rebuilds a missing cache without claiming every file was newly added. Normal apply and cache deletion no longer bump revision.
- Move fallback writes and verifies a synced temporary copy before no-replace placement, destination verification, and source removal. Reconcile removes sift temp files only under `Sift/` and keeps both files when both verify.
- Plan apply reports structured per-item errors, exits 3 with `partial: true` on item failures, and advances revision only when at least one move completes.
- Applying an undo plan records the target operation as undone or partially undone. Operation records use the plan kind.
- Newer library schemas allow read-only `library info`; mutations refuse unchanged. Schema and golden plan fixture cover traversal-safe paths and sealed digest parsing.
- Tests: `cargo test --workspace --offline`; G-STORAGE remains recorded as unpassed under D-25 in `research/unified-android/16-g-storage-report.md`.

## 2026-12-31 - Android 14 storage proof with Termux and Android 11 gate decision

- G-STORAGE harness replaced POSIX `flock` (returns `ENOSYS` on Android shared-storage FUSE) with an exclusive-directory lease lock: `mkdir` claim, `owner.json` token/pid/uid/timestamps, 1.5 s lease, 250 ms heartbeat, stale-claim rename recovery, token-checked release.
- Android 14 / API 34 physical device (Infinix X6711) app session passed 17/18 checks with 0 failures; the pending app-local SQLite crash mode separately returned `integrity=ok`, `journal_mode=delete`, no WAL, 1000 rows.
- Real Termux peer (`com.termux` 0.118.3, UID 10350) handled 23 requests with 0 failures across lock exclusion, lock death recovery, atomic replace, placement/fsync, journal handoff, and SQLite benchmarks. Evidence is under `research/unified-android/evidence/g-storage/2026-12-31-infinix-x6711-api34-termux/`.
- Owner decision D-25: no physical Android 11 phone is available. Phase 2 proceeds on the Android 14 physical device; API 30 emulator testing is compatibility smoke only. `G-STORAGE` and `G-DEVICE` remain unpassed until physical Android 11 evidence exists or the owner explicitly changes gate scope. Do not tag 1.0.
- Documented in `research/unified-android/15-open-questions.md` and `16-g-storage-report.md`.

## 2026-12-28 - Windows installer parity

- `install.ps1` adds `-Features` (e.g. `semantic`) and installs the generated PowerShell completion under `<prefix>\share\powershell\sift.ps1`.
- README documents `.\install.ps1 -Features semantic`; Windows CI runs an installer smoke test checking binary and completion installation.
- Released as v0.3.1 patch after v0.3.0.

## 2026-12-28 - In-place libraries, storage separation, sort workflow, dates plan binding

- Date sorting now defaults in place under `<root>/Sift/Dates/...`; `--out` remains explicit external output. One reserved `Sift/` managed tree per root holds Dates, Duplicates/Staged, Tags, and Groups. Owned managed trees are excluded from scan/dedup/dates/prune while catalog and journal remain.
- Unowned existing `<root>/Sift/` fails with `conflict` exit `4`; case-insensitive collisions rejected; legacy trees accepted only when journal history proves ownership.
- `sift sort` is the primary workflow command; `run` remains alias. In-place run/sort accepts one root; multiple roots require separate runs or `--out`. `--root DIR` selects a library when the catalog has multiple roots; dates and in-place dedup require one selected root.
- Re-bucketing works on catalog-known files already under managed `Dates/` when granularity or layout changes. Undo handles chained moves newest-first and restores original paths.
- `dates` previews write digest-bound `manifests/dates.plan.json`; `dates --plan FILE --apply` refuses stale/changed plans with exit `4` before creating a managed dir or moving media. Reports add `plan_digest`, `plan_manifest`, `rebucketed`, `already_sorted`, and `out`.
- Human date/sort previews list up to 10 buckets with counts and sample destinations, plan path, and exact next command.
- Storage classes split: config dir for taxonomy, canonical `--state-dir`/`SIFT_STATE_DIR` with `--data-dir`/`SIFT_DATA_DIR` aliases, cache dir, media. `taxonomy init` defaults to config dir; classify/organize resolve config taxonomy by default and warn on legacy `<out>/taxonomy.toml`. `doctor`/`status` report config/state/out mode and root managed dirs; legacy state dir produces migration hint; no auto-move.
- Undo/reconcile accept recorded managed dirs, `<root>/Sift`, and legacy default output root.
- Tests added in `crates/sift-media/tests/contract.rs`: in-place sort/re-bucket/chained undo, unowned `Sift/` conflict, multi-root selection, stale dates plan no-mutation, `--state-dir` alias/conflict, semantic taxonomy config-dir default and missing hint. Schemas updated; `sort.schema.json` added; docs/completions/man pages regenerated.

## 2026-12-27 - Numeric week buckets and week default

- Date folders now use `Dates/YYYY-MM` for months and `Dates/YYYY-MM/week-N` for month-local weeks, with `week-1` through `week-5`.
- Default date granularity is week for `sift dates` and `sift run`. Flat file layout remains the default.
- Existing dated folders and journals remain valid for undo. New applies use the new layout.

## 2026-12-26 — Month-local week numbering

- Week granularity now resets per month: `week-01` days 1-7 through `week-04` days 22-28, with `week-05` for days 29-31. Paths remain `Dates/YYYY-MM-month/week-WW/<file>`.
- Week group keys and journal ops use `YYYY-MM-Www` to distinguish same week numbers across months. Removed ISO week-of-year use from timeline; updated docs, tests for month rollover and week-05, and test count (`156` default tests: `107` core + `49` CLI).


## 2026-12-26 — CLI color and readable human output

- Added global `--color auto|always|never` (default `auto`), respecting TTY, `NO_COLOR`, and `TERM=dumb`; `--json` always strips color. Added direct `anstream`/`anstyle` dependencies already present transitively via clap.
- Standardized human output: command header/rule, cyan labels, green `ok`, yellow `warning`/`dry-run`, red `error`, cyan IDs/`next`/`hint`, dim paths, aligned doctor/status/review fields, and error-record hints. Dry-run commands show `next:` hints.
- Regenerated CLI docs and added contract test for color always/never/piped/JSON and colored error hints. Docs updated for color behavior and test count (`154` default tests: `106` core + `48` CLI).


## 2026-12-26 — Readable date folders, flat layout default, and collision names

- Date folders now use `YYYY-MM-month` (for example `2024-01-january`) and weekly output nests as `YYYY-MM-month/week-WW`. Week month comes from the ISO week's Thursday so a week never splits across months.
- `dates` and `run` default to `--layout flat` (basename directly under the date folder); `--layout preserve` keeps `<source-folder>/<relative-path>`. Flat basename collisions use a deterministic `-<8-char-source-hash>` suffix derived from root id + relative path; identical existing content is skipped, existing different content is never overwritten. Undo uses the journaled final destination and restores the original path.
- Reports add `layout` and group `label`; journal `op` keys remain stable. Updated README, architecture/scope/CLI docs, schemas, generated CLI docs, and tests for month labels, ISO week month boundaries, week nesting, flat/preserve layouts, collisions, and undo.


## 2026-12-26 — Review list resolution and match distance

- `review list` now reports keeper/copy resolution (`WIDTHxHEIGHT`) and per-copy match distance against the keeper: exact 0 bits/MAD 0, resized/similar dHash Hamming bits and luma MAD, video max over matched keyframes, and `null`/`unknown` when signatures are absent (`creation` no numeric distance). Image dimension fallback runs when no signature is cached.
- `ReviewGroup` adds `keeper_resolution`; copies add `resolution` and `match_distance { kind, dhash_bits, luma_mad }`. Updated review-list schema, CLI human output, docs, and roadmap test count.
- Tests: CLI review list JSON/human metrics; core annotation tests for similar/exact/video/creation and missing-signature fallback.


## 2026-12-26 — Targeted undo and dry-run preview

- Added `sift undo --op <id>` and `--dry-run`; plain `undo` still reverts all undoable journal history.
- `UndoReport` adds `applied`, `planned_remove`, `planned_restore`; dry-run performs eligibility/hash checks, reports planned actions, and leaves files, journal, and catalog untouched. Unknown `--op` fails `not_found` with an audit hint.
- Documented finding operation ids via `sift audit --format csv`/`journal.jsonl`; regenerated completions/man pages; updated undo schema.
- Tests: targeted undo/dry-run preview/unknown id via CLI; dry-run preview of sift-created removal via core.


## 2026-12-26 — Dedup apply dry-run by default

- `sift dedup apply` is now dry-run unless `--apply`; dry-run reports `applied: false`, `placed: 0`, planned items, and writes the manifest without moving media.
- Updated CLI help/completions/man pages, schema, CI smoke commands, quickstart tests, docs, and existing mutating tests.
- Added `dedup_apply_is_dry_run_without_apply_flag`: dry-run preserves sources and staging; `--apply` moves exactly as before.


## 2026-12-26 — Safe catalog pruning on rescan

- `scan` now prunes missing files from `files` only under roots that completed successfully; offline roots, unreadable folders/errors, and cancelled scans skip pruning. Journal/signature/embedding history stays intact.
- Added `ScanReport.pruned`, scan schema field, and docs (`README`, `04`, `07`, `roadmap`).
- Tests: deleted-file prune + journal retention; offline root skipped while healthy root prunes; unreadable folder prevents prune; cancelled scan does not prune.


## 2026-12-26 — Similar keeper ordering and algorithm version bump

- `similar` keeper now sorts by resolution descending, size descending, older mtime, then path; bumped `ALGORITHM_VERSION` to 2 (old plans rejected as stale).
- Added `similar_keeper_prefers_resolution_then_size_then_older_mtime_then_path`; updated plan golden and docs.


## 2026-12-26 — Review decision recovery and occurrence overrides

- `review keep/remove` now applies the latest state to every occurrence of selected copy paths across all groups; keep still wins when a decisions file itself has conflicting states.
- `review list` warns and shows undecided when `review.decisions.json` is stale/old/corrupt without modifying the file; warnings appear in JSON envelope and stderr.
- `review keep/remove` backs up stale/old/corrupt decisions to `review.decisions.json.bak.<timestamp>`, warns, and starts fresh from the current plan. Mutating commands still refuse stale decisions with recovery guidance (`sift review keep|remove <GROUP_ID>`).
- Shared exact copy in an exact + non-exact group now follows exact default (removable unless keeper or explicitly kept).
- Tests added: CLI keep-then-remove on shared copy; stale v3 and stale-digest recovery/list warnings/backups; conflicting file state keep-wins; shared exact-copy policy. 136 default tests (98 core + 38 CLI) pass; fmt/clippy/semantic/MSRV/generated-docs checks pass.


## 2026-12-26 — Shared three-state review policy and keeper protection (bugs 1–3)

- Replaced the separate `clean.rs`/`dedup.rs` approval predicates with one `review::ActionPolicy` shared by `clean`, `dedup apply`, `dates`, and `organize`.
- Bumped `DECISIONS_VERSION` to 4 and replaced `decision`/`remove` fields with per-copy `states` (`keep`, `remove`, `undecided`) bound to `plan_digest`; v3 and earlier files fail with clear `sift review` regeneration guidance.
- Policy: exact + undecided removes; non-exact + undecided keeps; explicit keep wins over remove across overlapping groups; keeper paths in any plan group are protected from removal as copies in another group.
- Updated `review list` JSON/human output to show states; updated `review keep/remove` to write all three states; updated review-list JSON schema and docs (`README`, `02`, `04`, `07`, `roadmap`, `WORKLOG`).
- Added tests: v4 schema/old-version rejection; shared policy default/explicit states; keeper protection and keep-over-remove precedence; end-to-end exact+similar fixture with `clean` and `dedup apply` moving the same copies; review keep exact blocking clean/apply/dates skip; overlapping-group keeper protection through CLI.


## 2026-12-26 — Path canonicalization fix, CI recovery, real-archive validation

- Root cause of Windows/macOS CI failures: raw `--out` paths were stored as catalog destinations while scan roots/catalog files were canonical; macOS `/var` vs `/private/var` and Windows `RUNNER~1` vs long paths made `locate()` fail with `no scan root matches this path`. Exit code `3` from batch 4 exposed the latent bug; Linux previously nested output files.
- Fixed canonical output handling in `Engine`, dates/apply/organize/cluster; `locate()` now falls back to resolved source paths; output-tree entries are skipped in dates (timeline), dedup planning (`plan_excluding_out`), organize, and cluster.
- Fixed doctor redaction to also map raw input path variants (progress files with `/var` or short Windows paths).
- Added regression tests: exact output path/no nesting, dates after dedup apply skipping staged output, replan ignoring output, symlinked output canonicalization; updated apply staging assertion. Total 125 default tests (93 core + 32 CLI).
- CI matrix now includes macOS arm64 (`macos-latest`) alongside Intel; latest run `51925063836` is green for Linux x86_64/arm64, macOS x86_64/arm64, Windows x86_64, and MSRV.
- Real archive validation (`google-photos-backup/clean`, 10,136 files, ~38 GB) into recreated `sorted-backup-by-sift`: scan 107.096 s (10,136 hashed, 0 errors, 10,115 dated); exact dedup 0.043 s (0 groups); dates dry-run 0.351 s; dates apply 120.438 s (10,136 placed, 0 copies, 0 errors, 49 month groups, output only `Dates/`). Real-media held-out accuracy eval still open (no labels).
- Roadmap now contains consolidated verification ledger for batches 0-8 and current open findings; docs/10 records real archive validation.


## 2026-12-26 — Doctor diagnostics and redacted support bundle

- `sift doctor` now reports `semantic_feature`, `lock_path`/`lock_held`, output filesystem `disk_free_bytes`/`disk_total_bytes` (statvfs/GetDiskFreeSpaceEx), and `bundle_redacted`.
- Bundle under `<data-dir>/doctor/` remains bounded (`report.json`, `summary.txt`, last 200 journal rows, `progress.json`) and is path-redacted by default: absolute paths become `<out>`, `<data>`, `<catalog>`, `<model-dir>`, `<root-N>`; root IDs become `root-N`; warning paths redacted; journal-tail `src`/`dst`/`meta` become `<redacted>` while op/kind/status/op_id/hash remain; progress path substrings redacted. No media/credentials/env values/taxonomy examples copied.
- Added fsutil disk-space helper (Unix statvfs, Windows GetDiskFreeSpaceExW); doctor human output shows semantic/lock/disk/bundle-redaction fields.
- Docs updated (`README`, `02`, `07`, bug-report template, `roadmap`, `WORKLOG`), including doctor bundle disclosure and agent workflow steps.
- Tests added: disk-space consistency; doctor bundle redaction/exclusion; existing doctor diagnostics; 123 default tests (93 core + 30 CLI) pass, semantic/MSRV/clippy/fmt/generated-docs checks pass.

## 2026-12-26 — Measured 1M benchmark and evaluation rerun

- Completed 1M-file placeholder benchmark on release binary (`175dfa1`, default features, ext4, i5-8250U, 16 GiB): scan 113.734 s wall / 320.392 s CPU / 876.3 MB peak RSS / 411.1 MB state; exact dedup plan 4.116 s / 682.7 MB RSS; exit 0 both; 1M set 3,906.2 MB allocated; harness cleaned set/output.
- Merged 1M rows into `docs/benchmarks-results.json` with binary/commit/rust/target/features/filesystem metadata on new rows; documented environment, command, scaling, and placeholder-only limitation in `docs/10-benchmarks.md`.
- Reran synthetic 115-file eval on current release binary: 62/62 positives detected, miss 0%, 69 predicted pairs (62 TP, 7 FP), precision 89.86%, FPR 0.1078%, plan errors 0, wall 1.164 s; unchanged per-kind results.
- Documented real-media held-out evaluation status and required cohorts/governance/confidence intervals in `docs/09-eval.md`; no real-media precision claim made. Date/video evidence remains synthetic plus 11k real-archive date extraction from earlier run.
- Roadmap updated: 1M placeholder gate met; representative media/video decode/signature/semantic scale and real-media held-out eval remain open. 121 default tests, semantic/MSRV checks, generated docs check pass.

## 2026-12-26 — Platform safety matrix and release parity

- Expanded `move_safety.rs` with black-box tests: two-process destination race with one winner and no temp leak; same-size/same-mtime source mutation caught as `source_changed`; copy fallback verifies copied hash before source unlink; forced corrupt copy keeps source/removes partial; undo refuses occupied source and preserves both files; offline root reports typed `source_missing` error with retry/hint while scanning other roots.
- Added debug failpoint `copy_corrupt_tmp` in mover copy path to exercise hash verification failure before source unlink.
- Release matrix now packages Linux arm64 (`ubuntu-24.04-arm`) alongside Linux x86_64, macOS arm64, and Windows x86_64.
- Docs updated (`README`, `02`, `03`, `roadmap`, `WORKLOG`); 121 default tests (91 core + 30 CLI) pass, plus semantic and MSRV checks.

## 2026-12-26 — Completions, man pages, and tested quickstarts

- Split pure clap CLI definitions into `crates/sift-cli/src/cli.rs`; main binary and docs generator share the same `Cli` definition.
- Added `crates/sift-cli/examples/gen_cli_docs.rs` and `scripts/gen_cli_docs.sh`: generates bash/zsh/fish/PowerShell completions and clap-mangen man pages into `docs/generated/`, with `--check` drift mode.
- Committed generated artifacts (`docs/generated/`); CI runs the drift check on Linux; release archives include `completions/` and `man/`; `install.sh` installs them under `<prefix>/share/`.
- Added `clap_complete`/`clap_mangen` dev-dependencies (locked compatible with Rust 1.89).
- Added integration tests: documented quickstart with custom dirs (scan → plan → review → clean dry-run → apply → undo → dates apply → audit → undo), `--help`/docs command alignment, generated artifact checks.
- Docs updated (`README`, `00`, `07`, `08` historical note, `09`, `10` model name, `roadmap`, `WORKLOG`). 115 default tests (91 core + 24 CLI) pass.

## 2026-12-26 — JSON envelope v1, exit contract, schemas, and golden tests

- Envelope v1 fields: `schema_version`, `cli_version`, `command`, `operation_id`, `ok`, `partial`, `errors`, `warnings`, `data`.
- Fatal JSON errors emit one envelope on stdout with `ok:false`, `partial:false`, `data:null`, and one `fatal` error; usage/parse errors exit 2 and emit JSON when `--json` was requested.
- Exit codes: 0 success, 1 fatal operation error, 2 usage/invalid input, 3 per-item report errors (`partial:true`), 4 conflict/stale refusal (`conflict`/`source_changed`), 130 cancelled. Report commands set exit 3 when `report.errors` is non-empty.
- Added `--no-input` global flag; never prompts and never authorizes mutation.
- Added per-command JSON Schemas under `docs/schemas/v1/` (19 commands + shared envelope) and golden fixtures under `crates/sift-cli/tests/golden/`.
- Added `crates/sift-cli/tests/contract.rs`: schema validation, golden output comparisons, single-JSON stdout purity with `--progress always`, fatal/partial/usage exit tests, `--no-input` dry-run test, representative schemas.
- Docs updated (`README`, `07`, `roadmap`); 113 default tests (91 core + 22 CLI), semantic feature tests, MSRV tests pass.

## 2026-12-26 — Typed error codes and remediation metadata

- Removed `ErrorCode::classify()` and `service::classify_error`; no public code is derived from message text.
- Added `ErrorCode::from_io` (`ErrorKind` mapping), `coded()`/`CodedError` for typed anyhow errors, and `error_code()` to extract codes through anyhow chains.
- Unified per-item errors on `ErrorRecord { code, path, stage, error, retryable, hint }`; module aliases (`ScanError`, `ApplyError`, `CleanError`, `OrganizeError`, `UndoError`, `TimelineError`, `PlanError`, `ClusterError`, `EmbedError`, `ClassifyError`, `MoveError`) share the type.
- Assigned typed codes at all report sites: scan walk/metadata/hash, mover/apply source/conflict/hash/disk-full, clean/trash verify, undo restore/modify/remove, organize, timeline, dedup signatures, semantic embed/classify/cluster, plus typed cancellation and catalog-busy errors.
- CLI passes report errors directly into the JSON envelope; no reclassification step.
- Tests: codes independent of message text, IO `ErrorKind` mapping, anyhow-chain extraction; 91 core + 12 CLI default tests plus semantic feature tests pass.

## 2026-12-26 — Plan identity, digest freshness, and review binding

- Dedup plan schema v2: `schema_version=2`, `policy_version=1`, `algorithm_version=1`, sorted `roots`, `thresholds`, per-file content `hash` (`FileRef`), and BLAKE3 `digest`.
- `Plan::seal` stamps metadata, recomputes deterministic counts, and hashes all plan fields excluding digest.
- `dedup apply` and `clean` validate plan schema/policy/algorithm/thresholds, digest, roots, group policy consistency, and catalog file hashes/size/mtime before mutation; edited, wrong-root, mismatched, or stale plans fail closed.
- Review decisions schema v3: `plan_digest` required, old v1/v2 rejected, decision validation checks group kind/keeper/copies against current plan and digest.
- `sift review` writes decisions bound to the chosen plan's digest; replanning invalidates prior decisions.
- Tests: plan metadata/digest mismatches, edited plan, stale catalog, changed roots, decisions digest mismatch/old schema, and apply/clean refusal.

## 2026-12-26 — Exact-only action policy and Windows CI fixes

- `dedup plan` marks every non-exact kind (`creation`, `resized`, `similar`, `video`) `review_only=true`; only `exact` groups are auto-actionable.
- `dedup apply` and `clean` enforce the policy in core by group kind: non-exact copies require per-copy approval in `manifests/review.decisions.json`; hand-edited/stale `review_only=false` cannot bypass review.
- Review decisions validation now checks group kind, keeper, and copies. Clean without decisions allows exact only; schema v2 decisions remain the allowlist for all groups.
- Tests cover each non-exact kind for both apply and clean, plus exact-only auto-action helper.
- Fixed Windows CI test failures: staging-path assertion uses path semantics instead of `/` substring; close catalog before temp-dir cleanup in clean decisions test.
- At that point CI kept only the macOS x86_64 runner; macOS arm64 CI was restored later on 2026-12-26 after the path fix.

## 2026-12-26 — Baseline, MSRV, and support matrix

- Baseline verified: `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings`, `cargo test --locked` (83 core + 12 CLI tests), and release build pass on stable.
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
