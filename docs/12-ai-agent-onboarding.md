# AI Agent Onboarding

This guide lets an AI agent run, inspect, and automate sift without guessing.

## Purpose and Scope

sift is a local command-line tool for large mixed photo and video archives. Its primary workflow groups files into flexible date buckets for manual sorting in small review batches. Deduplication and optional local vision grouping support that workflow.

| sift does | sift does not |
|---|---|
| Index local media and capture dates. | Upload media. |
| Group by year, month, or week of month. | Identify people or faces. |
| Preview moves and apply them on request. | Sort files without explicit authorization. |
| Plan, review, and trash duplicate copies. | Permanently erase files itself. |
| Journal moves and restore them with undo. | Require a vision model for date sorting. |
| Group or classify media with an optional local vision model. | Run the vision model in the default build. |

The user decides what to keep. sift supplies fast buckets, safe moves, duplicate evidence, and optional semantic aids.

## Core Commands

Use global flags before the command:

```text
sift [--out DIR] [--root DIR] [--state-dir DIR] [--data-dir DIR] [--config-dir DIR]
     [--cache-dir DIR] [--catalog FILE] [--json] [--no-input] [--jobs N]
     [--model-dir DIR] [--progress auto|always|never] [--color auto|always|never]
     <command> ...
```

| Flag | Behavior |
|---|---|
| `--out DIR` | Sets an explicit external media output root. When omitted, sift sorts in place under `<root>/Sift/`. Environment: `SIFT_OUT`. |
| `--root DIR` | Selects one library root when the catalog has multiple roots. Required for in-place dates/dedup selection when multiple roots exist. |
| `--state-dir DIR` | Sets the catalog, manifest, journal, review, and doctor directory. Canonical flag. Environment: `SIFT_STATE_DIR`. |
| `--data-dir DIR` | Compatibility alias for `--state-dir`. Environment: `SIFT_DATA_DIR`. Different values for both flags fail with invalid input. |
| `--config-dir DIR` | Sets the config directory for `taxonomy.toml`. Environment: `SIFT_CONFIG_DIR`. |
| `--cache-dir DIR` | Sets the frame, index, and model cache directory. Environment: `SIFT_CACHE_DIR`. |
| `--json` | Prints one versioned JSON envelope on stdout. Logs and progress go to stderr. |
| `--no-input` | Disables prompts and stdin reads. It never authorizes a mutation. |
| `--progress never` | Disables progress output. Use this in scripts. |
| `--color never` | Disables color in human output. JSON output has no color. |

Core commands:

| Command | Input | Output and behavior |
|---|---|---|
| `sift scan <roots...>` | Source directories. | Reads media metadata, capture dates, and content hashes. Writes the catalog and scan report. Does not move media. Skips owned managed trees. |
| `sift status` | Current catalog. | Shows catalog counts and `libraries[]` with root IDs and managed paths. Read-only. |
| `sift sort <root> [--granularity year\|month\|week] [--layout flat\|preserve] [--apply]` | One library root. | Primary workflow: scan, exact dedup plan, and date sort preview. `--apply` moves files into `<root>/Sift/Dates/`. |
| `sift dates [--root DIR] [--granularity year\|month\|week] [--layout flat\|preserve] [--plan FILE] [--apply]` | Indexed files from the selected root. | Previews date groups by default and writes digest-bound `dates.plan.json`. Week is the default. `--plan FILE --apply` refuses stale plans. Re-sorts managed date files when granularity/layout changes. |
| `sift run <roots...> [--granularity year\|month\|week] [--layout flat\|preserve] [--apply]` | Source directories. | Compatible alias for `sort`. In-place accepts one root; external `--out` accepts several. Dry-run unless `--apply`. |
| `sift dedup plan [--kinds exact,creation,resized,similar,video,all]` | Indexed files from the catalog. | Writes a digest-bound duplicate plan. Default is `exact` only. |
| `sift review list [--plan FILE]` | Duplicate plan and current decisions. | Shows groups, keepers, copies, decisions, and match details. |
| `sift review keep <GROUP_ID...> [--plan FILE]` | Group IDs. | Marks each selected group's copy paths as `keep` in all groups. |
| `sift review remove <GROUP_ID...> [--plan FILE]` | Group IDs. | Marks each selected group's copy paths as `remove` in all groups. |
| `sift dedup apply [--plan FILE] [--apply]` | Duplicate plan and decisions. | Previews staged copies by default. `--apply` copies or links copies into `Duplicates/Staged/`. |
| `sift clean [--plan FILE] [--apply]` | Duplicate plan and decisions. | Previews cleanup by default. `--apply` moves approved copies to the OS trash. |
| `sift undo [--op ID] [--dry-run]` | Journal history. | Restores all undoable operations by default. `--op` limits the undo to one operation. `--dry-run` only previews. |
| `sift audit [--format csv\|html] [--file FILE]` | Journal and manifests. | Writes an audit report. Default format is `html`. |
| `sift doctor` | Local paths, tools, models, and catalog. | Checks setup and writes a redacted support bundle under `<state-dir>/doctor/`. |

