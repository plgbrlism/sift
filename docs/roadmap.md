# Sift CLI-First Roadmap

Status: 2026-12-28. This is the implementation roadmap for a local-first CLI.
The primary workflow is fast date-bucket sorting for manual review. Deduplication
and optional local vision grouping support that workflow. Current product scope
lives in `01-scope.md` and `12-ai-agent-onboarding.md`. Workspace members are
`sift-core` and `sift-cli`; the default CLI build is offline and model-free.

## 1. Executive Assessment

**Goal:** make photo/video library maintenance safe and straightforward for
people, shell scripts, and AI agents: inspect media, plan changes, understand
why each decision was made, explicitly approve a plan, then verify or undo it.
Sift is not a cloud photo service, autonomous deletion agent, or proven semantic
search product.

**Strong foundation:** Rust core behind a CLI; SQLite catalog; BLAKE3 content
identity; incremental/resumable work; dry-run-first planning; no-overwrite,
hash-checked, journaled moves; recovery and undo; `--json`; stderr progress;
typed error codes; offline/model-free default; cross-platform CLI CI; safety
tests and benchmark/evaluation harnesses.

**Not established yet:** general real-world near-duplicate accuracy;
representative real-media decode/signature/video scale and memory evidence;
native packaged runtime confidence on every promised OS; quiet mode/deprecation
timeline and broader per-command data golden coverage. These are open release
gates, not marketing claims.

| Area | Readiness | Evidence and limits |
|---|---|---|
| Privacy | Strong | Default workflow local/model-free; model download is explicit and semantic is opt-in; doctor support bundle is bounded and path-redacted by default |
| Mutation safety | Strong design, needs wider fault evidence | Hash checks, no-replace moves, durable journal, recovery, undo; filesystem/process-death matrix incomplete |
| CLI automation | Strong contract | Envelope v1 + per-command schemas, typed errors with retryable/hint, exit mapping 0/1/2/3/4/130, stdout purity/golden tests, `--no-input`; quiet mode/deprecation timeline follow-ups |
| Exact matching | High confidence for equal bytes | Full BLAKE3 hash defines exact identity; expand adversarial source-mutation tests |
| Heuristic matching | Experimental | 115-file synthetic set: `similar` has 7 false-positive pairs, 85.11% precision; creation/resized/video positives are 10/10, 10/10, 2/2 synthetic pairs |
| Dates | Useful, not fully characterized | EXIF/video/filename source tracking; timezone and conflict behavior need real-corpus evaluation |
| Scale | Measured 1M placeholder baseline | 10k/100k/1M placeholder scan and exact plan measured; 1M scan 113.734s/876.3MB RSS/411.1MB state, exact plan 4.116s/682.7MB; placeholder files do not measure decode/signatures/video |
| Platforms | Cross-platform CLI foundation | CI green: Linux x86_64/arm64, macOS x86_64/arm64, Windows x86_64 default CLI; MSRV Rust 1.89; semantic tests on Linux/Windows; release archives Linux x86_64/arm64, macOS arm64, Windows x86_64; runtime install/filesystem coverage need work |
| Agent UX | Good foundation | Versioned JSON schemas, exit codes, plan digest/freshness, decisions schema v4 three-state policy with keeper protection, typed errors, explicit apply authorization, `--no-input`; broader usability validation open |
| Product focus | CLI-aligned | Workspace is `sift-core` + `sift-cli`; default build is offline/model-free; keep docs and releases aligned |

## 2. Industry Position and CLI Expectations

Sift is best positioned as a **local-first media library maintenance CLI**. It
should meet mature CLI expectations:

- composable commands with useful exit codes and clean pipeline streams;
- stable flags, environment/default precedence, paths, schemas, errors, and
  compatibility/deprecation policy;
- discoverable help, examples, completion, man pages, installation instructions,
  and actionable failures;
- automation that never hangs on prompts, with explicit destructive authority;
- explainable plans, operation IDs, durable audit, conflict refusal, recovery,
  and undo;
- behavior and claims validated on each promised OS with reproducible data.

Sift already exceeds prototype quality in local safety/resumability. It is **not
yet industry-proven for heuristic accuracy, million-file scale, or release
quality**. Do not claim “zero false positives” based on small fixtures, “1M
supported” based on projections, or OS support based on compilation alone. These
are product criteria, not claims of formal compliance with a CLI standard.

**Agent-friendly does not mean apply-by-default.** Agents can inspect status,
create plans, parse evidence and request approval. Keep `--apply` explicit.
Noninteractive mode must fail closed if authorization is absent; `--no-input`
must never authorize mutation.

## 3. Product Invariants

