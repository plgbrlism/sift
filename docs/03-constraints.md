# Constraints & Baseline Decisions

## Target Hardware
- **Device:** Dell Latitude 5490
- **CPU:** Intel Core i5-8250U, 4 cores / 8 threads
- **RAM:** 16 GB
- **GPU:** Integrated only (Intel UHD 620)
- **Storage:** SSD, ~205 GB home partition

## Platform
- Cross-platform: Linux, macOS (Apple Silicon/arm64; Intel macOS lacks prebuilt `ort-sys` ONNX Runtime binaries), Windows.
- Primary development and performance target: Linux on the hardware above.
- Default output root uses platform pictures directory + `sift-archive`; default model cache uses platform cache `sift/models`; override with `--out`/`SIFT_OUT`, `--model-dir`/`SIFT_MODEL_DIR`.
- Use cross-platform path handling, avoid Unix-only APIs in the core; runtime tools: `ffmpeg`/`ffprobe` required for video, system `libheif` optional for HEIC/HEIF/AVIF.
- Packaging: Unix `install.sh` + Windows `install.ps1` (dependency checks for ffmpeg/ffprobe/libheif); Windows MSVC builds force `/MD` via `.cargo/config.toml` target env flags to keep `esaxx-rs` (`/MT`), `usearch`/`cxx` and prebuilt `ort-sys` (`/MD`) consistent; releases via `scripts/package.sh` and `.github/workflows/release.yml` with checksums signed keylessly by Sigstore cosign; CI matrix on Linux/macOS/Windows with functional smoke tests (scan/plan/apply/undo/audit/doctor); `cargo package` excludes ignored references and dist output.

## Scale
- Basis: 11,196 local files (9,143 images, 1,053 videos).
- Target: 3x basis, about 33,600 files; design headroom to 50,000.
- Extensions present and required: `jpg`, `jpeg`, `png`, `webp`, `heic`, `gif`, `mp4`, `mov`.
- Additional formats supported where decoders exist: `bmp`, `tiff`, `avif`, `mkv`, `webm`, `m4v`.
- Unsupported formats are recorded as errors in JSON, never silently skipped.

## Engineering Constraints
- **Zero network in normal runs:** Model download happens only through an explicit `sift models fetch` command. After that, no network requests.
- **CPU-first inference:** Default model is `RuteNL/ViT-SO400M-16-SigLIP2-384-ONNX` (SigLIP2 SO400M, Apache-2.0, ~4.6 GB download) via `open_clip_inference`; this is the commercially cleared default. MobileCLIP2 (`apple-amlr`, research-only) remains available only with explicit `--allow-research-model` / `SIFT_ALLOW_RESEARCH_MODEL=1`. Size/latency tradeoff for the new default is a Batch 20 benchmark item.
- **Bounded memory:** Target under 2 GB RSS for normal runs; never exhaust 16 GB. Embed decode is bounded (default `--batch-size 4`, 2 decode workers, decoded images capped at 1024px on the long side before batching, video frames at model size), ONNX Runtime memory pattern disabled, and clustering holds embeddings once in f16 without copying. Measure with `scripts/bench_scale.py`; results in `10-benchmarks.md`.
- **Resumability:** Every long command resumes from the catalog. Re-running skips unchanged files by size + mtime and cached content hashes.
- **Determinism:** Same inputs produce same JSON ordering (sorted by path or group key).

## Safety
- Dry-run by default for planning commands.
- No permanent `unlink`/`remove_file` calls during normal execution.
- Copy/hardlink first. Originals untouched unless the user runs an explicit move command later.
- `sift clean --apply` moves verified duplicate copies to OS trash/recycle (reversible); keepers untouched; dry-run by default; `sift undo` restores.
- Quarantine mirrors relative paths under `_quarantine/<kind>/<root-id>/`.
- Apply writes a durable intent journal (`synchronous=FULL`) before placing; clean writes intent before the trash move; undo only removes/restores files whose content still matches the journaled hash and never overwrites an occupied destination.
- Output root must not overlap any scan root.

## Licensing
- Project license: Apache-2.0.
- Dependencies: permissive allowlist gated by `scripts/check_licenses.py` in CI; inventory in `THIRD_PARTY_LICENSES.md`. Default model Apache-2.0; Apple AMLR MobileCLIP2 weights are research-only opt-in.
- Permissive upstream code (MIT, Apache-2.0) may be copied with attribution.
- `rupphash` is GPL-3.0-only AND Apache-2.0: algorithm reference only, no code copied.
- Maintain `THIRD_PARTY_LICENSES` with repo, commit, license, and copied file list.

## Interface
- Headless CLI and JSON output only. No TUI, no web dashboard.
- Human-readable logs go to stderr; JSON payloads go to stdout when `--json` is passed.
