# sift

A local, zero-token, CPU-friendly CLI pipeline in Rust that trims duplicate photos and videos, then groups and categorizes the remaining archive using local vision embeddings and vector search.

## Why I Built This
Sorting thousands of accumulated photos and videos by hand takes too much time, and cloud AI/LLM sorting is slow, expensive in tokens, and sends private files online. Simple filename or color rules cannot tell what is actually inside a photo.

`sift` combines two phases in one local CLI workflow:
1. **Cut the clutter first (Phase 1):** Find exact duplicate media and near-duplicate images, then place copies in `_quarantine/` without touching originals.
2. **Group visually with math, not chatbots (Phase 2):** Run a small local ONNX vision model on CPU to turn photos and video keyframes into vectors, cluster similar media with HNSW mutual neighbors, classify against a user taxonomy, and copy/hardlink results into `sorted/`.

## Installation

Requirements: `ffmpeg` and `ffprobe` on `PATH` for video keyframes. Optional: system `libheif` for HEIC/HEIF/AVIF images. Prebuilt macOS binaries target Apple Silicon (arm64); Intel macOS is not supported by the current `ort-sys` ONNX Runtime binaries.

### Prebuilt binary (recommended)
Download the archive for your platform from the project releases page, extract it, and put `sift` (or `sift.exe` on Windows) on `PATH`.

### Cargo
```sh
cargo install sift-media     # installs the `sift` binary
```
The crate is `sift-media` because `sift` is taken on crates.io; the binary and CLI are `sift`. Building from crates.io compiles native dependencies and downloads ONNX Runtime binaries, so a C++ toolchain and network are needed at build time. Windows MSVC builds force `/MD` via `.cargo/config.toml` (`CXXFLAGS_x86_64_pc_windows_msvc`) because `esaxx-rs` otherwise hardcodes `/MT` while `usearch`/`cxx` and the prebuilt `ort-sys` libraries use `/MD`. For `cargo install` outside this repo set `set CXXFLAGS=/MD` (and `CFLAGS=/MD` if needed) before building on Windows.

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
Default output root is `Pictures/sift-archive` in your user profile (override with `--out` or `SIFT_OUT`). Models default to the platform cache directory (`sift/models`; override with `--model-dir` or `SIFT_MODEL_DIR`).

One command runs the whole workflow with the bundled starter taxonomy (no TOML needed):

```bash
sift run ~/Pictures/archive                 # scan, dedup plan, embed, cluster, classify, organize dry-run summary
sift run ~/Pictures/archive --apply         # also write sorted/ copies/hardlinks
sift run ~/Pictures/archive --fetch-model --apply   # download default model first (~4.6 GB) if missing
sift run ~/Pictures/archive --taxonomy ~/taxonomy.toml   # use your own taxonomy
```

Step-by-step commands are also available:

```bash
sift scan ~/Pictures/archive
sift dedup plan
sift dedup apply
sift clean                         # dry-run: verified duplicate copies to trash
sift clean --apply                 # move them to OS trash/recycle
sift models fetch                  # one-time download (SigLIP2 SO400M, ~4.6 GB, Apache-2.0); no network after this
sift embed
sift cluster
sift taxonomy init --file ~/taxonomy.toml
sift classify --taxonomy ~/taxonomy.toml
sift organize --taxonomy ~/taxonomy.toml           # dry-run plan
sift organize --taxonomy ~/taxonomy.toml --apply   # create sorted/ output
sift review                                        # static HTML review of review-only matches
sift audit --format html                           # CSV or HTML audit report (journal + manifests)
sift undo                                          # remove sift-created copies; restore cleaned files
```

Every command supports `--json`. Global flags: `--out`, `--catalog`, `--json`, `--jobs`, `--model-dir`, `--progress auto|always|never`, `--allow-research-model`.

## Support and Troubleshooting
Run `sift doctor` to check tools (`ffmpeg`, `ffprobe`, `libheif`), model availability/license, roots (online/offline), catalog schema and manifests. It writes a support bundle to `<out>/doctor/` (`report.json`, `summary.txt`, last journal lines, progress snapshot). Attach that bundle to a GitHub issue using the bug report template. Installers check for `ffmpeg`/`ffprobe` (required for video) and `libheif` (optional for HEIC/HEIF/AVIF).

External/network drives: if a scan root is offline it is reported with stage `offline_root` while other roots continue; `embed` skips files missing from offline roots and leaves them pending, so a later run resumes after reconnecting. `sift doctor` lists offline roots. Release checksums are signed keylessly with Sigstore (`SHA256SUMS` + `SHA256SUMS.sigstore.json`); verify with `cosign verify-blob --bundle SHA256SUMS.sigstore.json --certificate-identity-regexp 'https://github.com/plgbrlism/sift/.*' --certificate-oidc-issuer https://token.actions.githubusercontent.com SHA256SUMS`. Long commands show live progress on stderr and write `<out>/.sift/progress.json` while running; `sift status` shows catalog counts and active job state.