1. Default operation is local/offline and model-free.
2. Scan, plan, status, audit and eval do not mutate user media.
3. Every mutation requires explicit apply authorization and an identifiable plan.
4. Never overwrite a destination or silently replace a source.
5. Revalidate content/source identity immediately before mutation; refuse stale,
   changed, missing, inaccessible or ambiguous inputs.
6. Journal intent before mutation; reconcile interruptions; retain operation-linked
   history and hash-checked undo.
7. Full-hash equality proves byte identity. Similarity, filenames, dates,
   metadata and embeddings identify candidates, not identity.
8. Partial success remains explicit in human and JSON output.
9. Semantic/model functionality stays opt-in and outside the default CLI build.
10. Every product promise has measurable acceptance criteria and evidence.

## 4. Actual Baseline and Open Gaps

### Implemented

- `sift-core` service API and thin `sift-cli`; SQLite catalog and BLAKE3 hashes.
- Incremental scanning, EXIF/video/filename date extraction, image signatures,
  duplicate plans, optional semantic cache/index.
- Exact, `creation`, `resized`, `similar`, and sampled `video` candidate kinds.
  Image signature uses orientation-aware decode, dHash, 64x64 luma, banded
  candidate lookup, aspect/dimension checks, and MAD thresholds.
- Dry-run plans, explicit `--apply`, hash revalidation, no-replace moves, journal,
  startup reconcile, JSONL repair, undo, and explicit OS-trash clean operation.
- `--json`, stderr progress, atomic manifests, cancellation, doctor/audit/eval,
  error codes, and default feature set without semantic inference.
- Linux x86_64/arm64, macOS x86_64/arm64, and Windows x86_64 default CLI CI
  with black-box move-safety tests; MSRV Rust 1.89 job; release archives for
  Linux x86_64/arm64, macOS arm64, and Windows x86_64.
- Exact-only automatic staging/trash: `dedup plan` marks all non-exact kinds
  (`creation`, `resized`, `similar`, `video`) review-only; apply/clean enforce
  per-copy approval by kind in core.
- Plan identity/freshness: schema/policy/algorithm versions, roots, thresholds,
  per-file hashes, and BLAKE3 digest; apply/clean refuse edited/stale/wrong-root
  plans; review decisions are schema v4 bound to the plan digest with shared three-state `ActionPolicy` for clean/apply/dates.
- Typed errors with `code`, `path`, `stage`, `error`, `retryable`, and `hint`
  originate at failure sites; IO maps by `ErrorKind`, no English substring
  classification. CLI emits report errors directly.
- JSON envelope v1 with `schema_version`, `cli_version`, `command`,
  `operation_id`, `ok`, `partial`, `errors`, `warnings`, and `data`; per-command
  schemas in `docs/schemas/v1/`; fatal JSON errors; golden fixtures; documented
  exit codes 0/1/2/3/4/130; stdout-purity tests; `--no-input` never authorizes
  mutation.
- Discoverability: bash/zsh/fish/PowerShell completions and clap-mangen man pages
  in `docs/generated/` (CI drift check, release archives, install.sh); quickstart
  integration test with custom state/cache dirs; docs aligned with `--help`.
- Move-safety matrix expanded: destination race single winner, same-size/mtime
  source mutation catch, copy-fallback hash verification before source unlink,
  occupied-source undo refusal, offline-root typed error, plus existing crash
  barrier/recovery tests. Release matrix packages Linux x86_64/arm64, macOS
  arm64, and Windows x86_64.
- Measured 1M placeholder benchmark completed: 1,000,000-file scan 113.734 s
  wall / 320.392 s CPU / 876.3 MB peak RSS / 411.1 MB state on ext4; exact plan
  4.116 s / 682.7 MB RSS; raw rows in `docs/benchmarks-results.json`; synthetic
  115-file eval rerun unchanged (62/62 detected, 7 similar review FPs).
- Doctor/support bundle: reports semantic feature, lock path/held state, and
  output free/total disk bytes; bundle is bounded and path-redacted by default
  (`report.json`, `summary.txt`, journal-tail with redacted paths, progress),
  excludes media bytes/credentials/env values/taxonomy examples; disclosed in
  `docs/07-cli-and-config.md` and the bug-report template.

### Verification ledger (2026-12-26)

