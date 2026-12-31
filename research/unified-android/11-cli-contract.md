# CLI Contract

Status: Draft. The plan command set and library selection changes are **Proposed** for 1.0. The legacy reset decision (2026-12-31) is **Accepted**.

## Goals

- Keep the CLI useful without the Android app.
- Make plans inspectable, editable, and applicable by id.
- Keep machine output stable and typed.
- Keep explicit authorization for every mutation.
- Keep compatible command verbs where they map to one library without a legacy state bridge.

## Global model

### Library selection

A command that reads or changes a library needs one library root.

- Global flag: `--library DIR` or environment `SIFT_LIBRARY`.
- `sift sort <ROOT>` accepts the root as its positional argument and uses it as the library.
- If both a positional root and `--library` are present, they must resolve to the same path. Otherwise return `invalid_input`.
- `--root DIR` is accepted only as a short-lived alias for `--library DIR` when it names one library. It does not select from an old multi-root catalog.
- A command that accepts roots (`scan`) takes one library root. Passing multiple roots returns `invalid_input` with guidance to run one library at a time.
- A library must be opened by one command at a time. A writer lock conflict returns `catalog_busy` with exit code 1.

### Reset of old state

The owner accepted a clean reset on 2026-12-31. There is no legacy state bridge and no workspace migration.

| 0.3.1 flag or command | 1.0 behavior |
|---|---|
| `--state-dir DIR`, `--data-dir DIR` | Removed. Return `invalid_input` with guidance to create a new library with `library init` or open `--library`. Do not read or modify old state files. |
| `--out DIR` | Removed. Library output is always below the library root's `Sift/` tree. Do not create an external workspace. |
| `--catalog FILE` | Removed. The derived cache path is internal. |
| Multi-root `scan <roots...>` | Rejected with `invalid_input`. One library per command. |
| `sift library migrate` | Not provided. Do not add a legacy importer. |
| Legacy `dates.plan.json` | Not read, not rewritten, and not applied. It remains an untouched historical file. |

Old `sift` processes and state directories are not a fallback for 1.0. A user who wants old undo history must finish it with the old version before replacing the state. New 1.0 state starts clean. Do not touch user media during this reset.

A release note must state this breaking change. It must also state that existing media is scanned normally into the new library and that old state/plans are not imported.

### Global flags

```text
sift [--library DIR] [--cache-dir DIR]
     [--json] [--no-input] [--jobs N] [--model-dir DIR]
     [--time-zone IANA_ZONE]
     [--progress auto|always|never] [--color auto|always|never]
     <command> [args]
```

- `--json`: one JSON envelope on stdout. Progress and human logs go to stderr.
- `--no-input`: never read stdin. It never authorizes a mutation.
- `--time-zone`: the zone used by a new date plan. It does not change `library.json`.
- `--cache-dir` and `--model-dir` select disposable cache paths. They are not library state.
- Library level settings are stored in `library.json`. Device preferences are not in a library.
- The name `--model-dir` is a CLI model cache path. Android imports its own model files and does not have a downloader.

## Command summary

### Library and status

```text
sift library init <DIR> [--name NAME] [--time-zone ZONE]
sift library info [--library DIR]
sift library set-time-zone <ZONE> [--library DIR]
sift library validate [--library DIR]
sift status
sift doctor [--model ID]
sift audit [--format html|csv] [--file FILE]
```

`sift library init` creates `Sift/.sift/` only. It does not scan media, move files, or create `Sift/Dates`. If `Sift/` exists without state, it returns `conflict`. The first plan may initialize a library after the same ownership check if `library init` was not required. The recommended flow uses `library init`.

### Scan

```text
sift scan [--library DIR] [--all-files]
```

- The default scan reads supported media.
- `--all-files` adds regular files for the all-file modes.
- A scan writes only derived catalog data and updates the library revision if files changed. It does not move media.
- A path with an invalid UTF-8 name returns a per-item `invalid_input` error and is not moved.

### Date sort shortcut

```text
sift sort [ROOT]
  [--granularity year|month|week|smart-days]
  [--layout flat|preserve]
  [--day-name DATE=NAME]...
  [--apply]
```