## What It Does
- **Run:** one-command workflow: scan → dedup plan → model check/guided fetch → embed → cluster → classify with starter taxonomy → organize dry-run summary; `--apply` writes `sorted/`. Writes `manifests/run.json`; all steps resume from the catalog.
- **Dedup:** exact groups by hash; image near-duplicates (`resized`, review-only `similar`, Google Takeout `creation`) using orientation-aware decode, 64-bit dHash, 64x64 luma signatures, multi-index candidate search, and keeper verification; video near-duplicates (`video`) via cached 256px keyframe dHash + luma confirmation. HEIC/HEIF/AVIF via dynamically loaded system `libheif`; video needs `ffmpeg`/`ffprobe`.
- **Quarantine:** copy/hardlink duplicate copies into `_quarantine/<kind>/<root-id>/<rel>`; idempotent; conflicts never overwritten; journaled.
- **Clean:** dry-run by default; `--apply` re-verifies catalog and content hashes, requires keeper intact, then moves applied duplicate copies to OS trash/recycle (FreeDesktop trash on Linux, Recycle Bin on Windows, `~/.Trash` on macOS). Journaled intent first; crash rollback; `sift undo` restores.
- **Embed:** local ONNX `SigLIP2 SO400M` (`RuteNL/ViT-SO400M-16-SigLIP2-384-ONNX`, Apache-2.0, default) via `open_clip_inference`; images and 1–3 video keyframes (ffprobe/ffmpeg, MP4 `mvhd` fallback); f16 vectors cached in SQLite; checkpoints every batch. Bounded memory: default batch 4, 2 decode workers, images capped at 1024px before batching, ORT memory pattern off. Research-only models such as MobileCLIP2 (Apple AMLR) require explicit `--allow-research-model` / `SIFT_ALLOW_RESEARCH_MODEL=1`.
- **Licenses:** default model is cleared for commercial use; dependency inventory and gate live in `THIRD_PARTY_LICENSES.md` / `scripts/check_licenses.py`.
- **Cluster:** `usearch` HNSW cosine/F16, kNN + mutual-neighbor threshold clustering, cluster files copied/hardlinked into `_review/clusters/<id>/`.
- **Classify:** TOML taxonomy (`[[categories]]`: prompts, example folders/files, threshold, margin, prompt_weight); prompt text cache; example centroid cache; softmax/sigmoid decision with unknown fallback; video keyframe max.
- **Organize:** dry-run by default; `--apply` copy/hardlink into `sorted/<output>/<root-id>/<rel>` and `_review/unknown/...`; skips dedup copies and review-approved similar copies (reads `manifests/review.decisions.json` if present); journaled.
- **Review:** `sift review` writes `<out>/review/index.html`, a static side-by-side preview page for review-only (`similar`) dedup groups with thumbnails under `review/thumbs/`. Approve/reject buttons, then Download `decisions.json`; save it as `<out>/manifests/review.decisions.json`; `sift organize` skips approved copies. No server or network.
- **Audit:** `sift audit --format csv|html` exports every journal action with a reason (duplicate of keeper, classification scores, cluster membership, clean/undo) plus a summary of available manifests; default `<out>/manifests/audit.csv` or `audit.html`.
- **Undo:** removes journaled sift-created copies inside `--out` (hash-checked) and restores trashed duplicates from `clean`; never overwrites an occupied original path.

## Output Layout
```text
<out>/
  .sift/catalog.sqlite, frames/, hnsw-*.usearch, progress.json
  sorted/<category>/<root-id>/<relative-path>
  _review/unknown/<root-id>/<relative-path>
  _review/clusters/<cluster-id>/<root-id>/<relative-path>
  _quarantine/<kind>/<root-id>/<relative-path>
  manifests/{scan,dedup.plan,dedup.apply,clean,embed,cluster,classify,organize,review,run,audit}.json/.csv/.html, journal.jsonl
  review/index.html, thumbs/               # static side-by-side review page
```
Legacy archives with models at `<out>/.sift/models` keep using that location; new installations use the platform cache directory.

## Out of Scope
- Cloud API calls or LLM token usage during normal operation.
- Automatic permanent file deletion.
- Frame-by-frame video comparison.
- GUI/TUI/web dashboard (headless CLI + JSON only for now).

## Hardware Target
- **Tested baseline:** Intel Core i5-8250U (4c/8t), 16 GB RAM, integrated GPU, Linux.
- Cross-platform design (Linux, macOS arm64, Windows); `ffmpeg`/`ffprobe` required for video keyframes.

## Docs
Scope, architecture, constraints, phase details, CLI/config, references, and batch plan live in `docs/`. Running history is in `docs/WORKLOG.md`. Third-party code attribution is in `THIRD_PARTY_LICENSES.md`.

## Upstream Inspiration & Base Repos
Selected permissive code adapted with attribution:
- [`aegea-dev/videre`](https://github.com/aegea-dev/videre) — Apache-2.0: decode/dHash/luma signature, dedup constants, Takeout creation names.
- [`Danielnara24/img-fp`](https://github.com/Danielnara24/img-fp) — MIT/Apache-2.0: dynamic `libheif` loader.
- Reference: `MasuRii/RustDupe`, `LowLevelLogic/synology-dedup-photos`, `qarmin/czkawka`, `RuurdBijlsma/open-clip-inference-rs`, `Danielnara24/vid-fp`, `viyh/hoshihash`, `Anush008/fastembed-rs`, `Safari77/rupphash` (algorithm reference only, GPL not copied).