Optional vision commands require the `semantic` Cargo feature:

| Command | Output and behavior |
|---|---|
| `sift models fetch [--model ID]` | Downloads model files to the local model directory. This is the only command that downloads files. |
| `sift embed [--model ID] [--limit N] [--batch-size N]` | Builds or reuses local embeddings for indexed media. |
| `sift cluster [--model ID] [--threshold 0.80] [--k 10]` | Builds visual clusters from local embeddings. |
| `sift taxonomy init [--file FILE] [--force]` | Creates taxonomy.toml in the config directory by default. |
| `sift classify [--taxonomy FILE] [--model ID]` | Classifies media with the local vision model and config taxonomy. A missing taxonomy returns a `sift taxonomy init` hint. |
| `sift organize [--taxonomy FILE] [--model ID] [--apply]` | Previews category copies by default. `--apply` copies accepted categories into `Tags/<category>/`. |

`sift sort` and `sift run` do not use the vision model. Date sorting and exact duplicate planning work in the default build.

## Directory Layout and Date Buckets

Each library root contains one reserved managed tree:

```text
<root>/
  Sift/
    Dates/YYYY/<file>
    Dates/YYYY-MM/<file>
    Dates/YYYY-MM/week-N/<file>
    Dates/Undated/<file>
    Duplicates/Staged/<plan-hash>/<source-folder>/<relative-path>
    Tags/<category>/<source-folder>/<relative-path>
    Tags/Unknown/<source-folder>/<relative-path>
    Groups/<group-id>/<source-folder>/<relative-path>
```

With explicit `--out DIR`, the same `Dates/`, `Duplicates/`, `Tags/`, and `Groups/` tree lives directly under `DIR`. Owned `<root>/Sift/` trees are excluded from scans. An existing unowned `<root>/Sift/` is a conflict (`exit 4`); rename it or pass `--out`.

Date bucket rules:

| Granularity | Folder | Example |
|---|---|---|
| Year | `Dates/YYYY/` | `Dates/2024/` |
| Month | `Dates/YYYY-MM/` | `Dates/2024-01/` |
| Week | `Dates/YYYY-MM/week-N/` | `Dates/2024-01/week-2/` |
| Unknown date | `Dates/Undated/` | `Dates/Undated/` |

Week is the default granularity. Week buckets use month-local weeks. Week numbers reset each month:

- Days 1 to 7 are `week-1`.
- Days 8 to 14 are `week-2`.
- Days 15 to 21 are `week-3`.
- Days 22 to 28 are `week-4`.
- Days 29 to 31 are `week-5`.

Month and week folders come from the capture date. Capture date sources include EXIF metadata, video metadata, and validated filename dates. Files without a usable date go to `Dates/Undated/`.

`--layout flat` is the default. It places each file directly in the date folder. `--layout preserve` keeps `<source-folder>/<relative-path>` below the date folder. Flat basename collisions get a deterministic `-<8-char-source-hash>` suffix. Identical existing content is skipped. Different existing content is never overwritten.

Storage is split by purpose:

- `<root>/Sift/` or `--out` contains media only.
- `--state-dir` (or alias `--data-dir`) contains `catalog.sqlite`, manifests including `dates.plan.json`, journal history, review decisions, lock state, and doctor output.
- `--config-dir` contains user-edited `taxonomy.toml`.
- `--cache-dir` contains frames, indexes, and models.
- No command writes config, state, or cache files into media roots or cwd.

## Safety Rules

