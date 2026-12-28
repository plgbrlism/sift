# sift

I built sift to sort my own archive of thousands of photos and videos. Date buckets made manual sorting practical. I could work in small batches and keep context. Duplicate cleanup and an optional local vision model help when I need them.

sift runs locally. It never uploads media. Dry-run is the default. Every file change is journaled and reversible.

![sift showcase](asset/showcase.gif)

## What sift does

sift indexes local photos and videos. It groups them by capture date. You can sort by year, month, or week of month. Week buckets split a large archive into small review batches. You decide which files to keep. sift moves files only when you pass `--apply`. By default sift sorts each library root in place under `<root>/Sift/`.

Date sorting is the main workflow. Deduplication is a supporting cleanup step. Semantic grouping with a local vision model is optional and experimental.

| Task | Behavior |
|---|---|
| Sort by date | Group by capture date. Preview by default. Apply moves files into `<root>/Sift/Dates/`. |
| Clean duplicates | Plan duplicate groups. Review copies. Move approved copies to the OS trash. |
| Group with vision | Build the optional semantic feature. Use a local vision model to group or classify media. |

## Install

Prebuilt archives support Linux x86_64, Linux arm64, macOS arm64, and Windows x86_64. macOS x86_64 builds from source.

### Prebuilt archive

1. Download the archive for your platform from [Releases](https://github.com/plgbrlism/sift/releases).
2. Extract the archive.
3. Add the extracted `sift` binary to `PATH`. Use `sift.exe` on Windows.
4. Run `sift doctor`.

Releases include `SHA256SUMS` and a Sigstore signature.

### Install with Cargo

```sh
cargo install sift-media --locked
```

The installed binary is `sift`. To include the optional local ONNX vision model, run `cargo install sift-media --locked --features semantic`.

### Build from source

Install Rust 1.89 or newer. Install `ffmpeg` and `ffprobe` for video files. Install `libheif` for HEIC, HEIF, and AVIF files if your system does not provide it.

Linux and macOS:

```sh
git clone https://github.com/plgbrlism/sift.git
cd sift
./install.sh
```

Windows PowerShell:

```powershell
git clone https://github.com/plgbrlism/sift.git
cd sift
.\install.ps1
```

`install.sh` installs under `/usr/local` by default. Pass `--prefix DIR` to change the prefix. `install.ps1` installs under `%LOCALAPPDATA%\Programs\sift` by default; pass `-Prefix DIR` to change it. Add the printed directory to `PATH`. `install.ps1` also installs the PowerShell completion under `<prefix>\share\powershell\sift.ps1`.

To install the optional vision model support on Linux or macOS, run `./install.sh --features semantic`. On Windows, run `.\install.ps1 -Features semantic`.

Run `sift doctor` after installation. It checks tools, paths, models, and catalog state.

## Quick start

Date sorting:

```sh
sift sort ~/Pictures/archive
sift sort ~/Pictures/archive --apply
sift dates --granularity month
sift dates --granularity month --apply
sift undo --dry-run
sift undo
```

`sift sort` scans, plans exact duplicates, and previews week date buckets without moving files. `sift sort` is the primary entry point and `sift run` remains a compatible alias. Week is the default granularity. Use `--granularity month` or `--granularity year` for larger buckets. Add `--apply` to move files. Use `--layout preserve` to keep source folders below each bucket.

By default each library root sorts in place into `<root>/Sift/Dates/<date-label>/`. Existing media moves from the root into that managed tree. sift excludes `<root>/Sift/` from scans. Re-running `sift dates` with a different granularity or layout previews and applies moves within the managed date tree. Use `--out DIR` for an explicit external destination. sift refuses an existing `<root>/Sift/` that it did not create. Pass `--root DIR` when the catalog has multiple library roots.

Duplicate cleanup:

```sh
sift dedup plan
sift review list
sift clean
sift clean --apply
```

`sift dedup plan` defaults to exact duplicates. Use `--kinds all` for extra match kinds. `sift clean` previews moves. Add `--apply` to move approved duplicate copies to the OS trash. Keepers and files with `keep` decisions stay in place.

Optional local vision model:

```sh
./install.sh --features semantic
sift models fetch
sift embed
sift cluster
```

The default build has no vision model support. `sift models fetch` is the only command that downloads files. Date sorting and deduplication do not use the model.

## AI agent onboarding

Read `docs/12-ai-agent-onboarding.md` for the full contract. Use the rules below to run, inspect, and automate sift.

### Scope

- sift indexes and sorts local photos and videos by date metadata.
- sift can plan, review, and clean duplicate files.
- sift can group or classify media with an optional local vision model.
- sift does not upload media, identify people, or sort files without explicit authorization.
- Date buckets are the primary workflow. Duplicate cleanup and vision grouping support manual sorting.

### Core commands

Use global flags before the command. `--out DIR`, `--root DIR`, `--state-dir DIR`, `--config-dir DIR`, and `--cache-dir DIR` set paths. `--data-dir DIR` remains a compatibility alias for `--state-dir`. `--json` prints one JSON envelope on stdout. Logs and progress go to stderr. `--progress never` disables progress. `--no-input` disables prompts. It never authorizes a mutation.

| Command | Input | Output and behavior |
|---|---|---|
| `sift scan <roots...>` | Source directories | Indexes metadata, hashes, and dates. Does not move media. |
| `sift sort <root> [--granularity year\|month\|week] [--layout flat\|preserve] [--apply]` | One library root in place | Primary workflow: scan, exact dedup plan, and date sort preview. `--apply` moves files into `<root>/Sift/Dates/`. |
| `sift run <roots...>` | Source directories | Compatible alias for `sort`. |
| `sift dates [--root DIR] [--granularity year\|month\|week] [--layout flat\|preserve] [--plan FILE] [--apply]` | Current catalog | Previews date buckets and writes a digest-bound `dates.plan.json`. Week is the default. `--apply --plan FILE` refuses stale plans. Re-sorts files already in managed `Sift/Dates/`. |
| `sift dedup plan [--kinds exact,creation,resized,similar,video,all]` | Current catalog | Writes a duplicate plan. Default is exact only. |
| `sift review list [--plan FILE]` | Duplicate plan and decisions | Shows groups, keepers, copies, and current decisions. |
| `sift review keep\|remove <GROUP_ID...> [--plan FILE]` | Group IDs | Changes decisions for copies in every matching group. |
| `sift clean [--plan FILE] [--apply]` | Plan and review decisions | Previews cleanup by default. `--apply` moves approved copies to the OS trash. |
| `sift undo [--op ID] [--dry-run]` | Journal history | Previews with `--dry-run`. Restores all history by default. `--op` limits the undo to one operation. |
| `sift status` | Catalog | Shows catalog counts and library roots. Does not change files. |
| `sift audit [--format csv\|html] [--file FILE]` | Journal and manifests | Writes an audit report. |
| `sift doctor` | Local setup | Checks tools, paths, models, and catalog state. |

Add `--json` to any command for automation. Exit codes are `0` for success, `1` for a fatal error, `2` for invalid input, `3` for partial item errors, `4` for a conflict or stale plan, and `130` for cancellation.

### Directory layout

Each library root contains one reserved managed tree:

```text
<root>/
  Sift/
    Dates/YYYY/<file>              # --granularity year
    Dates/YYYY-MM/<file>           # --granularity month
    Dates/YYYY-MM/week-N/<file>    # default week
    Dates/Undated/<file>
    Duplicates/Staged/<plan-hash>/<source-folder>/<relative-path>
    Tags/<category>/<source-folder>/<relative-path>
    Tags/Unknown/<source-folder>/<relative-path>
    Groups/<group-id>/<source-folder>/<relative-path>
```

With explicit `--out DIR`, the same `Dates/`, `Duplicates/`, `Tags/`, and `Groups/` tree lives directly under `DIR`. sift excludes the managed tree from scans. An existing `<root>/Sift/` not recorded as sift-owned is a conflict; rename it or pass `--out`. A user folder named `Dates/` outside `Sift/` remains ordinary media input.

Week granularity uses month-local weeks. Week numbers reset each month. Days 1 to 7 are `week-1`, days 8 to 14 are `week-2`, days 15 to 21 are `week-3`, days 22 to 28 are `week-4`, and days 29 to 31 are `week-5`. The month folder comes from the capture date. Files without a trusted date go to `Dates/Undated/`.

`--layout flat` is the default. It places each file directly in the date folder. `--layout preserve` keeps `<source-folder>/<relative-path>` below the date folder. Flat name collisions get a deterministic `-<8-char-source-hash>` suffix. Identical existing files are skipped. Different existing files are never overwritten.

Media goes to the managed tree or `--out`. Catalog, manifests, journal, and review decisions go to the platform state directory or `--state-dir`. Taxonomy config goes to the platform config directory or `--config-dir`. Frames, indexes, and models go to the platform cache directory or `--cache-dir`.

### Safety rules

- Preview every plan before you apply it. `sort`, `run`, `dates`, `dedup apply`, and `clean` are dry-run by default.
- Get explicit operator approval before a mutating command. Mutating commands include `--apply`, `review keep`, `review remove`, and `undo` without `--dry-run`.
- Never work around a stale plan, stale decision file, or changed source file. Regenerate the plan or decisions.
- Preview `dates` writes a digest-bound `dates.plan.json`. Apply with `--plan FILE` to refuse stale or changed plans. A conflicting unowned `<root>/Sift/` exits `4`.
- Treat `exact` duplicates as removable only when they have no `keep` decision. Keep non-exact copies unless the operator marks them `remove`.
- Never remove a keeper. A keeper in any group stays protected.
- Run `sift undo --dry-run` first. Use `sift undo --op ID` to limit the rollback.
- `sift clean --apply` moves files to the OS trash. It does not permanently erase them. Emptying the trash is outside sift.
- Do not add `--no-input` as authorization. It never permits mutation.
- Use `--json` and `--progress never` in scripts. Read stdout as the JSON envelope and stderr as diagnostics.

### Automation workflow

1. Run `sift --json doctor` and inspect `ok`, paths, libraries, and warnings.
2. Run `sift --json scan <roots...>` and inspect counts and errors. Pass `--root DIR` for operations when the catalog has multiple roots.
3. Preview date buckets with `sift --json dates --granularity week`. Inspect `plan_digest`, `plan_manifest`, buckets, and errors.
4. Ask the operator for approval before `sift --json dates --plan FILE --apply`.
5. Verify the result with `sift --json status`. If needed, preview undo with `sift --json undo --dry-run`.
6. For cleanup, plan first, review second, and apply only after approval. Inspect exit code `4` as a stale plan, decision conflict, or unowned managed-directory conflict.

Do not guess a flag or path. Run `sift <command> --help` or read `docs/07-cli-and-config.md` first.

## Documentation

- `docs/01-scope.md`: Product scope and primary workflow.
- `docs/07-cli-and-config.md`: CLI, JSON output, and configuration contract.
- `docs/12-ai-agent-onboarding.md`: Complete agent operating guide.
- `docs/13-release.md`: Versioning and release process.
- `CHANGELOG.md`: Release history.
- `docs/02-architecture.md`: Pipeline, storage, and output layout.
- `docs/roadmap.md`: Implementation roadmap.

Shell completions and man pages are generated under `docs/generated/`. Run `./scripts/gen_cli_docs.sh` to regenerate them. Run `./scripts/gen_cli_docs.sh --check` to check for drift.
