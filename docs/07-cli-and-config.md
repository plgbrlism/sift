# CLI, JSON Output, and Configuration

Date-bucket sorting is the primary workflow. Duplicate cleanup and optional local vision grouping support it. This file defines the command, output, and automation contract.

## Global flags

```text
sift [--out DIR] [--data-dir DIR] [--cache-dir DIR] [--catalog FILE]
     [--json] [--no-input] [--jobs N] [--model-dir DIR]
     [--progress auto|always|never] [--color auto|always|never] <command> ...
```

- `--out`: media output root. Default platform Pictures `Sift`. Env `SIFT_OUT`.
- `--data-dir`: catalog, manifests, journal, doctor state. Default platform data dir `sift`. Env `SIFT_DATA_DIR`.
- `--cache-dir`: frames, indexes, models. Default platform cache dir `sift`. Env `SIFT_CACHE_DIR`.
- `--catalog`: catalog SQLite path. Default `<data-dir>/catalog.sqlite`.
- `--json`: exactly one JSON envelope document on stdout per invocation; human prose and progress stay off stdout.
- `--no-input`: never prompt or read stdin. This never authorizes mutation; mutating operations still require explicit `--apply` or an explicit mutating subcommand.
- `--jobs`: worker threads. Default logical CPUs.
- `--model-dir`: local model directory. Default `<cache-dir>/models`. Env `SIFT_MODEL_DIR`.
- `--progress`: progress on stderr. `auto` default; `never` disables progress/file.
- `--color`: human output colors on TTY. `auto` default; `always` forces ANSI; `never` disables. `NO_COLOR` and `TERM=dumb` disable `auto`. `--json` never emits ANSI.

No interactive prompts. Dry-run is default for plan commands. Ctrl+C cancels long work; rerun resumes.

## Commands

```text
sift scan <roots...>
sift run <roots...> [--layout flat|preserve] [--apply]
sift dates [--granularity week|month|year] [--layout flat|preserve] [--apply]
sift dedup plan [--kinds exact,creation,resized,similar,video,all]
sift dedup apply [--plan FILE] [--apply]
sift review list [--plan FILE]
sift review keep <GROUP_ID...> [--plan FILE]
sift review remove <GROUP_ID...> [--plan FILE]
sift clean [--plan FILE] [--apply]
sift undo [--op ID] [--dry-run]
sift audit [--format html|csv] [--file FILE]
sift doctor [--model ID]
sift eval --set DIR
sift status
```

Semantic commands with `--features semantic`:

```text
sift models fetch [--model ID]
sift embed [--model ID] [--limit N] [--batch-size N]
sift cluster [--model ID] [--threshold 0.80] [--k 10]
sift taxonomy init [--file FILE] [--force]
sift classify --taxonomy FILE [--model ID]
sift organize --taxonomy FILE [--model ID] [--apply]
```

`dedup plan` defaults to `exact` only. `--kinds all` enables exact, creation, resized, similar, video. Review decisions are per-copy states (`keep`, `remove`, `undecided`) in schema v4:

- `exact` + undecided: removable, even when the path also appears in a non-exact group.
- non-exact (`creation`, `resized`, `similar`, `video`) + undecided: keep.
- a path that is a keeper in any group is protected; explicit `keep` also protects.
- the latest `review keep`/`review remove` applies to every occurrence of selected copy paths across all groups; conflicting states inside one decisions file resolve to `keep`.

The same policy is used by `clean`, `dedup apply`, `dates`, and `organize`.

`review list` also shows keeper and per-copy resolution (`WIDTHxHEIGHT`) and match distance from the keeper: explicit `exact` distance 0, `dhash_bits` and `luma_mad` for `resized`/`similar`, max matched-keyframe metrics for `video`, and `null`/`unknown` when signatures are absent (`creation` has no numeric distance).

Stale, old-version, or corrupt `review.decisions.json`: `review list` warns and shows undecided without changing the file; `review keep`/`review remove` move the old file to `review.decisions.json.bak.<timestamp>`, warn, and start fresh from the current plan. Mutating commands (`clean`, `dedup apply`, `dates`, `organize`) refuse and point to that recovery command.

`manifests/dedup.plan.json` is schema version 2 with policy version 1, algorithm version 2 (keeper ordering: resolution/size/mtime/path for similar), scan roots, match thresholds, per-file hashes, and a BLAKE3 `digest`. `dedup apply` and `clean` refuse edited, stale, wrong-root, or mismatched plans; regenerate with `sift dedup plan`.

## Completions and man pages

`scripts/gen_cli_docs.sh` regenerates shell completions and man pages from the same clap definition used by `sift --help`:

```text
docs/generated/completions/sift.bash
docs/generated/completions/sift.zsh
docs/generated/completions/sift.fish
docs/generated/completions/sift.ps1
docs/generated/man/sift.1
docs/generated/man/sift-<command>.1
```

Use `./scripts/gen_cli_docs.sh --check` to verify files match the CLI; CI runs this on Linux. Release archives contain `completions/` and `man/`; `install.sh` installs them under `<prefix>/share/`. `install.sh --features semantic` forwards Cargo features and rejects unknown arguments. Completions are generated for the default CLI build; semantic commands exist only with `--features semantic`.