| Scope | Commits | Local/gate evidence | Remote CI |
|---|---|---|---|
| 0 Baseline/MSRV | `567b0d3` | fmt/clippy/tests; MSRV 1.89 passed | green on current `f4b70d8` run `51925063836` |
| 1 Exact-only policy / per-copy approval | `b7f04b5` | policy tests for apply/clean | green run `51918070419` |
| 2 Plan digest / decisions schema v3 | `913405a` | stale/edited plan + digest tests | green run `51918641980` |
| 3 Typed errors + retryable/hint | `86bdb76` | error code/message-independence tests | green current run |
| 4 Envelope v1 / exit codes / schemas / golden | `4c57a39` | contract + golden + exit/partial tests; exposed latent output-tree path bug via exit `3` | initially red Windows/macOS; fixed in `6266737` / `f4b70d8`; green current run |
| 5 Completions/man pages/quickstart | `20dfb15` | drift check + quickstart tests + package/install | green current run |
| 6 Move-safety matrix / release matrix | `175dfa1` | 20 move-safety tests; race/mutation/copy/undo/offline cases | green current run (Windows/macOS path regression fixed) |
| 7 1M benchmark / eval rerun | `c0ee9e3` | 1M scan 113.734s / 876.3MB; exact plan 4.116s; synthetic eval unchanged | N/A (evidence) |
| 8 Doctor diagnostics / redacted bundle | `7ac87e0` + current fixes | disk/lock/feature fields, redaction/no-media test, real-archive date-sort run 10,136 files 0 errors | green current run |

**Resolved CI defect:** raw `--out` paths vs canonical catalog roots caused
`locate()` prefix failures and output-tree reprocessing on macOS (`/var` vs
`/private/var`) and Windows (`RUNNER~1` vs long path). Fixed by canonicalizing
output destinations (`Engine`, dates/apply/organize/cluster), resolving source
paths in `locate()`, skipping output-tree entries in dates/dedup/organize/cluster,
and using canonical paths in regression tests. Run `51925063836` is green for
Linux x86_64/arm64, macOS x86_64/arm64, Windows x86_64, and MSRV.

**Current open findings:** real-media held-out labeled evaluation and confidence
intervals (synthetic fixture and unlabeled real date-sort validation only);
representative real-media decode/signature/video/semantic scale benchmarks;
packaged runtime/install verification on every promised OS; quiet mode and a
formal deprecation timeline.

### Product-readiness gaps

- **Build boundary (resolved):** workspace members are `sift-core` and
  `sift-cli`. Default builds keep semantic/model dependencies behind the
  `semantic` feature.
- **Docs alignment (resolved):** README and CLI docs describe the CLI product,
  tested MSRV (Rust 1.89), and supported targets; historical worklog and batch
  notes remain history, not current promises.
- **Heuristic approval policy (resolved 2026-12-26):** `dedup plan` defaults to
  `exact`; all non-exact kinds (`creation`, `resized`, `similar`, `video`) are
  review-only by default. Review decisions schema v4 stores per-copy
  `keep`/`remove`/`undecided`; one `ActionPolicy` drives clean, dedup apply, and
  dates; exact+undecided removes, non-exact+undecided keeps, keep wins across
  groups, and keeper paths in any group are protected. Old decision versions are
  rejected with regeneration guidance. Tests cover apply/clean/dates and
  overlapping-group keeper protection.
- **Accuracy evidence:** `docs/09-eval.md` has the 115-file synthetic regression
  fixture (rerun unchanged 2026-12-26: 62/62 detected, 7 `similar` review FPs).
  Good for regressions, inadequate for real-media precision/recall; held-out
  real-media cohorts with provenance and confidence intervals remain open.
- **Scale evidence (placeholder 1M resolved 2026-12-26):** 1M tiny-placeholder
  scan/exact-plan measured and published. Placeholder files test traversal,
  catalog, hashing, and exact grouping only; representative image decode/
  signature, video, semantic memory, and cross-filesystem benchmarks remain open.
- **Error stability (resolved 2026-12-26):** `ErrorCode::classify()` is removed.
  Codes originate as typed errors at operation sites, IO uses `ErrorKind` mapping,
  anyhow chains carry typed codes, and report errors expose `retryable`/`hint`.
- **Review approval bugs (resolved 2026-12-26):** one shared three-state policy
  replaces separate `copy_allowed` rules; an unreviewed exact copy is removable
  after reviewing another group, `review keep` blocks exact-copy apply, keepers
  in overlapping groups are protected, latest keep/remove updates all
  occurrences, stale decisions recover via backup on review update and warn on
  review list, and shared exact copies follow the exact default. Remaining
  follow-ups are fixed: `dedup apply --apply` dry-run by default, targeted
  `undo --op`/`--dry-run`, review-list resolution/distance display, similar
  keeper ordering, and safe rescan pruning limited to complete online roots
  with journal history kept.
- **Machine contract (partially resolved 2026-12-26):** envelope v1 fields,
  per-command schemas, fatal JSON errors, exit mapping (0/1/2/3/4/130),
  compatibility rules, golden fixtures, stdout-purity tests, and `--no-input`
  are in place. Remaining: quiet mode and broader per-command data golden
  coverage.
