# sift

sift is a local, offline CLI tool for photos and videos. It finds duplicate copies, sorts media by capture date, and optionally tags media with a local vision model. It never uploads files.

Dry-run is default. Mutating commands require explicit `--apply` or a subcommand action. Every file change is journaled and reversible.

## Requirements

- Rust 1.89 or newer (MSRV; tested in CI).
- `ffmpeg` and `ffprobe` for video support.
- Optional `libheif` for HEIC, HEIF, and AVIF.
- Supported default CLI targets: Linux x86_64, Linux arm64, macOS (Apple Silicon arm64; default CLI also builds on Intel x86_64), Windows x86_64.
- Prebuilt release archives: Linux x86_64, Linux arm64, macOS arm64, Windows x86_64.
- CI tests Linux x86_64/arm64, macOS x86_64/arm64, and Windows x86_64; the optional `semantic` feature is CI-tested on Linux and Windows only.

## Build

```sh
cargo build --release
./target/release/sift --help
```

Semantic tagging is opt-in:

```sh
cargo build --release --features semantic
```

Install with `./install.sh [--prefix DIR] [--features FEATURES]`; pass `--features semantic` to install the semantic build.

## Completions and man pages

Generated from the clap CLI definition:

```text
docs/generated/completions/sift.bash
docs/generated/completions/sift.zsh
docs/generated/completions/sift.fish
docs/generated/completions/sift.ps1
docs/generated/man/sift*.1
```

Regenerate with `./scripts/gen_cli_docs.sh`; check drift with `./scripts/gen_cli_docs.sh --check`. Release archives include `completions/` and `man/`, and `install.sh` installs them under `share/`.

## Quick start

```sh
# index media
sift scan ~/Pictures/archive

# fast exact duplicates (default: hash only)
sift dedup plan

# smart duplicate pass
sift dedup plan --kinds all

# review non-exact groups and choose decisions
sift review list
sift review remove g-0123456789ab
sift review keep g-abcdef123456

# dry-run then move approved duplicates to OS trash
sift clean
sift clean --apply

# date sort preview then move (flat layout default)
sift dates --granularity month
sift dates --granularity month --apply
sift dates --granularity week --apply
sift dates --layout preserve --apply

# undo journaled actions
sift undo
sift undo --dry-run
sift undo --op <OP_ID>
```

Use `--out` for media output, `--data-dir` for catalog/journal/reports, and `--cache-dir` for frames/indexes/models.

Default output root: platform Pictures folder `Sift`.

`/path/to/Sift/Dates/2024-01-january/<file>` is the default flat date layout. `--layout preserve` keeps `<source-folder>/<relative-path>` below the date folder.

## Duplicate modes

`sift dedup plan` defaults to `exact`: content hash only, fast and deterministic.

Smart modes are explicit:

```text
sift dedup plan --kinds exact,creation,resized,similar,video
sift dedup plan --kinds all
```

- `exact`: same content hash.
- `creation`: named edits/copies such as `photo-edited.jpg`; review-only.
- `resized`: rescaled copied image; review-only.
- `similar`: near-duplicate frame; review-only.
- `video`: keyframe-confirmed video copies; review-only.

Keeper rule: resized/similar prefer higher resolution, then larger file, older modified time, smaller path; exact/video prefer larger file, older modified time, smaller path.

Review decisions use one three-state policy (`keep`, `remove`, `undecided`) shared by `clean`, `dedup apply`, `dates`, and `organize`:

- `exact` copy + `undecided` → removable, even if the same path also appears in a non-exact group.
- Non-exact copy (`creation`, `resized`, `similar`, `video`) + `undecided` → keep.
- A file that is a keeper in any group is protected; explicit `keep` also protects.
- The latest `review keep`/`review remove` applies to every occurrence of the selected group's copy paths across all groups. If a decisions file itself contains conflicting states for one path, keep wins.

