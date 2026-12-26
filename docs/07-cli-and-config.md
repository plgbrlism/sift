# CLI, JSON Output, and Configuration

## Global flags

```text
sift [--out DIR] [--data-dir DIR] [--cache-dir DIR] [--catalog FILE]
     [--json] [--jobs N] [--model-dir DIR] [--progress auto|always|never] <command> ...
```

- `--out`: media output root. Default platform Pictures `Sift`. Env `SIFT_OUT`.
- `--data-dir`: catalog, manifests, journal, doctor state. Default platform data dir `sift`. Env `SIFT_DATA_DIR`.
- `--cache-dir`: frames, indexes, models. Default platform cache dir `sift`. Env `SIFT_CACHE_DIR`.
- `--catalog`: catalog SQLite path. Default `<data-dir>/catalog.sqlite`.
- `--json`: machine-readable JSON on stdout; logs/progress on stderr.
- `--jobs`: worker threads. Default logical CPUs.
- `--model-dir`: local model directory. Default `<cache-dir>/models`. Env `SIFT_MODEL_DIR`.
- `--progress`: progress on stderr. `auto` default; `never` disables progress/file.

No interactive prompts. Dry-run is default for plan commands. Ctrl+C cancels long work; rerun resumes.

## Commands

```text
sift scan <roots...>
sift run <roots...> [--apply]
sift dates [--granularity month|year|week] [--apply]
sift dedup plan [--kinds exact,creation,resized,similar,video,all]
sift dedup apply [--plan FILE]
sift review list [--plan FILE]
sift review keep <GROUP_ID...> [--plan FILE]
sift review remove <GROUP_ID...> [--plan FILE]
sift clean [--plan FILE] [--apply]
sift undo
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

`dedup plan` defaults to `exact` only. `--kinds all` enables exact, creation, resized, similar, video. Only `exact` groups auto-stage/trash; `creation`, `resized`, `similar`, and `video` are review-only until `review remove` approves each copy before `dedup apply` or `clean --apply`.

## Output layout

```text
<Sift>/
  Dates/YYYY-MM/<source-folder>/<relative-path>
  Dates/YYYY-Www/<source-folder>/<relative-path>
  Dates/Undated/<source-folder>/<relative-path>
  Duplicates/Staged/<plan-hash>/<source-folder>/<relative-path>
  Tags/<tag>/<source-folder>/<relative-path>
  Tags/Unknown/<source-folder>/<relative-path>
  Groups/<group-id>/<source-folder>/<relative-path>
```

Legacy `_staging`, `_quarantine`, `sorted`, `_review` paths stay readable for undo/reconcile.

## Behavior contract

- Plan/classify commands never modify media.
- Moves and copies revalidate hashes, never overwrite, and are journaled.
- OS trash cleanup (`clean --apply`) uses the platform trash and can be undone after hash checks.
- `--out` may sit inside a scan root; scan excludes the output tree.
- One writer at a time via `<data-dir>/.sift.lock`; `status` is read-only.
- Startup reconcile settles crash-left intents and repairs `journal.jsonl`.
- `review keep/remove` writes `<data-dir>/manifests/review.decisions.json` (schema v2). Stale decisions fail validation against the current plan.
- Every command exits non-zero on fatal errors; JSON reports partial errors.

## JSON envelope

```json
{
  "command": "dedup plan",
  "version": 1,
  "ok": true,
  "errors": [{"code": "conflict", "path": "...", "stage": "...", "error": "..."}],
  "data": {}
}
```

Stable error codes: `invalid_input`, `not_found`, `conflict`, `source_changed`, `source_missing`, `disk_full`, `permission`, `catalog_busy`, `cancelled`, `io`, `internal`.

## Manifests

Under `<data-dir>/manifests/`: `scan.json`, `dates.json`, `dedup.plan.json`, `dedup.apply.json`, `clean.json`, `embed.json`, `cluster.json`, `classify.json`, `organize.json`, `audit.csv|html`, `run.json`, `review.decisions.json`, `journal.jsonl`. All writes are atomic. Journal rows carry `op_id`, content hash, status, and trash metadata.

## Taxonomy

`taxonomy.toml` version 1 with `[[categories]]`. Each category needs `name` plus `prompts` or `examples`; optional `output`, `threshold`, `margin`, `prompt_weight`, `description`. Unknown keys rejected. Unknown category outputs go to `Tags/Unknown/`.

Unmatched media is classified `unknown`. Models download only via explicit `sift models fetch`.

## Resolution order

1. CLI flags
2. Environment: `SIFT_OUT`, `SIFT_DATA_DIR`, `SIFT_CACHE_DIR`, `SIFT_MODEL_DIR`
3. Platform defaults: `Pictures/Sift`, platform data dir, platform cache dir