- **Plan freshness (resolved 2026-12-26):** plans are schema v2 with policy v1,
  algorithm v2, roots, thresholds, per-file hashes, and a BLAKE3 digest. Apply
  and clean validate versions, digest, roots, catalog identity, and policy;
  review decisions are schema v4 bound to the plan digest. Edited, mismatched,
  or stale plans fail closed and require replanning/review.
- **Scan memory:** 1M placeholder scan measured 876.3 MB peak RSS (catalog
  411.1 MB); scan still collects entries before catalog work. Representative
  media memory and any stream/chunk change remain open until measured.
- **Release parity:** Linux arm64 now has a release archive; macOS arm64 CI now
  runs alongside Intel; semantic tests still skip macOS; native install/upgrade
  and filesystem behavior are not uniformly demonstrated on every OS.

## 5. P0 — Align the Product Around the CLI

### Build, dependency, and scope boundary (resolved 2026-12-26)

1. Baseline passes: `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings`, `cargo test --locked` (156 tests: 107 core + 49 CLI), and release build.
2. Workspace members are `sift-core` and `sift-cli`; default features exclude `semantic`, ONNX, model hub, and GPU dependencies.
3. `cargo tree -p sift-cli` verified: default CLI includes only CLI/core default dependencies.
4. README, scope, architecture, constraints, CLI docs, CI, and release docs agree on CLI-only scope, tested MSRV (Rust 1.89), supported targets, and prebuilt archive coverage; worklog and batch notes stay historical.
5. Tested MSRV: Rust 1.89.0 passes `cargo test --locked` and release build locally; CI runs an MSRV job. Source builds need Rust 1.89+; prebuilt binaries need no Rust toolchain.

**Gate met:** default CLI builds/tests without model runtime dependencies; docs and artifacts describe the same CLI product and proven targets.

### Stable JSON, exit, and automation contract

Publish a versioned contract for:

- Envelope fields: schema version, command, CLI version, `ok`, operation ID,
  `data`, errors, warnings and partial-result state; specify required/null fields.
- A JSON Schema for each command; stable ordering where meaningful; exactly one
  JSON document on stdout per `--json` invocation; never progress/human prose on
  stdout in JSON mode.
- Stable structured error fields: code, stage, safe path/reference, retryability,
  remediation hint, human message. Human prose may change without changing code.
- Exit code mapping for success, report with item errors, usage error, conflict,
  cancellation and internal failure. Document and test every case.
- Stderr/progress behavior: TTY auto, `--progress never`, quiet mode, and no
  accidental path/credential leakage.
- Compatibility policy: additive fields, breaking schema version, deprecation
  period, golden fixtures for supported versions.
- Cancellation/partial result semantics: committed, pending, failed and skipped
  items are distinct; cancellation never claims rollback if work committed.

Document and test the safe agent workflow: `doctor`/`status` → `scan` → dry-run
plan → inspect structured evidence/errors → obtain caller authorization → apply
the reviewed plan identity → verify status/history → undo only if needed. Define
`--no-input` and TTY behavior so CI cannot hang, but no-input never authorizes
apply. Consider `capabilities` only with a stable schema. A plan digest should
bind plan bytes, roots, config, schema and matching policy; modified/stale plans
must fail safely.

**Gate:** every command has schema/golden, stdout-purity, exit-code,
invalid-input and help-example tests. An agent can parse results without
scraping human text.

### Discoverability and ergonomics (resolved 2026-12-26)

- Composable verbs: `scan`, `status`, `dedup plan/apply`, `review`, `dates`,
  `clean`, `undo`, `audit`, `doctor`, `eval`; semantic commands stay optional.
- Quickstarts for dry-run, exact staging, date apply, JSON inspection, audit,
  undo, and custom state/cache dirs run in `tests/contract.rs` against temporary
  fixtures; CI also runs Unix/PowerShell smoke flows on Linux/macOS/Windows.
- Bash/zsh/fish/PowerShell completions and man pages generated from clap into
  `docs/generated/`; CI checks drift (`scripts/gen_cli_docs.sh --check`), release
  archives include `completions/` and `man/`, and `install.sh` installs them.
- Global flags, env/default precedence, output-in-root exclusion, and JSON/exit
  contract documented in `07-cli-and-config.md`. Remaining polish: explicit
  shell-quoting and long-path/Unicode examples.
- Human summaries stay concise; per-file detail is in manifests/JSON.

**Gate met:** docs match `--help`; completions/man pages are generated and
shipped; documented quickstarts pass in tests.

## 6. P0 — Accuracy and Safe Duplicate Policy

### Match tiers and action policy

