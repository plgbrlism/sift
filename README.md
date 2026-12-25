# sift

A local, zero-token, CPU-friendly CLI photo and video sorter for Rust: trims duplicate media and moves it into folders sorted by capture date. Semantic clustering and classification remain available as experimental, opt-in commands.

## Why I Built This
Sorting thousands of accumulated photos and videos by hand takes too much time, and cloud AI/LLM sorting is slow, expensive in tokens, and sends private files online. For most archives the useful first steps are simple: remove duplicate copies, recover real capture dates, and browse by date.

`sift` defaults to two things that work offline and need no model:
1. **Cut the clutter first:** find exact duplicate media and near-duplicate images, then move duplicate copies to reversible `_staging/<op-id>/` without touching keepers.
2. **Sort by capture date:** read EXIF, MP4/MOV creation time, and validated filename dates; dry-run plans first, then `--apply` moves media into `<out>/<YYYY-MM>/<root-id>/<relative-path>` (or year/week/undated). Moves are reversible with `undo`.

Local vision embeddings, HNSW clusters, taxonomy classification, and category folders are still built, but marked experimental and opt-in (`embed`, `cluster`, `classify`, `organize`). Real-archive results showed the categories collapse into broad buckets, so they are not part of the default workflow or the Android target.

## Installation

Requirements: `ffmpeg` and `ffprobe` on `PATH` for video dedup and experimental video keyframes. Optional: system `libheif` for HEIC/HEIF/AVIF images. Prebuilt macOS binaries target Apple Silicon (arm64); Intel macOS is not supported by the current `ort-sys` ONNX Runtime binaries.

### Prebuilt binary (recommended)
Download the archive for your platform from the project releases page, extract it, and put `sift` (or `sift.exe` on Windows) on `PATH`.

### Cargo / workspace
```sh
cargo install --path crates/sift-cli          # default build: dedup + date sorter, no model deps
cargo install --path crates/sift-cli --features semantic  # adds experimental model commands
```
Workspace crates: `crates/sift-core` (library engine), `crates/sift-cli` (clap CLI binary `sift`), and `crates/sift-gpui` (experimental Linux Wayland gallery spike using GPUI and Material Design 2). The default build has no ONNX/OpenCLIP/HNSW dependencies. Semantic commands (`models`, `taxonomy`, `embed`, `cluster`, `classify`, `organize`) require `--features semantic` and compile native ONNX dependencies (C++ toolchain, network, ONNX Runtime binaries). Windows MSVC builds force `/MD` via `.cargo/config.toml` (`CXXFLAGS_x86_64_pc_windows_msvc`) because `esaxx-rs` otherwise hardcodes `/MT` while `usearch`/`cxx` and the prebuilt `ort-sys` libraries use `/MD`.

### From source
Unix (Linux/macOS):
```sh
git clone https://github.com/plgbrlism/sift
cd sift
./install.sh --prefix ~/.local
```

Windows:
```powershell
git clone https://github.com/plgbrlism/sift
cd sift
.\install.ps1 -Prefix "$env:LOCALAPPDATA\Programs\sift"
```

`ffmpeg`/`ffprobe` install examples:
- Debian/Ubuntu: `sudo apt install ffmpeg`
- Fedora: `sudo dnf install ffmpeg`
- macOS: `brew install ffmpeg`
- Windows: `winget install Gyan.FFmpeg` or `choco install ffmpeg`

## Pipeline
`--out` is the media output root only (default `Pictures/sift-sorted`; override `--out` / `SIFT_OUT`). Reports, catalog and journal live in the platform data dir (`~/.local/share/sift` on Linux; override `--data-dir` / `SIFT_DATA_DIR`). Frames, indices and models live in the platform cache dir (`~/.cache/sift` on Linux; override `--cache-dir` / `SIFT_CACHE_DIR`, `--model-dir` / `SIFT_MODEL_DIR`).

One command runs the default workflow: scan, dedup plan, and month date sort (no model, no TOML). Default is dry-run:

```bash
sift --out ~/Pictures/sorted-backup-by-sift run ~/Pictures/archive            # dry-run plan
sift --out ~/Pictures/sorted-backup-by-sift run ~/Pictures/archive --apply    # move into YYYY-MM/
sift --out ~/Pictures/sorted-backup-by-sift dates --granularity month --apply
sift --out ~/Pictures/sorted-backup-by-sift dates --granularity week --apply
```

Step-by-step commands are also available:

```bash
sift scan ~/Pictures/archive
sift dedup plan
sift dedup apply
sift clean                         # dry-run: verified duplicate copies to trash
sift clean --apply                 # move them to OS trash/recycle
sift review                                        # static HTML review of review-only matches
sift audit --format html                           # CSV or HTML audit report (journal + manifests)
sift undo                                          # remove sift-created copies; restore cleaned files
```