## Tested examples

`crates/sift-media/tests/contract.rs` runs the documented quickstart against temporary roots with custom `--out`, `--data-dir`, and `--cache-dir`: scan, exact dedup plan, review list, clean dry-run, dedup apply, undo, date sort apply, audit CSV, and undo. It also runs the CI/cleanup paths in `tests/move_safety.rs`. Use `--progress never` in scripts and `--json` for one envelope on stdout.

## Output layout

```text
<Sift>/
  Dates/YYYY-MM/<file>
  Dates/YYYY-MM/week-N/<file>
  Dates/YYYY/<file>
  Dates/Undated/<file>
  Duplicates/Staged/<plan-hash>/<source-folder>/<relative-path>
  Tags/<tag>/<source-folder>/<relative-path>
  Tags/Unknown/<source-folder>/<relative-path>
  Groups/<group-id>/<source-folder>/<relative-path>
```

`dates` and `run` default to week granularity and `--layout flat`: basename directly under the date folder. `--layout preserve` keeps `<source-folder>/<relative-path>` below the date folder. Week folders nest as `YYYY-MM/week-N` with week numbers reset each month: days 1-7 are `week-1`, 8-14 `week-2`, 15-21 `week-3`, 22-28 `week-4`, and 29-31 `week-5`. Flat basename collisions use a deterministic `-<8-char-source-hash>` suffix before the extension; identical existing content is skipped, and existing different content is never overwritten. Legacy date folders remain readable for undo; rerun `undo` then `dates --apply` to adopt the new layout.

Legacy `_staging`, `_quarantine`, `sorted`, `_review` paths stay readable for undo/reconcile.

## Behavior contract

- Plan/classify commands never modify media.
- `scan` prunes catalog rows for missing files only under roots that completed successfully. Offline roots, unreadable folders, and cancelled scans skip pruning; journal history is retained. `scan.json` reports `pruned`.
- Moves and copies revalidate hashes, never overwrite, and are journaled.
- OS trash cleanup (`clean --apply`) uses the platform trash and can be undone after hash checks.
- `--out` may sit inside a scan root; scan excludes the output tree.
- One writer at a time via `<data-dir>/.sift.lock`; `status` is read-only.
- Startup reconcile settles crash-left intents and repairs `journal.jsonl`.
- `undo` defaults to reverting all undoable journal history. `--op <ID>` limits to one operation id; `--dry-run` previews planned restores/removals and writes nothing. Operation ids appear in the `op_id` column of `sift audit --format csv` (and `journal.jsonl`). Unknown ids fail with `not_found` and the audit hint. `undo` report includes `applied`, `planned_restore`, `planned_remove`, `restored`, `removed`, `skipped`, `errors`, `elapsed_ms`.
- `review keep/remove` writes `<data-dir>/manifests/review.decisions.json` (schema v4) with `plan_digest` and per-copy `states`. `review list` includes `keeper_resolution`, and per copy `resolution` plus `match_distance { kind, dhash_bits, luma_mad }`. Stale decisions, changed plan digests, changed kinds/keepers/copies, invalid state paths, and old decision schema versions (v3 and earlier) fail validation with clear regeneration guidance; rerun `sift review` after replanning.
- `dedup apply` and `clean` are dry-run unless `--apply`. They validate plan versions, thresholds, digest, roots, and catalog hashes before any mutation and refuse stale or edited plans. `dedup.apply.json` includes `applied`.
- Human output uses headers, aligned fields, status labels (`ok`, `dry-run`, `warning`, `error`), and `next`/`hint` lines; color reinforces text and never carries meaning alone. JSON mode prints one envelope on stdout; fatal errors also produce one JSON envelope with `data: null`, `partial: false`, and a single `fatal` error. Progress and diagnostics go to stderr.
- Noninteractive runs never prompt; `--no-input` is accepted and cannot bypass `--apply`/subcommand authorization.

## JSON envelope

Schema version 1 (`docs/schemas/v1/<command>.schema.json`):

```json
{
  "schema_version": 1,
  "cli_version": "0.2.0",
  "command": "dedup apply",
  "operation_id": "op-1234-...",
  "ok": true,
  "partial": false,
  "errors": [{
    "code": "conflict",
    "path": "...",
    "stage": "...",
    "error": "...",
    "retryable": false,
    "hint": "resolve the destination conflict before retrying"
  }],
  "warnings": [],
  "data": {}
}
```

- Required fields: `schema_version`, `cli_version`, `command`, `operation_id`, `ok`, `partial`, `errors`, `warnings`, `data`. `data` is `null` on fatal JSON errors.
- `ok` is true when `errors` is empty. `partial` is true when a command completed with per-item errors; inspect report counters in `data` for committed/placed/moved/skipped/failed states. Fatal errors have `partial: false` and one `fatal` error.
- Per-command schemas live in `docs/schemas/v1/`; `envelope.schema.json` documents the shared envelope. Golden fixtures live in `crates/sift-media/tests/golden/`.
- Compatibility: additions to `data`, `warnings`, or other object fields are allowed within `schema_version: 1`; breaking envelope/error-field changes require a new schema version. Error codes are stable identifiers; message text may change without changing code.