- Without `--apply`: create, seal, and store a sort plan. Print the plan id, digest, summary, and next command. Do not move files.
- With `--apply`: create the plan, seal it, and apply that exact plan. Print the plan id. This explicit flag is the authorization.
- Default: `granularity=week`, `layout=flat`.
- `--granularity smart-days` creates a Busy days plan. The word in JSON options is `smart_days`.
- `--layout preserve` applies only to calendar schemes in 1.0. It returns `invalid_input` for `smart-days`.
- `--day-name 2026-12-11="Office party"` sets a Busy days name. Repeating the flag is allowed. An unknown or non-busy day is reported as an error or ignored with a warning; choose one rule and test it. Proposed: unknown date is `invalid_input`; a valid date that is not busy gets a warning and no name.
- `sift run` is a compatibility alias for one-library `sort`. Passing several roots is rejected with `invalid_input`; there is no multi-root workspace mode.

### Dates compatibility command

```text
sift dates
  [--granularity year|month|week|smart-days]
  [--layout flat|preserve]
  [--day-name DATE=NAME]...
  [--plan PLAN_ID_OR_FILE]
  [--apply]
```

- `sift dates` with no `--plan` behaves like `sift sort` without `--apply`.
- `sift dates --plan ID --apply` applies the stored sealed plan. It does not recompute the plan from the catalog. This is a required change from 0.3.1, where `--plan` supplied only a digest to check against a recomputed plan.
- `sift dates --plan ID` displays the stored plan.
- Only new plan files under `Sift/.sift/plans/` are accepted. A legacy `dates.plan.json` file returns `invalid_input` and is never rewritten. The old file remains read-only on disk.
- Unknown `--plan` returns `not_found`.

### General sort plans

```text
sift plan create --mode MODE [MODE OPTIONS] [--library DIR]
sift plan list [--state current|historical] [--library DIR]
sift plan show PLAN_ID_OR_FILE [--json]
sift plan items PLAN_ID [--group GROUP_ID] [--status STATUS] [--cursor TOKEN]
sift plan edit PLAN_ID [EDIT OPTIONS]
sift plan apply PLAN_ID_OR_FILE [--json]
sift plan discard PLAN_ID
```

Modes:

| `--mode` | Options |
|---|---|
| `date` | `--granularity`, `--layout`, repeatable `--day-name` |
| `events` | `--gap-hours`, `--min-files` |
| `location` | None in 1.0 |
| `camera` | None |
| `type` | None |
| `extension` | None |
| `any-files-date` | `--date-source modified\|created`, `--granularity`, `--layout`, `--day-name` |
| `clean` | `--dedup-plan PLAN_ID`; uses current review decisions |
| `materialize-groups` | `--model ID`, cluster selection |
| `materialize-tags` | `--taxonomy FILE`, `--model ID`, tag selection |

`sift plan create` never moves files. It prints the plan id and summary. Plan ids are stored in the library. `plan show` and `plan items` can also read an exported plan file from another path, but apply requires the plan's library id to match.

Plan edit options:

```text
--exclude ITEM_ID...
--include ITEM_ID...
--rename-group GROUP_ID "New name"
--merge-groups GROUP_ID... --name "New name"
--skip-group GROUP_ID...
--unskip-group GROUP_ID...
--split-group GROUP_ID              # Events only: split largest gap
--day-name DATE "Name"
--clear-day-name DATE
```

- Each edit validates the result and reseals the plan. A bad edit leaves the old plan unchanged.
- `sift plan edit` never changes media.
- `sift plan discard` marks the plan discarded. It does not delete audit artifacts.
- A plan is one-shot for apply. A second apply returns `conflict` or the recorded operation if the same key is supplied. Choose one and test it. Proposed: a second apply returns `conflict` with the original operation id.

### One by one

```text
sift one-by-one [--library DIR] [--include-sorted] --target NAME=PATH [--target NAME=PATH]...
```

- Interactive terminal only. Refuses with `--no-input` or a non-terminal stdin.
- Without `--include-sorted`, the queue excludes managed sort trees. With the flag, it includes managed sort media but still excludes protected paths.
- Commands: `next`, `back`, `target NAME`, `not-needed`, `undo`, `done`, `quit`.
- Each target command moves one file and writes a journal entry. A session is one operation.
- Does not belong in scripts. Use a sort plan for automation.

### Duplicates and cleanup

```text
sift dedup plan [--kinds exact,creation,resized,similar,video,all] [--library DIR]
sift dedup list [--dedup-plan PLAN_ID] [--library DIR]
sift review list [--dedup-plan PLAN_ID] [--library DIR]
sift review keep GROUP_ID... [--dedup-plan PLAN_ID] [--library DIR]
sift review remove GROUP_ID... [--dedup-plan PLAN_ID] [--library DIR]
sift plan create --mode clean [--dedup-plan PLAN_ID]
sift clean [--dedup-plan PLAN_ID] [--apply] [--library DIR]
sift dedup apply [--dedup-plan PLAN_ID] [--apply]   # CLI staging command
```