Experimental semantic commands (opt-in build with `--features semantic`, model download required):

```bash
sift models fetch                  # one-time download (MobileCLIP2-S2, ~405 MB); no network after this
sift embed
sift cluster
sift taxonomy init --file ~/taxonomy.toml
sift classify --taxonomy ~/taxonomy.toml
sift organize --taxonomy ~/taxonomy.toml           # dry-run plan
sift organize --taxonomy ~/taxonomy.toml --apply   # create sorted/ output
```

Every command supports `--json`. Global flags: `--out`, `--data-dir`, `--cache-dir`, `--catalog`, `--json`, `--jobs`, `--model-dir`, `--progress auto|always|never`.

## Experimental GPUI desktop MVP (Linux Wayland)

Material Design 2 desktop MVP on the shared `sift_core::service::Engine`, using pinned `gpui-kit = 1.1.0` (`gpui = 0.3.0`, `gpui-component = 1.1.0`, Rust 1.101+). Screens: Library (virtualized 10k thumbnail grid with bounded LRU cache), Overview, Plan (Dates / Duplicates / Review tabs), History (journal + undo), Settings (granularity and folder paths), plus a progress sheet with cancel.

```bash
cargo run -p sift-gpui -- /path/to/photos --limit 10000
```

The UI worker thread owns the Engine (data-dir lock + catalog) and streams progress events back to the foreground; apply actions require explicit confirmation, dry-run is default, and history/undo use the SQLite journal. It uses the same platform data/cache/output defaults and `SIFT_DATA_DIR`/`SIFT_CACHE_DIR`/`SIFT_OUT` env overrides as the CLI. Linux Wayland only; no semantic model UI and no GUI file mutations outside confirmed Engine calls yet.

## Support and Troubleshooting
Run `sift doctor` to check tools (`ffmpeg`, `ffprobe`, `libheif`), optional model availability, roots (online/offline), catalog counts and manifests. It writes a support bundle to `<data-dir>/doctor/` (`report.json`, `summary.txt`, last journal lines, progress snapshot). Attach that bundle to a GitHub issue using the bug report template. Installers check for `ffmpeg`/`ffprobe` (required for video) and `libheif` (optional for HEIC/HEIF/AVIF).

External/network drives: if a scan root is offline it is reported with stage `offline_root` while other roots continue; `embed` skips files missing from offline roots and leaves them pending, so a later run resumes after reconnecting. `sift doctor` lists offline roots. Release checksums are signed keylessly with Sigstore (`SHA256SUMS` + `SHA256SUMS.sigstore.json`); verify with `cosign verify-blob --bundle SHA256SUMS.sigstore.json --certificate-identity-regexp 'https://github.com/plgbrlism/sift/.*' --certificate-oidc-issuer https://token.actions.githubusercontent.com SHA256SUMS`. Long commands show live progress on stderr and write `<data-dir>/progress.json` while running; `sift status` shows catalog counts and active job state.