| Kind | Evidence | Initial action target |
|---|---|---|
| `exact` | Full BLAKE3 equality | Only candidate for automatic reversible staging, after checks |
| `creation` | Filename/export naming relationship; different bytes | Review-only until real-world gate |
| `resized` | Visual signature across dimensions/resampling | Review-only until real-world gate |
| `similar` | Perceptual proximity | Review-only; never auto-clean |
| `video` | Sampled frame/time similarity | Review-only until video-specific held-out gate |

This is the **target policy**, not current behavior. Implement it in code, plan
serialization, CLI output, apply validation and tests before describing it as
shipped. Policy/version changes invalidate prior plans. Even byte-identical files
may have different user intent; never permanently delete. Show paths, sizes,
hashes, match reason and staging destination. `--apply` remains explicit.

### Evaluation program

Keep the synthetic 115-file set as a deterministic regression fixture. Add
versioned, provenance-tracked evaluation:

- Positive cohorts: exact, metadata-only, rotation/mirror, resize, crop,
  recompression, screenshot, burst, RAW/JPEG, live-photo sidecar, edited export,
  HEIC/JPEG; video re-encode, trims, rotation and variable frame rate.
- Hard negatives: same scene/burst, adjacent video frames, same subject, same
  basename/different bytes, date-only matches, similar colors, altered meme text,
  blank/degenerate images, unrelated files with similar names.
- Data governance: no private libraries in Git/CI; use consented/licensed data;
  record dataset/version, file hashes, labels, source, rights, cohort counts and
  evaluator. Keep held-out release set separate from threshold tuning.
- Per-kind metrics: precision, recall, false-positive rate, missed pairs, group
  purity/completeness, candidate review volume, unreadable/unsupported coverage,
  error types, denominator and confidence interval. Bootstrap by source/group,
  not correlated pair alone.
- Separate suggestion/review/automatic operating curves; do not mix review-only
  recall into automatic-action precision.
- Record algorithm/decoder version, signature params, thresholds and model /
  preprocessing. Publish representative error analysis without leaking private
  media. Threshold changes require held-out run, plan version, changelog, rollback.

Gates:

- Exact apply checks full-hash equality and rehashes immediately before mutation;
  test bytes changed while size/mtime appear unchanged.
- Heuristics cannot auto-stage under the initial safe policy.
- Promotion requires a predeclared real-world precision lower confidence bound,
  recall target, acceptable candidate volume, held-out test, error review and
  explicit policy approval. High precision alone is not sufficient.
- If a kind fails, keep it review-only or disable it; never tune only to improve
  recall while ignoring false positives.

### Date correctness

Preserve raw candidate, normalized date, source field, parser/version,
timezone/offset, confidence and conflict. Test EXIF `DateTimeOriginal`,
`OffsetTimeOriginal`, other EXIF fields, MP4/MOV creation/track time and validated
filename patterns. Include DST/offsets, date-only values, epoch seconds/ms,
invalid dates, conflicts, camera oddities and Unicode paths. Do not infer from
mtime/current date/folder by default. Explain `undated`/ambiguity in JSON. Clock
correction is user-selected, never silent.

**Gate:** source-specific real-corpus accuracy report; all ambiguous/invalid
cases are deterministic, explained and covered by tests.

### Video and decoder failures

Sampled frames are candidate evidence, not video identity. Test codec/duration
strata, VFR, edits/trims, color shifts, rotation, black frames, corrupt files,
ffmpeg versions and missing ffmpeg. Record sample times/tool version/hash/errors.
“Not evaluated” must not become “not duplicate.” Keep ffmpeg optional for
image-only CLI use; make `doctor` dependency diagnostics precise.

## 7. P1 — Performance and Scale

### What existing numbers mean

`docs/benchmarks-results.json` reports measured 10k/100k/1M tiny placeholder
files. At 100k, release scan is 7.125s / 97.7MB RSS and exact plan is
0.285s / 72.6MB. At 1M (2026-12-26), scan is 113.734s / 876.3MB RSS / 411.1MB
state and exact plan is 4.116s / 682.7MB RSS. This is useful for
traversal/catalog/hash/exact-plan scaling only. It does not measure realistic
decoding, perceptual signatures, embeddings, or video; those benchmarks remain
open and must not be inferred from placeholder throughput.

### Benchmark contract and matrix

Each result records commit/version, Rust/target/features, OS, CPU/RAM, storage and
filesystem, free space, dataset hash/provenance, type/codec/resolution/size mix,
cache state, run count/median/spread, exit/errors, wall+CPU time, files/s, MB/s,
peak RSS, allocated bytes, catalog/WAL size, cache reuse and resume counts.
Separate warm/cold cache where controllable.

Run: 10k/100k/1M placeholder traversal/hash/exact plans; valid representative
image decode/signature; video by codec/resolution/duration with and without
ffmpeg; mixed real archive; cold scan/unchanged rescan/changed subset/resume;
apply/undo with before-after hashes; low-memory 4GB and typical 8-16GB profiles;
and supported OS/filesystem variants.