### Exit codes

| Code | Meaning |
|---:|---|
| 0 | success |
| 1 | fatal operation error (`internal`, `io`, `not_found`, `source_missing`, `disk_full`, `permission`, `catalog_busy`) |
| 2 | usage or invalid input (including clap argument errors) |
| 3 | command completed with per-item errors (`ok: false`, `partial: true`) |
| 4 | conflict or stale/edited plan/decision refusal (`conflict`, `source_changed`) |
| 130 | cancelled |

Stable error codes: `invalid_input`, `not_found`, `conflict`, `source_changed`, `source_missing`, `disk_full`, `permission`, `catalog_busy`, `cancelled`, `io`, `internal`.

Codes are assigned at the failure site; changing error text never changes the code. Each per-item error carries `code`, `path`, `stage`, `error`, `retryable`, and `hint`. `retryable` is true for `disk_full`, `permission`, `catalog_busy`, `cancelled`, `source_missing`, and `io`; hints name the remediation (rescan/replan/review, reconnect, free disk, grant permission, resolve conflict, wait, rerun, or collect `sift doctor`).

## Doctor and support bundle

`sift doctor [--model ID]` reports version/OS/arch, whether the `semantic` feature is built, local out/data/catalog/lock paths and lock-held state, output filesystem free/total bytes, `ffmpeg`/`ffprobe`/`libheif` availability/versions, model install state, configured roots online/offline, catalog counts, present manifests, and warnings.

It writes a bounded local diagnostic bundle under `<data-dir>/doctor/`:

- `report.json` — same fields as the JSON report, path-redacted.
- `summary.txt` — human-readable redacted summary.
- `journal-tail.jsonl` — last 200 journal rows; `src`, `dst`, and `meta` are replaced with `<redacted>`; `op`, `kind`, `status`, `op_id`, and `hash` are retained.
- `progress.json` — active progress state if present, with path substrings redacted.

Support bundles are reviewable before sharing and exclude media bytes/files, credentials, environment-variable values, private taxonomy examples, and model files. Absolute paths are replaced with aliases: `<out>`, `<data>`, `<catalog>`, `<model-dir>`, `<root-N>` (`root-N` IDs). Warnings containing paths are redacted too. CLI stdout/JSON still shows real local paths for the operator; bundle files are redacted by default (`bundle_redacted: true`).

## Agent workflow

Read `12-ai-agent-onboarding.md` for the full operating contract.

1. `sift --json doctor` (or `status`) to inspect tool/model/root/lock/disk state.
2. `sift --json scan <roots...>` to index media; inspect `ok`, `partial`, `errors[]`, and counts.
3. `sift --json dates` to preview week buckets without moving files; inspect buckets and errors.
4. Only after operator authorization, run `sift --json dates --apply`.
5. Verify with `sift --json status`; preview `sift --json undo --dry-run` before any undo. Use `undo --op ID` for a targeted rollback.
6. For cleanup, run `sift --json dedup plan --kinds exact` (or explicit kinds) to write a digest-bound plan; inspect groups/policy/digest.
7. Inspect groups with `sift --json review list`; `sift review remove <GROUP_ID...> --plan FILE` sets copies to `remove` and `sift review keep` sets them to `keep`. Unreviewed exact copies are removable; unreviewed non-exact copies stay. Replanning invalidates the review decisions.
8. Only after caller authorization, run `sift dedup apply --plan FILE --apply --json` or `sift clean --apply --json`. Stale/edited plans or decisions exit `4`; report item errors exit `3` with `ok: false`, `partial: true`.
9. In scripts always pass `--progress never` (or parse only stdout) and `--no-input`; `--no-input` never authorizes mutation and `--apply`/apply subcommands remain explicit.

## Manifests

Under `<data-dir>/manifests/`: `scan.json`, `dates.json`, `dedup.plan.json`, `dedup.apply.json`, `clean.json`, `embed.json`, `cluster.json`, `classify.json`, `organize.json`, `audit.csv|html`, `run.json`, `review.decisions.json`, `journal.jsonl`. All writes are atomic. Journal rows carry `op_id`, content hash, status, and trash metadata.

## Taxonomy

`taxonomy.toml` version 1 with `[[categories]]`. Each category needs `name` plus `prompts` or `examples`; optional `output`, `threshold`, `margin`, `prompt_weight`, `description`. Unknown keys rejected. Unknown category outputs go to `Tags/Unknown/`.

Unmatched media is classified `unknown`. Models download only via explicit `sift models fetch`.

## Resolution order

1. CLI flags
2. Environment: `SIFT_OUT`, `SIFT_DATA_DIR`, `SIFT_CACHE_DIR`, `SIFT_MODEL_DIR`
3. Platform defaults: `Pictures/Sift`, platform data dir, platform cache dir