## What It Does
- **Run:** one-command default workflow: scan → dedup plan → month date sort (dry-run unless `--apply`). Writes `run.json` in data dir; no model or network needed.
- **Dates:** `sift dates [--granularity month|year|week] [--apply]` groups media from capture dates. Source priority: EXIF `DateTimeOriginal`/`DateTimeDigitized`/`DateTime`, MP4/MOV `mvhd` creation time, then validated filename patterns (date tokens, epoch seconds/ms); missing dates go to `undated`. mtime is never used. Dry-run writes `dates.json`; `--apply` moves files into `<out>/<key>/<root-id>/<relative-path>` (key `YYYY-MM` default, `YYYY`, `YYYY-Www`, or `undated`), skipping removable dedup copies. Revalidates source hashes, never overwrites, journaled; `undo` moves them back. `--out` may be inside a scan root; scan excludes the output tree.
- **Dedup:** exact groups by hash; image near-duplicates (`resized`, review-only `similar`, Google Takeout `creation`) using orientation-aware decode, 64-bit dHash, 64x64 luma signatures, multi-index candidate search, and keeper verification; video near-duplicates (`video`) via cached 256px keyframe dHash + luma confirmation. HEIC/HEIF/AVIF via dynamically loaded system `libheif`; video needs `ffmpeg`/`ffprobe`.
- **Dedup apply:** move duplicate copies into `<out>/_staging/<op-id>/<root-id>/<rel>`; revalidates hashes, never overwrites; idempotent skip existing; journaled; `undo` restores originals.
- **Clean:** dry-run by default; `--apply` re-verifies catalog and content hashes, requires keeper intact, then moves applied duplicate copies to OS trash/recycle (FreeDesktop trash on Linux, Recycle Bin on Windows, `~/.Trash` on macOS). Journaled intent first; crash rollback; `sift undo` restores.
- **Experimental Embed (`--features semantic`):** local ONNX `MobileCLIP2-S2` (`RuteNL/MobileCLIP2-S2-OpenCLIP-ONNX`, default; S0 optional faster, S3 optional larger) via `open_clip_inference`; images and 1–3 video keyframes (ffprobe/ffmpeg, MP4 `mvhd` fallback); f16 vectors cached in SQLite; checkpoints every batch. Bounded memory: default batch 4, 2 decode workers, images capped at 1024px before batching, ORT memory pattern off.
- **Experimental Cluster (`--features semantic`):** `usearch` HNSW cosine/F16, kNN + mutual-neighbor threshold clustering, cluster files copied/hardlinked into `_review/clusters/<id>/`.
- **Experimental Classify (`--features semantic`):** TOML taxonomy (`[[categories]]`: prompts, example folders/files, threshold, margin, prompt_weight); prompt text cache; example centroid cache; softmax/sigmoid decision with unknown fallback; video keyframe max. Real-archive run showed broad default-bucket collapse (people 51%, memes 32%, screenshots 20%).
- **Experimental Organize (`--features semantic`):** dry-run by default; `--apply` copy/hardlink into `sorted/<output>/<root-id>/<rel>` and `_review/unknown/...`; skips dedup copies and review-approved similar copies (reads `manifests/review.decisions.json` if present); journaled.
- **Review:** `sift review` writes `<data-dir>/review/index.html`, a static side-by-side preview page for review-only (`similar`) dedup groups with thumbnails under `review/thumbs/` (bounded 2-thread thumbnail generation). Approve/reject buttons, then Download `decisions.json`; save it as `<data-dir>/manifests/review.decisions.json`. Approved copies are moved to staging by `sift dedup apply`, skipped by `sift dates`, and skipped by `sift organize`. No server or network.
- **Audit:** `sift audit --format csv|html` exports every journal action with a reason (duplicate of keeper, classification scores, cluster membership, dates, clean/undo) plus a summary of available manifests; default `<data-dir>/manifests/audit.csv` or `audit.html`.
- **Undo:** moves journaled moved files back to source (hash-checked, refuses edited destinations or occupied sources), removes old-format sift-created copies, and restores trashed duplicates from `clean`; never overwrites an occupied original path.

## Output Layout
```text
<out>/                                     # media root only
  2024-01/<root-id>/<relative-path>        # date-sorted moves
  undated/<root-id>/<relative-path>
  _staging/<op-id>/<root-id>/<relative-path>        # reversible duplicate staging
  sorted/<category>/<root-id>/<relative-path>       # experimental organize
  _review/unknown|clusters/...                      # experimental semantic
  _quarantine/...                                   # legacy old-version copies

<data-dir>/                                # Linux ~/.local/share/sift
  catalog.sqlite
  progress.json
  manifests/{scan,dedup.plan,dedup.apply,clean,dates,embed,cluster,classify,organize,review,run,audit,eval}.json/.csv/.html, journal.jsonl, review.decisions.json
  review/index.html, thumbs/
  doctor/report.json, summary.txt

<cache-dir>/                               # Linux ~/.cache/sift
  frames/, hnsw-*.usearch, models/
```

## Out of Scope
- Cloud API calls or LLM token usage during normal operation.
- Automatic permanent file deletion.
- Frame-by-frame video comparison.
- GUI: only the experimental Linux Wayland GPUI gallery spike (`crates/sift-gpui`, Material Design 2); no TUI or web dashboard. No GUI file mutations yet.
- Model-dependent sorting as a default or Android requirement; the mobile target is the local date sorter plus cleanup.

## Hardware Target
- **Tested baseline:** Intel Core i5-8250U (4c/8t), 16 GB RAM, integrated GPU, Linux.
- Cross-platform design (Linux, macOS arm64, Windows); `ffmpeg`/`ffprobe` required for video keyframes.

## Docs
Scope, architecture, constraints, phase details, CLI/config, references, benchmarks, license audit (`docs/11-license-audit.md`), UI architecture plan (`docs/12-ui-architecture.md`), and batch plan live in `docs/`. Running history is in `docs/WORKLOG.md`. Third-party code attribution is in `ACKNOWLEDGEMENTS.md`.

## Upstream Inspiration & Base Repos
Selected upstream code adapted with attribution:
- [`aegea-dev/videre`](https://github.com/aegea-dev/videre) — Apache-2.0: decode/dHash/luma signature, dedup constants, Takeout creation names.
- [`Danielnara24/img-fp`](https://github.com/Danielnara24/img-fp) — MIT/Apache-2.0: dynamic `libheif` loader.
- Reference: `MasuRii/RustDupe`, `LowLevelLogic/synology-dedup-photos`, `qarmin/czkawka`, `RuurdBijlsma/open-clip-inference-rs`, `Danielnara24/vid-fp`, `viyh/hoshihash`, `Anush008/fastembed-rs`, `Safari77/rupphash` (algorithm reference only).