Work order: finish reliable 1M harness with disk preflight, progress and safe
cleanup; profile walk/metadata/hash/decode/signature/SQL/fsync/serialization;
measure `Vec<Entry>` memory and stream/chunk only if needed; tune `--jobs` by
storage type; preserve crash tests when batching durability work; publish raw JSON
and environment with releases.

**Gate:** measured (not projected) 1M run, representative media results, tested
resource ceiling, scaling slope and reproducible harness. Do not promise fixed
runtime across hardware.

## 8. P1 — Cross-Platform CLI Quality

Supported default CLI targets: Linux x86_64/arm64, macOS arm64 (Apple Silicon),
Windows x86_64. Intel macOS is not promised. Compilation alone is not support.

Per promised OS test: install/upgrade/uninstall/PATH/signature; spaces/Unicode/
long paths/symlinks/reparse/case collisions; no-replace rename and cross-volume
copy/hash/fsync/unlink; exFAT/FAT32 when available, external/network/offline roots;
read-only/permission denied/locked file/disk full; ctrl-c and process death during
scan/apply/undo; restart/reconcile; timestamp precision; lock contention and
read-only status; missing/present ffmpeg and HEIF dependency diagnosis.

CI/release: Linux x64+arm64 format/clippy/test/functional; macOS arm64
runtime/package; Windows x64 functional workflow and signed artifact; prebuilt
archives for Linux x86_64/arm64, macOS arm64, Windows x86_64. Test semantic
feature separately from default CLI and don't claim ONNX
platforms without runtime artifacts. Document minimum OS, architecture,
libc/runtime and tools. Publish checksums, signing/provenance, SBOM, release notes
and rollback/update path.

Extend `crates/sift-cli/tests/move_safety.rs`: destination race has one winner;
same-size/mtime source mutation is caught; cross-volume destination verifies
before unlink; crash at each journal boundary recovers truthfully; no partial
success-shaped temp; symlink/output exclusions consistent; inode reuse cannot
reuse wrong cache; permission/offline errors typed; undo refuses edited output or
occupied source. Document weaker durability where filesystem cannot guarantee it.

## 9. P1 — Errors, Resume, Support, and Security

- Create typed error codes at failure sites; stop inferring public codes from
  English strings. Add retryability/remediation: reconnect, rescan, replan, free
  disk, grant permission, resolve conflict, or do not retry.
- Each operation has ID, phases, progress unit/total semantics, cancel state,
  committed/pending/failed/skipped counts and history link. Cancellation checks
  before destructive steps; partial work remains partial, never claimed rolled
  back. Resume reports cached/reused/skipped/failed work and never auto-applies.
- `doctor` reports OS/tool/build/catalog/free-disk/lock/dependency/root state.
  Support bundles are bounded, local, reviewable, path-redacted by default, and
  exclude media, credentials, environment values and private taxonomy examples.
- Threat model untrusted decoders, symlinks/path traversal, malicious names,
  edited plans, config/taxonomy inputs, model downloads and TOCTOU. Validate
  imported plans for schema, bounds, paths, containment, hashes, freshness and
  action policy.
- Fuzz bounded parsers and plan/path validation; test malformed media.
- Run dependency advisory/license checks; maintain SBOM; document model licenses;
  verify trusted model artifact hashes; no telemetry/upload by default.

## 10. P2 — Algorithm Work Only When Evidence Requires It

Do not add complexity because a paper/library exists. Compare against held-out
data and end-to-end compute cost first.

**Images:** retain BLAKE3 for byte identity. Compare dHash+luma with pHash,
wavelet, block mean, aligned SSIM, or local features for crop/rotation. Track
candidate recall, false-match cost and review volume separately. Embeddings may
rank review candidates, not prove identity; version model/preprocess/quantization.
Cheap metadata/exact filtering first, expensive alignment last. Test crop, mirror,
color-only edit, watermark, text overlay, border, screenshot, burst, RAW/JPEG,
live photo and exports.

**Video:** compare sampling strategies by recall, false positives and CPU cost.
Preserve per-frame/time evidence; a single coincidentally similar frame cannot
merge clips. Distinguish byte-identical, re-encoded, trimmed and similar-scene
clips. Keep review-only until held-out video evidence clears policy.

**Dates/sidecars:** keep source-specific parser fixtures; sidecar pairing is a
separate feature with a specified non-destructive contract before implementation.

## 11. Documentation and Release Adoption

- README: install, one-minute dry-run, JSON example, explicit apply, undo,
  privacy, supported OS and links to full docs.
- `docs/07-cli-and-config.md`: flags, env/default precedence, JSON schemas, exit
  codes, progress, version policy and tested examples.