- `sift dedup plan` creates a sealed dedup plan in the library and prints its id. It does not stage or delete files.
- Review commands update the decisions file for the selected dedup plan and increment the revision.
- `sift clean` without `--apply` creates and shows a clean plan. With `--apply`, it creates a clean plan and applies it.
- The Android app uses the engine's clean-plan flow, not `dedup apply` staging.
- The word `clean` always means portable trash in 1.0 library mode. Old 0.3.1 OS-trash records are not imported or read. Desktop platform trash is not a legacy bridge; if kept as an optional new CLI feature, it must use the new portable operation record and plan rules.

### Undo and redo

```text
sift undo [--op OP_ID] [--dry-run] [--library DIR]
sift redo [--op OP_ID] [--dry-run] [--library DIR]
```

- `sift undo` without `--op` and without `--dry-run` reverses undoable operations newest first, as 0.3.1 does.
- `sift undo --op OP_ID` targets one operation. It refuses with `conflict` when a newer operation depends on it. The error lists blocking operation ids.
- `sift undo --dry-run` creates an undo plan and prints its id, summary, conflicts, and next apply command. It does not change media.
- Apply a reviewed undo plan with `sift plan apply <UNDO_PLAN_ID>`.
- `sift redo` reverses an undo operation under the same rules.
- `sift undo --op ID --apply` is not added. Use `--dry-run` and `plan apply`, or use `sift undo --op ID` for the direct action.
- An operation that is partly undone stays undoable. A retry handles remaining items.

### Semantic commands

The CLI keeps these explicit model operations:

```text
sift models fetch [--model ID] [--model-dir DIR]
sift embed [--model ID] [--limit N] [--batch-size N]
sift taxonomy init [--file FILE] [--force]
sift classify [--taxonomy FILE] [--model ID]
sift groups list [--model ID] [--threshold FLOAT] [--k N]
sift tags list [--taxonomy FILE] [--model ID]
sift materialize groups --model ID [--selection ID...] [--apply]
sift materialize tags --taxonomy FILE --model ID [--tag NAME...] [--apply]
```

- `models fetch` is the only CLI operation that uses the network. It is explicit, prints the MobileCLIP2 license name and attribution notice before download, and never bundles model files in sift releases. It does not change the Android no-`INTERNET` rule.
- MobileCLIP2-S2 is the default model. S0 is optional only and requires an explicit model id. There is no automatic downgrade.
- `groups list` and `tags list` are read-only virtual views. They do not create files.
- Materialization uses the same sort-plan machinery. Without `--apply`, it creates a plan. With `--apply`, it creates and applies the materialization plan.
- Existing `cluster` and `organize` commands can remain as explicit CLI commands during 1.0. They stage/copy files as in 0.3.1. New work should use the materialization plan flow. They are not used by Android.
- MobileCLIP2 weights and ONNX derivatives have research-only license terms. The release gate is unpassed; see [09-mobileclip2.md](09-mobileclip2.md).

## Plan file format

The plan file is stored in `Sift/.sift/plans/<plan-id>.json`. It is valid JSON and has a published schema. The fields in [05-safety-contract.md](05-safety-contract.md) are the base. A plan file includes a `schema_version` and a `kind`.

- Fields with paths for in-library items use library-relative paths.
- The plan does not include file bytes or secrets.
- `plan_manifest` paths in JSON reports point to library-relative paths or absolute operator paths? Proposed: JSON reports give both `plan_id` and `plan_path` as the operator sees it; portable records use relative paths. The command output may show an absolute path for convenience. Tests cover both.
- Item ordering is stable: source path, then destination, then hash.
- The digest is lowercase hexadecimal BLAKE3. Prefix optional. Choose `blake3:` prefix for new plan fields.
- The new sort plan schema is separate from the old `dates.plan.json` schema. Do not reuse its schema version number or path. The old file has no new-plan compatibility role and is not applied by 1.0.

## JSON output

Use the existing envelope schema v1 for CLI commands:

```json
{
  "schema_version": 1,
  "cli_version": "1.0.0",
  "command": "plan create",
  "operation_id": "op-...",
  "ok": true,
  "partial": false,
  "errors": [],
  "warnings": [],
  "data": {}
}
```

Requirements:

- **CLI-01:** One JSON envelope per invocation on stdout. Human text stays on stderr in JSON mode.
- **CLI-02:** Additive fields are allowed within schema v1. Breaking field removal or type change needs a new schema version.
- **CLI-03:** New commands have a JSON Schema file and a golden fixture.
- **CLI-04:** Plan summaries include `plan_id`, `kind`, `mode`, `digest`, `base_revision`, counts, warnings, and library id.
- **CLI-05:** Plan items are not serialized in an unbounded list on default JSON. `plan show` is bounded or paged. `plan items` pages.
- **CLI-06:** An apply result includes `operation_id`, `applied`, `moved`, `copied`, `skipped`, `failed`, and per-item error summaries. Full details are in the operation record and can be paged.
- **CLI-07:** `--json` never emits ANSI colour. Progress never writes to stdout.
- **CLI-08:** Invalid or stale plans return exit code 4 with `source_changed` or `conflict`. Item errors return 3 with `partial: true`.
- **CLI-09:** Error codes are stable identifiers. Android and the CLI map codes, not message text.
- **CLI-10:** A plan apply with `--no-input` still requires the explicit `plan apply` command or `--apply` flag.

## Exit codes

Keep the 0.3.1 codes:

| Code | Meaning |
|---:|---|
| 0 | Success |
| 1 | Fatal error |
| 2 | Usage or invalid input |
| 3 | Partial completion with item errors |
| 4 | Conflict or stale plan/decision |
| 130 | Cancelled |

Add no new code unless a current code cannot express the condition. For example, storage permission uses `permission` with code 1.

## Human output

- Summaries use counts and folder names.
- Plans show warnings first.
- `plan create` prints the next command:

```text
Plan p-01J... created (214 moves into 32 folders).
Review: sift plan show p-01J... --library ~/Pictures
Apply:  sift plan apply p-01J... --library ~/Pictures
```

- Do not print a generic `Go`, `Done`, or `Success` line if the result is partial.
- `plan apply` prints the operation id and whether Undo is available.
- `undo --dry-run` prints the undo plan id and conflicts.

## Agent workflow

The agent contract must require these steps:

1. `sift --json doctor` or `library info` to find the library, state version, lock state, and storage health.
2. `sift --json scan` to update the catalog. Inspect `ok`, `partial`, and `errors`.
3. `sift --json plan create --mode date ...` to get a plan id and summary.
4. `sift --json plan show PLAN_ID` and `plan items PLAN_ID` to read the plan pages.
5. Only after explicit operator authorization, `sift --json plan apply PLAN_ID`.
6. On exit 4, do not retry the same plan. Report the stale or conflict cause.
7. For cleanup: `dedup plan`, `review list`, `review keep|remove`, `plan create --mode clean`, then apply.
8. For undo: `sift --json undo --op OP --dry-run`, inspect conflicts, then `plan apply UNDO_PLAN_ID`.
9. Always use `--no-input` in automation. Never parse human messages for logic. Treat `--no-input` as a safety flag, not as permission to mutate.

The agent must not apply a plan it created without operator authorization. A plan id in a log is not permission.

## 0.3.1 command mapping

| 0.3.1 command | 1.0 path |
|---|---|
| `sift dates --apply` | Creates a new library plan and applies it |
| `sift dates --plan FILE --apply` | Rejected if the file is a legacy `dates.plan.json`. Use a new plan id under `.sift/plans/`. |
| `sift sort <root> --apply` | Same command in a new one-root library |
| `sift run <roots...> --apply` | Accepted for one root only; several roots are rejected |
| `sift clean --apply` | Creates a clean plan and applies it to portable trash |
| `sift dedup apply --apply` | CLI staging command; not the primary Android flow |
| `sift undo --op ID` | Same verb with dependency check and redo support; old state not loaded |
| `sift audit` | Same verb, reads the new portable journal |
| `--state-dir`, `--out`, `--catalog` | Removed in 1.0; old state and files are not read or changed |

## Command tests

- Plan id command from CLI and Android produce the same digest for the same fixture library.
- `plan create` writes no media files and does not change the library revision.
- `plan edit` changes the digest and does not move files.
- `plan apply` with a stale revision returns exit 4 and does not move a file.
- `plan apply` with an edited plan file and wrong digest returns exit 4.
- `plan apply` twice returns conflict and does not duplicate moves.
- `sift dates --plan FILE --apply` does not recompute destinations.
- `--state-dir`, `--out`, and multiple roots return invalid input and do not create or modify files.
- A legacy `dates.plan.json` is rejected and remains byte-for-byte unchanged.
- A JSON schema golden test covers each new command.
- `--json` output is valid with one object even on a fatal error.
- A command with `--no-input` never waits for stdin.