`review list` shows groups, current states, keeper/copy resolution, and per-copy match distance (dHash bits + luma MAD; exact is 0; unknown when signatures are absent); stale/old/corrupt decisions warn and show undecided without changing the file. `review keep`/`review remove` back up stale/old/corrupt decisions to `review.decisions.json.bak.<timestamp>`, warn, and start fresh from the current plan. Mutating commands still refuse stale decisions and tell you how to recover. Keepers are never removed.

## Commands

```text
sift scan <roots...>
sift run <roots...> [--layout flat|preserve] [--apply]
sift dates [--granularity month|year|week] [--layout flat|preserve] [--apply]
sift dedup plan [--kinds ...]
sift dedup apply [--plan FILE] [--apply]
sift review list [--plan FILE]
sift review keep <GROUP_ID...> [--plan FILE]
sift review remove <GROUP_ID...> [--plan FILE]
sift clean [--plan FILE] [--apply]
sift undo
sift undo --dry-run
sift undo --op <OP_ID>
sift audit [--format csv|html] [--file FILE]
sift doctor [--model ID]
sift eval --set <DIR>
sift status
```

Semantic commands (`--features semantic`):

```text
sift models fetch [--model ID]
sift embed [--model ID] [--limit N] [--batch-size N]
sift cluster [--model ID] [--threshold 0.80] [--k 10]
sift taxonomy init [--file FILE] [--force]
sift classify --taxonomy <FILE> [--model ID]
sift organize --taxonomy <FILE> [--model ID] [--apply]
```

`sift organize --apply` copies accepted tags into `Tags/<tag>/<folder-name>/<relative-path>` and unmatched into `Tags/Unknown/`.

All commands support `--json` for automation: one versioned JSON envelope on stdout, schemas in `docs/schemas/v1/`, progress and logs on stderr. Human output is colorized on a TTY; use `--color auto|always|never`, `NO_COLOR=1`, or `TERM=dumb`. JSON output is never colored. Exit codes: `0` success, `1` fatal error, `2` usage, `3` partial item errors, `4` conflict/stale plan, `130` cancelled. `--no-input` never prompts and never authorizes mutation. `Ctrl+C` cancels cleanly and rerunning resumes from the catalog. See `docs/07-cli-and-config.md`.

## Output layout

New outputs use readable folder names and flat date folders by default:

```text
<Sift output root>/
  Dates/2024-01-january/<file>
  Dates/2024-01-january/week-01/<file>
  Dates/Undated/<file>
  # --layout preserve instead uses <date-label>/<source-folder>/<relative-path>
  Duplicates/Staged/<plan-hash>/<source-folder>/<relative-path>
  Tags/<tag>/<source-folder>/<relative-path>
  Tags/Unknown/<source-folder>/<relative-path>
  Groups/<group-id>/<source-folder>/<relative-path>
```

Legacy `_staging`, `_quarantine`, `sorted`, and `_review` journals remain undoable.

## Safety

- sift never overwrites a file.
- sift checks content before a move or restore.
- Every mutation writes a journal intent first.
- Dedup plans carry schema/policy/algorithm versions, roots, thresholds, file hashes, and a BLAKE3 digest. `dedup apply` and `clean` are dry-run unless `--apply`; they refuse edited or stale plans; rerun `sift dedup plan`.
- Review decisions are schema v4 with per-copy `keep`/`remove`/`undecided` states bound to the plan digest; replanning requires new review decisions.
- `clean --apply` moves verified duplicates to OS trash only.
- Undo restores only unchanged journaled files. Plain `undo` reverts all journaled history; `undo --dry-run` previews planned restores/removals without changes; `undo --op <ID>` limits undo to one operation. Find operation ids in the `op_id` column of `sift audit --format csv` or `manifests/journal.jsonl`.
- Rescan prunes deleted files from the catalog only inside fully scanned roots; offline roots, unreadable folders, and cancelled scans never prune. Journal history is kept.
- `sift doctor` writes a bounded redacted support bundle under `<data-dir>/doctor/` (no media, credentials, env values, or private taxonomy examples); review before sharing.

See `docs/roadmap.md` for current CLI direction.