- `docs/09-eval.md`: data governance, methods, cohorts, results, limitations and
  rerun commands; distinguish synthetic from real evidence.
- `docs/10-benchmarks.md`: measured values and environment; projections labeled;
  open gates clear.
- `docs/03-constraints.md`: safety and filesystem/platform guarantees.
- Changelog/release-note process for schema, matching and behavior changes.
- Provide POSIX and PowerShell examples. Use terms “candidate,” “review-only,”
  “exact byte duplicate,” and “automatic staging” precisely; avoid “AI accurate.”

## 12. Phases and Exit Gates

### A — CLI product boundary (resolved 2026-12-26)

Workspace is limited to `sift-core` and `sift-cli`. README and docs describe the CLI product; baseline and MSRV Rust 1.89 verified; support matrix documented and CI aligned to available runners (Linux x86_64/arm64, macOS x86_64/arm64, Windows x86_64; semantic tests on Linux/Windows; release macOS arm64 archive).
**Gate met:** clean CLI build/test needs no model runtime dependencies; docs and artifacts match CLI-only direction and proven targets.

### B — Agent contract and safe policy

Publish schemas, exit codes, stdout rules and compatibility; fail-closed
noninteractive behavior. Typed errors with retryability/remediation, exact-only
automatic staging, per-copy approval for every non-exact kind, and plan
digest/staleness are enforced in core.
**Gate (met 2026-12-26 for contract scope):** per-command schemas, golden
fixtures, stdout-purity tests, exit-code tests, compatibility policy, and
fail-closed `--no-input` in place; stale/edited plans refused; review decisions
digest-bound; heuristic matches cannot stage/trash without approval; apply
explicit. Quiet mode/deprecation timeline remain follow-ups.

### C — Accuracy evidence

Versioned real-media/hard-negative corpus and held-out split; confidence
intervals, date provenance, video error analysis.
**Gate:** claims separate exact from heuristic; no heuristic promotion from
synthetic-only evidence; promotion has predeclared thresholds and approval.

### D — Cross-platform reliability

Packaged install/upgrade, filesystem/path, cancellation/recovery and support
tests on every promised OS.
**Gate:** packaged scan/plan/apply/undo passes each OS; no overwrite/silent loss;
platform durability limits documented.

### E — Scale/release hardening

1M placeholder benchmark complete 2026-12-26; representative media benchmarks,
resource budgets, signing, provenance, SBOM, notes and rollback/update path open.
**Gate:** 1M placeholder raw results/environment published; representative media
and all-OS runtime gates remain open.

### F — Optional algorithm expansion

Evaluate alternate signatures or model-assisted review ranking, always opt-in.
**Gate:** reproducible held-out improvement, acceptable candidate volume/resource
cost, versioned thresholds and rollback.

## 13. Per-Release Metrics

Publish supported targets/package smoke; core/CLI and safety test status; scan
and exact-plan throughput/RSS; cold scan, unchanged rescan, subset, resume and
recovery; exact invariants/test counts; heuristic precision/recall with
confidence interval, denominators and dataset version; date source/conflict/error
rates; artifact size, dependency/SBOM/provenance; open gates and regressions.
Never publish one “accuracy %” without cohort, labels, threshold, denominator and
whether it means recall, review precision or automatic-action precision.

## 14. Immediate Work Order

1. Audit remaining docs/history after the CLI-only workspace and README change.
2. Preserve exact-only default, per-copy approval for all non-exact kinds, and
   plan digest/version freshness (enforced in core 2026-12-26; plan schema v2,
   review decisions schema v4).
3. JSON schemas, exit mapping, stdout purity, noninteractive behavior (done
   2026-12-26; envelope v1, docs/schemas/v1, exit 0/1/2/3/4/130, golden and
   stdout-purity tests, `--no-input`).
4. Typed operation errors with retryability/remediation metadata (done
   2026-12-26; no message-substring classification).
5. Version evaluation data and add private-data-safe real-media/hard-negative
   evaluation plan with confidence intervals.
6. 1M placeholder benchmark complete 2026-12-26 (scan 113.734s / 876.3MB RSS;
   exact plan 4.116s / 682.7MB; raw JSON published). Valid representative
   photo/video benchmark runs remain open.
7. Default CLI CI is green on Linux x86_64/arm64, macOS x86_64/arm64, Windows
   x86_64, and MSRV (`51925063836`); packaged release runtime installation on
   every OS remains open.
8. Tested quickstarts, completions, man pages, and redacted support-bundle
   disclosure (done 2026-12-26).

## 15. Resolved Design Research: In-place Date Sorting Default

**Status:** Decision implemented 2026-12-28.

