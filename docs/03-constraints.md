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
- Paths split by purpose: media output `--out` (default platform pictures `sift-sorted`); state in platform data dir (`~/.local/share/sift` Linux, `~/Library/Application Support/sift` macOS, `%APPDATA%\sift` Windows; `--data-dir`/`SIFT_DATA_DIR`); cache in platform cache dir (`~/.cache/sift` Linux, `~/Library/Caches/sift` macOS; `--cache-dir`/`SIFT_CACHE_DIR`), including frames, HNSW indices, and models (`--model-dir`/`SIFT_MODEL_DIR`).
- Use cross-platform path handling, avoid Unix-only APIs in the core; runtime tools: `ffmpeg`/`ffprobe` required for video, system `libheif` optional for HEIC/HEIF/AVIF.
- Packaging: Unix `install.sh` + Windows `install.ps1` (dependency checks for ffmpeg/ffprobe/libheif); Windows MSVC builds force `/MD` via `.cargo/config.toml` target env flags to keep `esaxx-rs` (`/MT`), `usearch`/`cxx` and prebuilt `ort-sys` (`/MD`) consistent; releases via `scripts/package.sh` and `.github/workflows/release.yml` with checksums signed keylessly by Sigstore cosign; required CI matrix on Linux x86_64/arm64, macOS x86_64 (`macos-15-intel`), Windows with functional smoke tests; semantic feature tests run on Linux and Windows (ort-sys has no Intel macOS prebuilt) (scan/plan/apply/undo/audit/doctor); `cargo package` excludes ignored references and dist output.

## Scale
- Basis: 11,196 local files (9,143 images, 1,053 videos).
- Target: 3x basis, about 33,600 files; design headroom to 50,000.
- Extensions present and required: `jpg`, `jpeg`, `png`, `webp`, `heic`, `gif`, `mp4`, `mov`.
- Additional formats supported where decoders exist: `bmp`, `tiff`, `avif`, `mkv`, `webm`, `m4v`.
- Unsupported formats are recorded as errors in JSON, never silently skipped.

## Engineering Constraints
- **Date-first default:** Default `run` and `dates` use no model, no network, and no ONNX runtime. They read metadata and move files only on explicit `--apply`; moves prefer atomic no-replace rename on the same filesystem (including exFAT/FAT32 where supported), fall back to hardlink+unlink or copy+fsync+verify+unlink, and are hash-revalidated, no-overwrite, journaled, and reversible. Android will use MediaStore `DATE_TAKEN`.
- **Zero network in normal runs:** Model download happens only through an explicit `sift models fetch` command. After that, no network requests.
- **Experimental CPU-first inference:** Opt-in semantic commands default to `RuteNL/MobileCLIP2-S2-OpenCLIP-ONNX` (MobileCLIP2-S2, ~405 MB) via `open_clip_inference`; MobileCLIP2-S0 is lighter, S3 heavier via `--model`. Not part of the Android target.
- **Bounded memory:** Target under 2 GB RSS for normal runs; never exhaust 16 GB. Embed decode is bounded (default `--batch-size 4`, 2 decode workers, decoded images capped at 1024px on the long side before batching, video frames at model size), ONNX Runtime memory pattern disabled, and clustering holds embeddings once in f16 without copying. Measure with `scripts/bench_scale.py`; results in `10-benchmarks.md`.
- **Resumability:** Every long command resumes from the catalog. Re-running skips unchanged files by size + mtime and cached content hashes.
- **Determinism:** Same inputs produce same JSON ordering (sorted by path or group key).

## Safety
- Dry-run by default for planning commands.
- No permanent `unlink`/`remove_file` calls during normal execution.
- Dry-run default. `--apply` moves originals with hash revalidation, no overwrite, durable intent journal, and undo; no permanent deletion.
- `sift clean --apply` moves verified duplicate copies to OS trash/recycle (reversible); keepers untouched; dry-run by default; `sift undo` restores.
- Duplicate staging mirrors relative paths under `<out>/_staging/<op-id>/<root-id>/`; old `_quarantine` journals remain undoable.
- Apply writes a durable intent journal (`synchronous=FULL`) before placing; clean writes intent before the trash move; undo only removes/restores files whose content still matches the journaled hash and never overwrites an occupied destination.
- Data-dir lock: mutating processes use an exclusive OS file lock `<data-dir>/.sift.lock` before opening the catalog and fail fast when busy; stale SQLite intent rows are reconciled and `journal.jsonl` is repaired from SQLite before history or status reads. Service `Engine` owns this lock/catalog lifecycle; CLI `status` remains read-only when busy.
- Output root must not overlap any scan root.

## Interface
- GUI: `crates/sift-gpui` is a Linux Wayland desktop MVP using GPUI with fixed comfortable Material 3 expressive tokens on the `sift_core::service::Engine` worker. It is one window with an always-visible top floating pill bar: Photos, Duplicates, Dates, optional Tags (semantic feature), History; hamburger menu has Settings, Audit, Doctor, Close, About sift. No logo/sidebar/density setting. Duplicates uses an in-app per-copy review carousel. History groups operations and supports selective undo. Tags has a structured tag editor. Apply confirmations show destination; progress/cancel; output never defaults in GUI. No TUI, web dashboard, or Android UI yet.
- Human-readable logs go to stderr; JSON payloads go to stdout when `--json` is passed.