- Planning commands do not change media. `sort`, `run`, `dates`, `dedup apply`, and `clean` are dry-run unless you pass `--apply`.
- `scan` changes the catalog, not media. `review keep` and `review remove` change decision files, not media.
- Mutating commands need explicit operator approval. Mutating commands include any command with `--apply`, `review keep`, `review remove`, and `undo` without `--dry-run`.
- `--no-input` never authorizes mutation. It only disables prompts.
- `dates` preview writes a digest-bound `dates.plan.json`. Apply the reviewed plan with `dates --plan FILE --apply`; stale or edited plans fail with `source_changed` exit `4` before mutation.
- An existing `<root>/Sift/` not owned by sift fails with `conflict` exit `4`. Never merge into it. Rename it or pass `--out`.
- In-place operations with multiple catalog roots require `--root DIR`. Never guess a root; inspect `status` `libraries[]` or pass `--root`.
- sift revalidates file content before moves and restores. It never overwrites an existing destination.
- Every move writes a journal intent first. `sift undo` restores only files whose content still matches the journal, including chained sort then re-bucket moves.
- Stale, edited, or mismatched plans and decisions fail with exit code `4`. Do not force them. Rerun `sift dates`, `sift dedup plan`, or regenerate review decisions.
- `sift clean --apply` moves approved copies to the platform trash. Keepers stay in place. Emptying the trash is outside sift.
- `sift undo` without `--op` restores all journaled history. Preview it with `sift undo --dry-run`. Use `--op ID` for one operation.
- `sift doctor` writes redacted diagnostics and reports config/state paths, out mode, and root managed dirs. Review the bundle before sharing it. A legacy state dir produces a migration hint.

Duplicate handling policy:

| Copy kind | State | Result |
|---|---|---|
| `exact` | `undecided` | Removable, even when the path also appears in a non-exact group. |
| `creation`, `resized`, `similar`, `video` | `undecided` | Kept. |
| Any | `keep` | Protected. |
| Any | `remove` | Removable unless another group protects the path as a keeper or `keep`. |

A keeper path in any group is protected. The latest `review keep` or `review remove` applies to every occurrence of the selected copy paths across all groups. If a decision file contains conflicting states for one path, `keep` wins.

Review decisions bind to the plan digest. Replanning requires new decisions. Stale, old, or corrupt decision files block `clean`, `dedup apply`, `dates`, and `organize`. `review keep` and `review remove` back up an invalid decision file, warn, and start from the current plan.

## Automation Instructions

Use `--json` and `--progress never` in scripts. Read stdout as one JSON envelope. Read stderr for diagnostics. Inspect every `errors[]`, `warnings[]`, and report counter before the next step.

1. Run `sift --json doctor`. Confirm paths, out mode, tool checks, managed dirs, and warnings.
2. Run `sift --json scan <roots...>`. Inspect `ok`, `partial`, counts, and `errors[]`.
3. Run `sift --json dates` (or `sift --json sort ROOT`). Inspect `plan_digest`, `plan_manifest`, buckets, and errors. This does not move media. Pass `--root DIR` when multiple libraries exist.
4. Request operator approval. Then run `sift --json dates --plan FILE --apply`. Treat exit `4` as stale or conflict; re-preview instead of forcing.
5. Run `sift --json status` to verify catalog state and library paths. Run `sift --json undo --dry-run` before any undo. Use `sift --json undo --op ID` for a targeted rollback.
6. For duplicate cleanup, run `sift --json dedup plan`. Inspect groups with `sift --json review list`. Set decisions only on operator instruction. Preview with `sift --json clean`. Apply with `sift --json clean --apply` only after approval.
7. For vision grouping, use a semantic build. Run `sift --json models fetch` only with network permission. `taxonomy init` writes to `--config-dir`; `classify`/`organize` resolve it by default. Treat all semantic output as experimental support for manual sorting.

Exit codes:

| Code | Meaning |
|---:|---|
| 0 | Success. |
| 1 | Fatal operation error. |
| 2 | Usage or invalid input. |
| 3 | Command completed with per-item errors. |
| 4 | Conflict, or stale or edited plan or decision file. |
| 130 | Cancelled. |

For JSON fields and schemas, read `docs/07-cli-and-config.md` and `docs/schemas/v1/`. For command syntax, run `sift <command> --help`.