Decision: date sorting is in-place per library root by default. Sorted media goes to
`<root>/Sift/Dates/YYYY-MM/week-N/`. Catalog, journal, manifests, decisions, and
cache remain in OS state/config/cache directories. `--out` remains an explicit
external destination with the traditional `Dates/`, `Duplicates/`, `Tags/`, and
`Groups/` tree.

Resolved contract:

- One reserved managed tree per root: `<root>/Sift/` holding `Dates/`,
  `Duplicates/Staged/`, `Tags/`, and `Groups/`. No other root children are
  reserved; a user folder named `Dates/` remains ordinary media input.
- Sift records ownership of each managed dir in the catalog. An existing unowned
  `<root>/Sift/` fails with `conflict` exit `4`; rename it or pass `--out`.
  Legacy sift output under `<root>/Sift/` is accepted when journal history proves
  ownership. Case-insensitive collisions are rejected.
- `sift sort <root>` is the primary command (`run` remains an alias). It scans,
  plans exact duplicates, and previews date buckets. In-place sort accepts one
  root per invocation; multiple roots use separate runs or explicit `--out`.
- `sift dates` selects one root. A single-root catalog infers it; multiple roots
  require `--root DIR`. Dedup planning and dates planning scope to the selected
  root; scans may index multiple roots.
- Owned managed trees are excluded from scans, prune, dates input, and dedup
  candidates while catalog rows and journal history remain.
- Changing `--granularity` or `--layout` previews and applies re-bucketing for
  catalog-known files already under managed `Dates/`. Hash-checked moves are
  journaled; unknown or edited files under managed `Dates/` remain untouched.
  Undo processes chained moves newest-first and restores original paths.
- `dates` preview writes `dates.plan.json` with a BLAKE3 digest binding root,
  output, granularity, layout, managed mode, and planned items. `dates --plan
  FILE --apply` verifies the digest before creating a managed dir or moving files;
  stale plans exit `4`.
- Human previews show bounded bucket labels with counts and sample destinations,
  then the plan manifest and exact apply command.
- Legacy date folders, `_staging`, `_quarantine`, `sorted`, and `_review`
  journals remain readable for undo and reconcile.

## 16. Resolved Design Research: Separate Config and State from Media

**Status:** Decision implemented 2026-12-28.

Four storage classes are enforced:

| Class | Contents | Default location |
|---|---|---|
| Config | User-edited files such as `taxonomy.toml` | OS config dir (`sift/config` layout) |
| State | Catalog, manifests, journal, undo, decisions, progress, lock, doctor | OS state dir |
| Cache | Frames, indexes, models | OS cache dir |
| Media | `Sift/Dates/`, `Sift/Duplicates/Staged/`, `Sift/Tags/`, `Sift/Groups/` | `<root>/Sift/` or explicit `--out` |

Platform defaults follow the roadmap table (Linux XDG config/state/cache; macOS
Application Support `config`/`state` and Caches; Windows APPDATA config and
LOCALAPPDATA state/cache). CLI rules:

- Normal use needs no path flags.
- `sift taxonomy init` writes `<config-dir>/taxonomy.toml`, never cwd or media.
- `classify`/`organize` use the config taxonomy when `--taxonomy` is omitted; a
  missing file returns a `sift taxonomy init` hint.
- `--config-dir`/`SIFT_CONFIG_DIR` and canonical `--state-dir`/`SIFT_STATE_DIR`
  exist. `--data-dir`/`SIFT_DATA_DIR` remain compatibility aliases; differing
  values for both fail closed as invalid input.
- `doctor` reports out mode, state dir, config dir, catalog, and each root's
  managed dir.
- Legacy `<out>/taxonomy.toml` is read with a warning only when no config
  taxonomy exists; it is not moved automatically.
- Existing legacy state under the old data dir remains usable until new state
  exists; `doctor` shows a migration hint. State is never silently moved.
- No command writes config, state, or cache files under media roots or cwd.
- `undo` and startup reconcile accept recorded managed dirs, `<root>/Sift`, and
  the legacy output root.

Exit criteria tests are in `crates/sift-media/tests/contract.rs` (in-place sort,
managed exclusion, re-bucketing, chained undo, unowned tree conflict, multi-root
selection, dates plan staleness, `--state-dir` conflict, taxonomy config dir)
and `tests/move_safety.rs`; docs and agent onboarding are updated.

## 17. Explicitly Out of Scope

- Non-CLI interfaces.
- Cloud APIs, remote LLM, accounts, telemetry or automatic upload.
- Permanent automatic deletion.
- Treating embedding/perceptual/name/date similarity as proof of identity.
- New algorithm/model dependencies without a measured need and maintained eval.
- Claims of 1M scale, zero false positives or all-platform release readiness from
  projections or compile-only CI.
