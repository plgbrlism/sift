# Constraints & Baseline Decisions

## Target Hardware
- **Device:** Dell Latitude 5490
- **CPU:** Intel Core i5-8250U, 4 cores / 8 threads
- **RAM:** 16 GB
- **GPU:** Integrated only (Intel UHD 620)
- **Storage:** SSD, ~205 GB home partition

## Platform
- Cross-platform: Linux, macOS, Windows.
- Primary development and performance target: Linux on the hardware above.
- Default output root uses platform pictures directory + `sift-archive`; default model cache uses platform cache `sift/models`; override with `--out`/`SIFT_OUT`, `--model-dir`/`SIFT_MODEL_DIR`.
- Use cross-platform path handling, avoid Unix-only APIs in the core; runtime tools: `ffmpeg`/`ffprobe` required for video, system `libheif` optional for HEIC/HEIF/AVIF.
- Packaging: Unix `install.sh` + Windows `install.ps1`; releases via `scripts/package.sh` and `.github/workflows/release.yml`; CI matrix on Linux/macOS/Windows; `cargo package` excludes ignored references and dist output.

## Scale
- Basis: 11,196 local files (9,143 images, 1,053 videos).
- Target: 3x basis, about 33,600 files; design headroom to 50,000.
- Extensions present and required: `jpg`, `jpeg`, `png`, `webp`, `heic`, `gif`, `mp4`, `mov`.
- Additional formats supported where decoders exist: `bmp`, `tiff`, `avif`, `mkv`, `webm`, `m4v`.
- Unsupported formats are recorded as errors in JSON, never silently skipped.

## Engineering Constraints
- **Zero network in normal runs:** Model download happens only through an explicit `sift models fetch` command. After that, no network requests.
- **CPU-first inference:** Default model locked to `MobileCLIP2-S2` (`open_clip_inference`, FP32 vision + INT8 text) after S2 vs S3 benchmark on this laptop; S3 remains optional via `--model`.
- **Bounded memory:** Target under 2 GB RSS for normal runs; never exhaust 16 GB. Process images in small batches and checkpoint the catalog.
- **Resumability:** Every long command resumes from the catalog. Re-running skips unchanged files by size + mtime and cached content hashes.
- **Determinism:** Same inputs produce same JSON ordering (sorted by path or group key).

## Safety
- Dry-run by default for planning commands.
- No permanent `unlink`/`remove_file` calls during normal execution.
- Copy/hardlink first. Originals untouched unless the user runs an explicit move command later.
- Quarantine mirrors relative paths under `_quarantine/<kind>/<root-id>/`.
- Apply writes a durable intent journal (`synchronous=FULL`) before placing; undo only removes files created by sift whose content still matches the journaled hash.
- Output root must not overlap any scan root.

## Licensing
- Project license: Apache-2.0.
- Permissive upstream code (MIT, Apache-2.0) may be copied with attribution.
- `rupphash` is GPL-3.0-only AND Apache-2.0: algorithm reference only, no code copied.
- Maintain `THIRD_PARTY_LICENSES` with repo, commit, license, and copied file list.

## Interface
- Headless CLI and JSON output only. No TUI, no web dashboard.
- Human-readable logs go to stderr; JSON payloads go to stdout when `--json` is passed.
