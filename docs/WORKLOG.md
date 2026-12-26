# sift Work Log

Running record of decisions, research, and completed work. Append only.

---

## 2026-12-24

### Achieved

#### 1. Reviewed existing draft documentation

Read `README.md` and all six docs under `docs/`:

- `00-index.md` — index and reading order.
- `01-scope.md` — Phase 1 dedup (exact images/videos, near-dup images), Phase 2 local semantic grouping.
- `02-architecture.md` — two-phase pipeline diagram.
- `03-constraints.md` — Dell Latitude 5490, i5 8th gen, 16 GB RAM, integrated GPU, CPU-first, dry-run-first, zero network after model setup.
- `04-phase1-dedup.md` — exact funnel, perceptual hashes, keeper selection, quarantine.
- `05-phase2-semantic.md` — video keyframes, local CLIP-family embeddings, incremental cache, HNSW, zero-shot buckets + clusters.
- `06-references.md` — candidate repos and crates.

Repo state at start: `Cargo.toml` minimal (`edition = "2024"`, no deps), `src/main.rs` is a hello-world stub, `source/` is gitignored and holds two clones.

#### 2. Analyzed originally cloned repositories

- **`source/RustDupe`** (`MasuRii/RustDupe`, , `28ff5c6`)
  - Exact dedup funnel: size bucket -> 4 KB pre-hash -> full `blake3`, bloom filters, SQLite hash cache, hardlink detection, Unicode path normalization, trash/script/HTML/JSON/CSV export.
  - Perceptual: `image_hasher` pHash/dHash/aHash + `bk-tree` (`src/scanner/perceptual.rs`), default thresholds pHash 10, dHash 2, aHash 5.
  - Scope mismatch: general-purpose duplicate file finder with TUI, PDF/DOCX SimHash, session manager, HTML reports. Much of the crate is not relevant to media.
  - Worth borrowing: `src/scanner/hasher.rs` funnel, `src/cache/` schema, keeper/grouping patterns.
- **`source/synology-dedup-photos`** (`LowLevelLogic/synology-dedup-photos`, , `7900a8a`)
  - Custom 127-bit dual-gradient dHash (`u128`), default threshold 10.
  - Local CLIP ViT-B/32 quantized ONNX via `ort` (`src/semantic.rs`), ~88 MB model, embedding cache with i8 quantization.
  - Scope mismatch: Synology DSM API, web dashboard, encrypted session storage, older CLIP model, mostly UI/NAS code.
  - Worth borrowing: `semantic.rs` shape, compressed embedding cache, dry-run-first behavior.

#### 3. Cloned additional reference repositories under `source/`

| Repo | Upstream | Commit | Relevance |
|---|---|---|---|
| `source/czkawka` | `qarmin/czkawka` | `65cfd4f` | Exact dup, similar images (BK-tree, multiple hash algorithms/sizes), similar videos via `ffmpeg` + `similario_core` |
| `source/rupphash` | `Safari77/rupphash` | `da0b872` | PDQ hash, MIH Hamming index, RAW/HEIC/JXL support — reference only, do not copy  code |
| `source/img-fp` | `Danielnara24/img-fp` | `5bcacb3` | Local-feature near-dup with geometric verification, packed cache, dynamic `libheif` |
| `source/hoshihash` | `viyh/hoshihash` | `4c16e3b` | Star/blob keypoint hash with quad matching; matches rotate/crop/flip — experimental (v0.1.1) |
| `source/fastembed-rs` | `Anush008/fastembed-rs` | `5c44c91` | ONNX embedding ergonomics; default image model is older CLIP ViT-B/32 |
| `source/videre` | `aegea-dev/videre` | `34ca0e7` | Closest overall architecture: Rust CLI, SQLite library, dedup kinds, embeddings, zero-shot classify, HEIC/video handling |
| `source/open-clip-inference-rs` | `RuurdBijlsma/open-clip-inference-rs` | `ae9d82a` | `open_clip_inference` crate: OpenCLIP-compatible ONNX inference, `MobileCLIP2-S2/S3` HF models, local-dir loading, `ort 2.0.0-rc.15` |
| `source/vid-fp` | `Danielnara24/vid-fp` | `30b54d5` | Perceptual keyframe video fingerprints, re-encode/trim/clip detection, JSON/CSV reports |

Already present before this session:

| Repo | Upstream | Commit |
|---|---|---|
| `source/RustDupe` | `MasuRii/RustDupe` | `28ff5c6` |
| `source/synology-dedup-photos` | `LowLevelLogic/synology-dedup-photos` | `7900a8a` |

All clones are shallow (`--depth 1`) and excluded from git by `.gitignore` (`source/`).

#### 4. Key findings from new references

- **`videre` is the closest architectural match**:
  - `crates/videre-core/src/image_decode.rs`: orientation-aware decode, 64-bit dHash, stored 64x64 luma `PixelSignature`, MAD comparison.
  - `crates/videre/src/duplicates.rs`: explicit dedup kinds (`exact`, `resized`, `creation`, `similar`) with tested constants:
    - `RESIZED_MAX_BITS = 4`, `RESIZED_MAX_MAD = 0.5`, `ASPECT_TOLERANCE = 0.01`, `SIMILAR_MAX_BITS = 10`.
    - Same-size near pictures never group in `resized` (burst shots overlap).
  - `crates/videre-core/src/embeddings.rs`: per-model embedding database; default model `google/siglip2-base-patch16-224`; `EMBEDDABLE_EXTS` includes jpg/jpeg/png/gif/webp/bmp/tiff/heic/mov/mp4.
  - `crates/videre-ml/`: SigLIP2 via `candle` + `hf-hub`, batch clamping, zero-shot prompts with top-1/top-2 margin (`UNKNOWN_CATEGORY`), currently only 4 fixed categories.
  - `crates/videre-core/src/video_probe.rs` / `video_meta.rs`: in-house MP4/MOV box parser (no ffprobe dependency) for video track, dimensions, dates.
  - Weaknesses for sift: candle SigLIP2 model ~1.5 GB and heavier than MobileCLIP2; video frames rely on macOS QuickLook; large web gallery/MCP/face subsystems not needed.
- **`open-clip-inference-rs` matches the Phase 2 plan directly**:
  - `open_clip_inference` 0.5.0, `edition = "2024"`, `ort = "2.0.0-rc.15"`, `fast_image_resize` feature, `hf-hub` optional.
  - `VisionEmbedder` / `TextEmbedder` support `from_local_dir`.
  - Model benchmarks (upstream CPU measurements): MobileCLIP2-S2 ~75 ms vision / ~19 ms text (77.2% ImageNet zero-shot), S3 ~116 ms / ~35 ms (80.7%).
- **`czkawka_core`** covers exact dup, similar images with gradient/double-gradient hashes and configurable hash size, similar videos with `ffmpeg`/`ffprobe` frame windows + subclip detection. Heavy API but is the most complete algorithm reference.
- **`vid-fp`** solves harder video matching (re-encode, trim, clip inside longer video, letterbox/crop, mirrored, rotation flags) with cached fingerprints and JSON reports. Useful later if video dedup is extended beyond exact hashes.
- **`img-fp` / `hoshihash`** show how to catch crops/rotations/collages via local features and geometric verification; both are heavier than perceptual hashes and better suited as optional deep-match stages.
- **`rupphash`** has a clean PDQ implementation and multi-index hashing (`src/hamminghash.rs`, `MIHIndex`), so treat as algorithm reference only.
- Local toolchain check: `rustc 1.99.1`, `cargo 1.99.1`, `ffmpeg` and `ffprobe` present.

### Decisions recorded (from user)

2. **Platform:** Cross-platform (Linux, macOS, Windows), not Linux-only.
3. **Scale:** Open question; see below.
4. **Formats:** Support everything the source material contains, including HEIC and MOV. Do not restrict to a minimal JPEG/PNG set.
5. **UI:** Headless CLI + JSON output only for now. No TUI and no web dashboard.

### Open decisions

- **Archive scale:** current count and expected growth (thousands vs tens of thousands vs 100k+) to size index choice (linear scan vs BK-tree/MIH vs HNSW) and cache format.
- **Phase 1 reuse boundary:** build own crate with borrowed pieces (recommended) vs depend on `czkawka_core` directly.
- **Phase 2 model/runtime:** `MobileCLIP2-S2` vs `S3` benchmarked on the i5-8250U; `open_clip_inference` vs direct `ort`; candle-based SigLIP2 only if quality demands it.
- **Video embedding:** keyframe selection (1-3 frames via `ffmpeg`) and vector aggregation (mean vs max per label).
- **Category taxonomy:** user-defined labels and thresholds; whether to keep videre's fixed 4 classes as a coarse pre-pass.
- **Quarantine vs manifest:** exact JSON schema and whether `quarantine/` mirrors relative paths per scan root.
- **HEIC/RAW decoding:** dynamic `libheif` vs pure-Rust vs optional system decoder; RAW formats to accept.

### Next

- Iterate the plan with the user, then finalize the docs before writing code.

---

## 2026-12-24 (continued) — Scope Finalized

### User decisions
1. **Scale:** 3x current local volume, about 33,600 files; design headroom to 50,000. Decisions sized for that.
2. **Code reuse:** Copy from upstream references as needed, with attribution.
3. **Validation:** Test each phase batch by batch on the local archive; update docs as behavior is confirmed.
4. **Taxonomy:** User-supplied categories via an external `taxonomy.toml` (prompts and/or example images), generated by `sift taxonomy init` or authored by the user.
5. **Output:** Default `<out>/`, overridable via `--out`. **Copy/hardlink first; originals untouched.**

### Completed
- Rewrote and finalized all docs:
  - `00-index.md`: updated reading order and finalized status.
  - `01-scope.md`: finalized scope, scale (3x = ~33,600 files), output root, headless CLI+JSON.
  - `02-architecture.md`: catalog schema, output layout, safety rules, module reuse boundaries.
  - `03-constraints.md`: cross-platform, scale, supported formats (HEIC/MOV included), memory target.
  - `04-phase1-dedup.md`: exact funnel, near-dup constants from `videre`, keeper rules, copy/hardlink quarantine.
  - `05-phase2-semantic.md`: `MobileCLIP2-S2` candidate + S3 benchmark, ffmpeg keyframes, HNSW clustering, configurable taxonomy.
  - `06-references.md`: all 10 upstream repos with commits, and reuse boundaries.
  - `07-cli-and-config.md`: CLI commands, JSON envelope, taxonomy TOML schema, config resolution.
  - `08-execution-batches.md`: Batch 0–10 execution plan with gates.

### Decisions locked
- Own thin crate; borrow selected modules from upstream references with attribution.
- Cross-platform; primary target Linux on i5-8250U.
- Headless CLI + JSON only.
- Non-destructive: copy/hardlink to output; no originals touched.
- Default output root `<out>/`.
- Taxonomy is external config; no hard-coded final category list.
- Default model benchmark deferred to Batch 5 (`MobileCLIP2-S2` vs `S3`).

### Next
- Commit finalized docs, then start Batch 1 (crate scaffold, catalog, scan).

---

## 2026-12-24 — Batch 1: Crate Scaffold, Catalog, Scan

### Achieved
- Crate scaffold in `Cargo.toml`: `anyhow`, `blake3`, `clap` (derive), `rayon`, `rusqlite` (bundled), `serde`, `serde_json`, `walkdir`.
- `src/main.rs`: global flags `--out` (default `<out>`), `--catalog`, `--json`, `--jobs`; commands `scan <roots...>` and `status`; JSON envelope (`command`, `version`, `ok`, `errors`, `data`); errors on stderr; non-zero exit on fatal error.
- `src/catalog.rs`: SQLite catalog with WAL and in-place schema setup. Tables: `files`, `signatures`, `embeddings`, `classifications`, `journal`. Indexes on hash and size.
- `src/media.rs`: extension table; images `jpg jpeg png webp heic gif bmp tiff tif avif`; videos `mp4 mov mkv webm m4v`; unknown extensions skipped and counted.
- `src/scan.rs`: parallel directory walk (no symlink following), metadata capture, hardlink identity (`dev:ino` on Unix, volume+file index on Windows), full BLAKE3 hashing with 1 MiB buffer via `rayon`, cache reuse by path + size + mtime_ns, hardlink hash reuse. Per-file errors collected in JSON.
- Tests: extension classification; scan reuse, hardlink handling, and modified-file rehash.
- Updated docs: removed prefix-ferrule claim from `04-phase1-dedup.md` and Batch 1 notes (catalog needs full content hash for every file, so full BLAKE3 once is the efficient path); fixed `files` schema in `02-architecture.md`; updated Batch 1 status/gate in `08-execution-batches.md`; typo fix in `02-architecture.md`.

### Verification
- `cargo fmt`, `cargo clippy --all-targets -- -D warnings`, `cargo test`: clean, 2/2 tests pass.
- Real-archive subset gate: scanned 358 images, `hashed: 358`, `unique_hashes: 358`; `status` reported 358 files; rescan reported `reused: 358`, `hashed: 0`.
- Release build succeeded.

### Decisions
- Scan hashes every new file fully with BLAKE3; exact dedup uses cached hashes. Prefix hashing skipped to avoid extra reads since catalog needs a content hash anyway.
- `files.identity` stores cross-platform file identity to dedupe hardlink hashing.
- Dropped redundant `file_hashes` table; `files` carries path + hash + ext + kind.

### Next
- Commit Batch 1, then Batch 2: exact dedup plan (groups by hash, keeper rules, `manifests/dedup.plan.json`, no file changes).

---

## 2026-12-24 — Batch 2: Exact Dedup Plan

### Achieved
- `src/dedup.rs`: groups catalog rows by full BLAKE3 hash; groups with >= 2 files become `exact` groups. Keeper order: largest size, oldest `mtime_ns`, then smallest path. Copies sorted deterministically by that order. Repeated-path/hardlink rows share a hash and group as exact copies; no special skip needed because the copy list includes distinct paths.
- `Catalog::dedup_rows()`: reads image/video rows from catalog.
- CLI: `sift dedup plan [--kinds exact]`; default `--kinds exact`; non-`exact` kinds rejected with clear error for now.
- Writes `<out>/manifests/dedup.plan.json` with `kinds`, `groups` (`kind`, `hash`, `keeper`, `copies`), `files_in_groups`, `copies`, `bytes_reclaimable`; no media files touched.
- Tests: keeper ordering, unique/empty hashes ignored, duplicate groups counted.

### Verification
- `cargo fmt`, `cargo clippy --all-targets -- -D warnings`, `cargo test`: clean, 5/5 pass.
- Gate scan: `test-archive/subset-a` 1,087 files hashed, 0 exact duplicate groups (archive already hand-cleaned).
- Gate fixture: 2 identical copies + 1 unique image -> 1 group, keeper `a.jpg` (oldest), copy `b.jpg`, `bytes_reclaimable: 10`; no quarantine/output files created.
- `test-archive/` has no duplicates in subset-b (358) and subset-a (1,087); subset-d holds 6,385 files and subset-c 1,328, reserved for larger later checks.

### Decisions
- JSON manifest holds the plan directly (not wrapped in the CLI envelope); `--json` stdout uses the shared envelope.
- Keeper priority currently size -> oldest mtime -> path; resolution and EXIF tie-breaks arrive in Batch 3 when signatures/EXIF exist.

### Next
- Commit Batch 2, then Batch 3: perceptual signatures + near-duplicate plan (`resized`, `similar`, `creation`).

---

## 2026-12-24 — Batch 3: Perceptual Near-Duplicate Plan

### Achieved
- `src/signature.rs` (adapted from `videre`, ): orientation-aware decode (EXIF orientation, PNG eXIf fallback), 64-bit dHash, 64x64 luma signature, aspect, MAD. HEIC/HEIF/AVIF fallback to dynamic libheif.
- `src/heif.rs` (adapted from `img-fp`,  OR ): dynamic libheif loader via `libloading`, in-memory primary-image decode to RGB/RGBA. Missing library is a clear error, not a link dependency.
- Catalog: `signatures` table stores `hash`, `dhash`, `width`, `height`, `luma`. `Catalog::load_signatures`, `put_signatures`, `image_rows` added. Old signature rows are dropped (empty in practice; signatures are derived data).
- `src/dedup.rs` expanded:
  - `exact`: unchanged, over all media.
  - `creation`: Google Takeout names (`-edited`, `-EFFECTS`, `-SMILE`, optional `(1)` counter, extension case variants) in same folder, different hash; original kept.
  - `resized`: one canonical alive path per hash (exact keeper if hash has exact copies), skip creation edits and degenerate hashes; multi-index banding (5 slices x 13 bits) for threshold 4; confirms pair by different pixel count, aspect within 0.01, luma MAD <= 0.5; union-find components then each non-keeper re-verified against keeper; keeper order pixels desc, size desc, oldest mtime, path.
  - `similar`: multi-index banding for threshold 10 (11 slices), greedy pivot grouping by path, oldest mtime keeper; review-only, not counted in `copies`/`bytes_reclaimable`.
  - Signature computation on demand inside `dedup plan` (parallel via rayon, stored in catalog; decode failures in `plan.errors`).
  - CLI default kinds now `exact,creation,resized,similar`; `--kinds` accepts comma or space list; unknown kinds rejected. `Plan` manifest includes `errors` and per-group `review_only`.

### Verification
- `cargo fmt`, `cargo clippy --all-targets -- -D warnings`, `cargo test`: clean, 11/11 pass.
- Real subset gate (`<tmp>/sift-gate`, subset-a + subset-b, 1,445 files):
  - First full plan: ~82 s, 10 min user CPU (parallel decode), 0 errors.
  - Result: 1 `resized` group (`photo-a.jpg` keeper, `photo-b.webp` copy, 315 KB reclaimable), 77 `similar` review groups.
  - Cached rerun: 0.10 s, same 78 groups.
- Fixtures:
  - HEIC exact + creation: `a.HEIC` + `a-EFFECTS.HEIC` -> `creation` group, 0 decode errors (libheif decode worked).
  - Corrupt JPEG recorded in `plan.errors` with stage `signature`, non-fatal.

### Decisions
- Candidate search uses multi-index banding rather than BK-tree; faster, no extra dependency, matches `videre`.
- `similar` groups are review-only and excluded from removable copy counts and reclaimable bytes.
- Perceptual groups operate on canonical paths per hash to avoid double-listing exact duplicates as quarantine copies.

### Next
- Commit Batch 3, then Batch 4: dedup apply (copy/hardlink losers into `_quarantine/`, journal, idempotency).

---

## 2026-12-24 — Batch 4: Dedup Apply

### Achieved
- Catalog: `roots` table (`id`, `path`). `scan` calls `add_roots`; root id is sanitized basename + first 8 hex of blake3(canonical root path). Methods `roots`, `append_journal` added.
- `src/apply.rs`:
  - Loads catalog roots, matches source path by longest root prefix, builds mirrored destination `_quarantine/<kind>/<root-id>/<relpath>`.
  - Skips `review_only` groups (`similar`).
  - Places via `hard_link` first; fallback copy to `.sift-tmp-<pid>` in destination dir then rename. Records action `hardlinked` or `copied`.
  - Existing destination: compares size + blake3; identical -> `skipped_exists`; different -> conflict error, never overwritten.
  - Missing source / unmatched root / copy errors collected as `ApplyError`, run continues.
  - Writes `manifests/dedup.apply.json`; appends one line per placed copy to `manifests/journal.jsonl` and inserts into catalog `journal`.
- CLI: `sift dedup apply [--plan FILE]`, default plan `manifests/dedup.plan.json`. Failed copies surface in envelope `ok: false` + errors.
- `dedup::Plan` and related structs now `Deserialize` for reading plan manifests; `review_only` defaults false.
- Tests: apply quarantine + idempotent rerun + conflict preservation + journal; `similar` ignored. Total 13 tests.

### Verification
- `cargo fmt`, `cargo clippy --all-targets -- -D warnings`, `cargo test`: clean, 13/13 pass.
- Real subset gate (gate catalog subset-a + subset-b, 1,445 files):
  - Rescan reused 1,445, hashed 0, roots registered: `root-a`, `root-b`.
  - Apply: 1 group, 1 placed (cross-device copy fallback to `<tmp>`, hardlink failed as expected), 315,024 bytes, 0 errors.
  - Quarantine path: `_quarantine/resized/root-a/photo-b.webp`.
  - Original still present, content byte-identical (`cmp`), mtime unchanged (2026-12-23 11:28:34).
  - Journal has 1 line; catalog `journal` count 1.
  - Rerun apply: 1 skipped, 0 placed, 0 conflicts; journal still 1 line.
- Conflict and hardlink/copy idempotency covered by unit test (destination replaced with different bytes -> conflict, original untouched).

### Decisions
- Hardlink first, copy fallback; filesystem difference automatically selects copy.
- `roots` table required for mirrored quarantine paths; unmatched paths are errors rather than guessed roots.
- Apply manifest lists per-item actions/statuses; JSONL plus SQLite journal both written.
- Review-only `similar` groups never applied.

### Next
- Commit Batch 4, then Batch 5: embedding model fetch (`MobileCLIP2-S2` via `open_clip_inference`), image embedding with checkpoints, S2 vs S3 benchmark.

---

## 2026-12-24 — Batch 5: Embedding Model Pipeline

### Achieved
- Dependencies added: `open_clip_inference` 0.5 (default features off; `download-binaries`, `copy-dylibs`, `fast_image_resize`), `hf-hub` 1 with `blocking` feature (fetch only), `half`, `ndarray`.
- `src/models.rs`:
  - `default_model = RuteNL/MobileCLIP2-S2-OpenCLIP-ONNX`.
  - `fetch`: sync HF Hub download of `MODEL_FILES` (9 files: configs, tokenizer, text/visual ONNX + `.data`), atomic copy to `<model_dir>/<model_id>`, size-based idempotency, verifies with `verify_model_dir`.
  - `ensure_model`: local-only verification; clear error tells user to run `sift models fetch`.
- `src/embed.rs`:
  - Pending unique image content hashes not yet embedded under `model_id`; excludes videos; deterministic order by path.
  - Per batch: parallel decode via `signature::load_image` (incl. HEIC libheif), batched `VisionEmbedder::embed_images`, L2 normalize each row, f16 store in SQLite after each batch (checkpoint/resume).
  - Decode/inference failures collected in `embed.errors`, other images continue.
- Catalog: `embeddings.dtype` column default `f16`; embeddings table recreated (was empty). Added `pending_images`, `image_hash_count`, `embedding_count`, `put_embeddings`.
- `src/signature.rs`: extracted `load_image` shared by signatures and embeddings.
- CLI:
  - Global `--model-dir` (default `<out>/.sift/models`).
  - `sift models fetch [--model ID]`.
  - `sift embed [--model ID] [--limit N] [--batch-size N=8]`.
- Docs updated: `05-phase2-semantic.md` benchmark + locked S2 default; `07-cli-and-config.md` flags/commands; `02-architecture.md` embeddings dtype; `08-execution-batches.md` gate.

### Verification
- `cargo fmt`, `cargo clippy --all-targets -- -D warnings`, `cargo test`: clean, 14/14 pass.
- Model fetch (local gate, model dir under `<tmp>`):
  - S2: 9 files, 404,816,488 bytes, ~69 s.
  - S3: 9 files, 1,002,585,794 bytes, ~3m14s.
- Embedding benchmark on i5-8250U, 100 images, batch 8, 0 failed:
  - S2: 24,105 ms (~0.24 s/image, ~10 min user CPU).
  - S3: 35,148 ms (~0.35 s/image, ~2 min user CPU).
  - S2 locked default: faster, 2.5x smaller; S3 available via `--model`.
- Cache reuse: after S2 sample, `embedding_count = 100`, `pending = 1345`; rerun `--limit 0` returned in 0.011 s with `attempted: 0`, `batches: 0` (no model load, no network).
- Normal `embed` path uses `VisionEmbedder::from_local_dir` only; network code exists only in `models fetch`.

### Decisions
- S2 default model; S3 optional.
- f16 storage per docs; L2 normalization applied defensively after ONNX output.
- `models fetch` downloads all 9 files including text tower files even though vision-only embedding uses `visual.onnx`; text model needed in Batch 8 classification.
- Per-content-hash embeddings: exact duplicate paths share one vector; `pending_images` picks MIN(path) representative.
- No auto retry of failed decodes; errors recorded, re-run will attempt missing hashes again.

### Next
- Commit Batch 5, then Batch 6: video keyframes (`ffprobe`/`ffmpeg`, 1-3 frames) and embedding integration, per-frame + mean/max vectors.

---

## 2026-12-24 — Batch 6: Video Keyframes and Embedding

### Achieved
- `src/video.rs`:
  - `frame_positions`: `< 3.0 s` -> `[0.5]`; otherwise `[0.2, 0.5, 0.8]`.
  - `duration_secs`: `ffprobe -show_entries format=duration`; fallback MP4/MOV `moov/mvhd` parser (`scan_boxes`, v0/v1 mvhd) reading top-level and moov child boxes with seek; handles 64-bit/zero box sizes.
  - `extract_frames`: ffmpeg per frame at timestamp `pos * duration`, filter `scale=S:S:force_original_aspect_ratio=increase,crop=S:S` matching open_clip preprocessing; frames cached by content hash and size at `<frames_dir>/<hash>/<idx>-<size>.jpg`; reuses existing non-empty cache files.
  - Unit tests: frame positions, mvhd v0/v1 parsing.
- Catalog: `frame_embeddings (model_id, hash, frame_idx, ts_ms, dim, dtype, vector)`. Added `pending_media`, `media_hash_count`, `put_frame_embeddings` (replaces frame rows per model/hash).
- `src/embed.rs`:
  - Uses `pending_media` (images + videos), `media_hash_count`.
  - `EmbedOptions` gained `frames_dir` (`<out>/.sift/frames`).
  - Per batch: parallel decode/extraction across chunk items; videos extract keyframes at model input size (read from `embedder.config.model_cfg.vision_cfg.image_size`, 256 for S2); frames flattened into one `embed_images` batch.
  - Images: single vector stored in `embeddings`. Videos: per-frame vectors stored in `frame_embeddings`; mean frame vector (re-normalized) stored in `embeddings`. Frame rows inserted before mean embedding row for crash safety.
  - Report adds `total_media`, `images_embedded`, `videos_embedded`, `frames_embedded`; errors stage `video` for extraction/corrupt.
- CLI embed report updated; no new flags.

### Verification
- `cargo fmt`, `cargo clippy --all-targets -- -D warnings`, `cargo test`: clean, 18/18 pass.
- Gate fixture (two real videos copied under `<tmp>/sift-b6`):
  - short mp4 (~2.3 s) -> 1 frame at 1150 ms; mov (~25 s) -> 3 frames at 3753/9382/15011 ms.
  - `embedded: 2` (0 images, 2 videos, 4 frames), `failed: 0`, elapsed 1727 ms inclusive model load (~0.6 s/model load + extraction/inference).
  - Catalog: `embeddings` 2 rows (512-dim f16 = 1024 bytes), `frame_embeddings` 4 rows; cached frames: `.sift/frames/<hash>/0-256.jpg` etc.
  - Corrupt `bad.mp4` added: pending 1, embedded 0, failed 1, envelope `ok: false`, error stage `video` (ffprobe + mvhd fallback both failed); previously embedded videos not re-embedded.
- Unit tests cover pending_media mixed image/video, mean vector normalization, mvhd parse, short/long positions.

### Decisions
- Frame cache key includes model size in filename (`<idx>-<size>.jpg`) so different model input sizes do not reuse mismatched crops.
- Mean vector (re-normalized) is the canonical row in `embeddings`; per-frame vectors kept for per-label max cosine in Batch 8.
- Corrupt videos remain pending; no permanent error table yet (shortcut: repeated retries until source fixed/removed).
- Rotation metadata: ffmpeg applies display matrix automatically in normal builds; not separately verified on a rotated sample in this batch.

### Next
- Commit Batch 6, then Batch 7: `usearch` HNSW index and mutual-neighbor visual clustering, `_review/clusters/` output.

---

## 2026-12-24 — Batch 7: HNSW Index and Visual Clusters

### Achieved
- Added `usearch = "2"` (2.26.6, ).
- Catalog: `load_embeddings(model_id)` decodes f16 BLOBs to f32 ordered by hash; `paths_by_hash()` maps hash -> sorted paths for all media.
- `src/apply.rs`: `locate` and `place` exposed `pub(crate)` for reuse.
- `src/cluster.rs`:
  - HNSW index (`IndexOptions`: dims from embeddings, `MetricKind::Cos`, `ScalarKind::F16`, connectivity 16, `multi=false`), reserve + add all vectors; saved to `<out>/.sift/hnsw-<sanitized-model>.usearch`.
  - Per vector: HNSW search `min(k+1, n)`, exclude self, keep up to `k` neighbors with cosine dot >= threshold.
  - Mutual edges only (`j in knn[i]` and `i in knn[j]`), union-find components; singletons counted not emitted.
  - Cluster id: `cluster-` + blake3(sorted hashes)[..12]; members sorted by hash; representative = member with highest average cosine to others; `mean_similarity` = mean pairwise cosine; member JSON includes hash + all paths.
  - Copies/hardlinks all member paths into `_review/clusters/<id>/<root-id>/<rel>`; existing dst skipped; missing/unmatched paths recorded in `errors`.
  - Writes `manifests/cluster.json`; report includes vectors/k/threshold/clusters/clustered_vectors/singletons/copied/hardlinked/skipped/index_path/elapsed_ms/errors.
- CLI: `sift cluster [--model ID] [--threshold 0.80] [--k 10]`; errors mapped into envelope; fatal when model has no embeddings or invalid threshold/k.
- Tests: mutual-neighbor grouping separates two groups + singleton; non-mutual bridge blocked; cluster id stable. Total 21 tests.

### Verification
- `cargo fmt`, `cargo clippy --all-targets -- -D warnings`, `cargo test`: clean, 21/21 pass.
- Gate on gate catalog (100 S2 image embeddings):
  - First run: 496 ms; 8 clusters, 40 clustered vectors, 60 singletons, 40 copied (cross-device copy fallback), 0 errors; index saved 115 KB.
  - Sample largest cluster: 25 members, mean similarity 0.782, representative `.../rep.jpg`.
  - `_review/clusters/<id>/root-a/...` files present.
  - Rerun: 8 clusters, 0 copied, 0 hardlinked, 40 skipped, 0 errors; manifest updated.
- Note: 34k scale not tested in this batch; index build estimated quickly (<~1 min) given 100 vectors took ms; memory ~35 MB vectors + graph overhead.

### Decisions
- Threshold/k defaults `0.80` / `10` from docs; tune in Batch 8 after seeing real results.
- Index saved but not loaded yet; cluster always rebuilds from catalog embeddings. `shortcut: no incremental HNSW persistence`, upgrade when warm-start matters.
- Mutual kNN edge graph as documented; mean similarity uses exact pairwise cosine within each cluster (not sampled).
- Cluster output copies/hardlinks member files without journal (journal/undo finalized in Batch 9).

### Next
- Commit Batch 7, then Batch 8: TOML taxonomy, prompt/prototype classification with threshold+margin, `taxonomy init`.

---

## 2026-12-24 — Batch 8: Taxonomy and Classification

### Achieved
- Added `toml = "0.8"`.
- `src/taxonomy.rs`:
  - `Taxonomy`/`Category` structs; strict parser (`deny_unknown_fields`, `description` allowed), `version = 1`, `[[categories]]`.
  - Validation: non-empty unique names, reserved `unknown` rejected, unique safe output folder names, prompts/examples required, threshold/margin/prompt_weight finite in 0..1, duplicate output rejected, unknown keys rejected.
  - `taxonomy init --file FILE [--force]` writes starter taxonomy (6 generic categories, 12 prompts); `--file` used because global `--out` collides with subcommand `--out`.
  - Taxonomy hash = blake3 of file bytes.
- Catalog: `text_embeddings` (prompt cache) and `prototype_embeddings` (example centroid cache); helpers `get_embedding`, `load_frame_embeddings`, `load_text_embeddings`, `put_text_embeddings`, `get_prototype`, `put_prototype`, `pending_classifications`, `put_classifications`, `classification_count`, `load_classifications`; `file_hash` made public; f16 encode/decode helpers.
- `src/embed.rs`: `embed_files(model_id, model_base, frames_dir, paths)` embeds arbitrary example images/videos (video keyframes cached, mean vector per file).
- `src/classify.rs`:
  - Prompt embeddings cached by `(model_id, blake3(text))`; only missing prompts load `TextEmbedder`; normalized.
  - Example prototypes: collect files recursively, cache key from sorted path/size/mtime, reuse catalog embeddings by content hash when present, else `embed_files`; centroid mean normalized; cached.
  - Modes: prompts (max prompt cosine), examples (centroid cosine), blended (`prompt_weight` default 0.5).
  - Scores -> logits via `model_config.json` `logit_scale`/`logit_bias`; softmax across categories (sigmoid if configured); accept top if `top_prob >= threshold` and `top_prob - second_prob >= margin`, else `unknown` source `threshold`.
  - Video hashes use `frame_embeddings` max cosine per category; images use mean embedding.
  - Pending checkpoints every 256 hashes; manifest `manifests/classify.json` contains full current items + counts + stats + errors.
- CLI: `sift taxonomy init [--file FILE] [--force]`, `sift classify --taxonomy FILE [--model ID]`.
- Tests: taxonomy validation cases, starter valid, decision threshold/margin, softmax/sigmoid, end-to-end with cached prompt vectors + video frame-max path. Total 27 tests.

### Verification
- `cargo fmt`, `cargo clippy --all-targets -- -D warnings`, `cargo test`: clean, 27/27 pass.
- Gate starter taxonomy on 100 S2 image embeddings:
  - First run: 1.34 s, 100 classified, 0 errors, 2 unknown; counts across 6 categories; 12 text embeddings cached.
  - Rerun: 0.007 s, pending 0, already 100, counts and 100 items preserved.
- Gate examples/blended taxonomy (2 example images, 3 categories):
  - 0.49 s, 100 classified, 0 errors, 2 unknown; prototype cache row reused across two categories sharing examples; blended path executed.
- Unit test covers video frame-max overriding mean vector.

### Decisions
- Softmax probability scale used for threshold/margin (matches default 0.25/0.05); raw cosine not used for decision.
- Unknown stored as category `unknown` with source `threshold`; accepted items store mode (`prompts`/`examples`/`blended`).
- Prototype cache key includes example file paths/sizes/mtimes; catalog embeddings reused by content hash when examples are already indexed.
- `taxonomy init` flag renamed `--file` to avoid clap collision with global `--out`; docs updated.
- Threshold/margin defaults remain 0.25/0.05; labeled-sample comparison and tuning still open (gate used generic taxonomy, not user-labeled categories).

### Next
- Commit Batch 8, then Batch 9: organize output into `sorted/<category>/` + `_review/unknown/`, journal/undo, attribution, final reports.

---

## 2026-12-24 — Batch 9: Organize, Journal, Undo, and Reports

### Achieved
- `src/apply.rs`: extracted shared `record_journal(cat, out, op, kind, src, dst, hash, status)` writing both catalog `journal` and `manifests/journal.jsonl`; apply uses it. `locate`/`place` already shared.
- `src/cluster.rs`: every newly placed cluster copy now journaled (`cluster:<id>`, kind `cluster`, member hash).
- `src/organize.rs`:
  - `sift organize --taxonomy FILE [--model ID] [--apply]`; dry-run default writes `manifests/organize.json` (`applied: false`) with planned items, no files/journal.
  - `--apply`: copies/hardlinks classified media to `sorted/<output>/<root-id>/<rel>` and `_review/unknown/<root-id>/<rel>`; skips existing; journals `organize:<category>`; manifest includes counts/items/errors.
  - Unknown category count, category lookup from taxonomy, missing root/source/category errors non-fatal.
- `src/undo.rs`:
  - Reads catalog journal entries with status ok and ops `quarantine:*`, `organize:*`, `cluster:*` (newest first).
  - Resolves dst, refuses paths outside canonical `--out`, refuses non-files and paths equal to source, removes file, prunes empty parent dirs up to out root, appends `undo` journal entries.
  - Report `removed`, `skipped`, `errors`, `elapsed_ms`.
- Catalog: `journal_entries()` returning `JournalEntry { op, src, dst, hash }`.
- Manifests: `embed` now writes `manifests/embed.json` (including early no-pending return); `scan` writes `manifests/scan.json` with report+errors. Cluster/classify/organize already write manifests.
- CLI: `organize` and `undo` commands; embed options carry `out`.
- Tests: undo removes only sift-created copies, leaves originals, second undo skips; total 28 tests.

### Verification
- `cargo fmt`, `cargo clippy --all-targets -- -D warnings`, `cargo test`: clean, 28/28 pass.
- Gate on gate catalog (100 classified S2 images, starter taxonomy):
  - Dry-run: `applied: false`, 100 classified hashes (2 unknown), 100 planned files, 0 placed, 0 errors.
  - Source checksums: 100 unique source paths hashed with sha256 before apply.
  - Apply: 100 placed (100 copied cross-device, 0 hardlinked), 0 skipped, 0 errors; 98 files under `sorted/`, 2 under `_review/unknown/`; journal `organize:*` rows = 100.
  - `sha256sum -c` all 100 source files OK after apply.
  - Rerun apply: 0 placed, 100 skipped, 0 errors.
  - Undo: removed 101 journaled files (100 organize + 1 quarantine), 0 skipped, 0 errors; `sorted/` and `_quarantine/` removed; source checksums still OK; journal has 101 `undo` rows.
  - Note: 40 cluster copies created in Batch 7 were before cluster journaling existed, so undo left them; new cluster runs journal copies.
- `embed --limit 0` wrote `manifests/embed.json`; manifests directory contains classify/cluster/dedup.apply/dedup.plan/embed/journal/organize.

### Decisions
- Organize is dry-run by default; `--apply` required to write files/journal.
- Output mirrors `<root-id>/<rel>` under category/unknown to avoid cross-root collisions.
- Undo only removes journaled sift-created files inside `--out`; never deletes originals; empty dirs pruned.
- Cluster journaling added now; old unjournaled cluster outputs are not undoable.
- Scan manifest wraps `{report, errors}`; other manifests hold their report directly.

### Next
- Commit Batch 9, then Batch 10: full archive run with checkpoints, timings, failure counts, final docs/CLI help, sign-off.

---

## 2026-12-24 — Batch 10: Full Archive Run and Wrap-Up

### Changes before full run
- `src/organize.rs`: loads `manifests/dedup.plan.json` when present and skips removable dedup copies (`skipped_dedup`) so only unique media is sorted; report/main updated.
- `src/cluster.rs`: replaced connected-components mutual graph with greedy BFS over mutual edges requiring candidate cosine >= threshold to both seed and running centroid. Initial full run produced a 2,831-member chained cluster; tightened algorithm final run max cluster 180, mean similarity 0.84.
- Docs/README refreshed to current pipeline/defaults; `docs/07-cli-and-config.md` manifests section; docs/03 S2 default locked; docs/06 used crates; `src/main.rs` embed help text.

### Full archive run (source `test-archive/`, output `<out>/`)
- Source: 10,136 files, 38 GB, 9,159 images + 977 videos; 0 unsupported, 0 hardlinks, 10,136 unique content hashes.
- Model: copied S2 local model dir (9 files, 405 MB) into `<out>/.sift/models/RuteNL/MobileCLIP2-S2-OpenCLIP-ONNX`.
- `scan`: 1m32s, 10,136 hashed, 0 reused, 0 errors.
- `dedup plan` (all kinds): 6m45s, 9,159 image signatures decoded, 0 errors; 5 `resized` groups (5 removable copies, 599,542 bytes), 670 `similar` review-only groups, 0 exact/creation groups.
- `dedup apply`: 0.02s, 5 placed (hardlinked same filesystem), 0 skipped/conflicts/errors; `_quarantine/resized/clean-3a026f31/...`.
- `embed --batch-size 16`: 41m40s wall, 2h50m user CPU, 5m5s sys; 634 batches; 10,136 embedded (9,159 images, 977 videos), 2,921 frames, 0 failed; catalog 65 MB, WAL 4.1 MB. During run: RSS 2.45 GB, peak VmHWM 8.69 GB, 352% CPU, 12 threads. No live progress output; JSON written only at end.
- Cluster tuning: first full run 10.4s produced 654 clusters, 6,084 hardlinked, but a 2,831-member cluster (mean similarity 0.485) from chaining. Used `undo` (removed 6,089 created files), reapplied dedup, changed algorithm; second run produced 562-max still chained; undo (5,936), reapplied; final run 4.6s: 1,166 clusters, 5,727 clustered, 4,409 singletons, max 180 (mean 0.844), 5,727 hardlinked, 0 errors. Index 10 MB range.
- `taxonomy init --file <out>/taxonomy.toml`: starter taxonomy (6 categories, 12 prompts).
- `classify`: 1.7s, 10,136 classified, 277 unknown, 0 errors. Counts: documents 238, food 157, memes 3,075, people 4,645, scenery 102, screenshots 1,642, unknown 277.
- `organize` dry-run: 10,136 classified hashes (277 unknown), 10,131 planned files, 5 dedup copies skipped, 0 placed, 0 errors.
- `organize --apply`: 1.37s, 10,131 placed (hardlinked same filesystem), 0 copied/skipped/errors, 5 dedup skipped. Output: `sorted/` 9,854 files, `_review/unknown/` 277, `_review/clusters/` 5,727, `_quarantine/` 5. Manifest/journal present:
  - `manifests/{scan,dedup.plan,dedup.apply,embed,cluster,classify,organize}.json`, `journal.jsonl`.
- Source verification: sha256 of all 10,131 organized source paths recorded before apply; `sha256sum -c` all OK after apply. Source paths with spaces handled via NUL-delimited manifest extraction; initial xargs whitespace split failed only the checksum step, not apply.
- `undo` tested on full archive tuning runs: removed only journaled outputs, originals intact.

### Known gaps / follow-ups
- Live progress: embed/dedup plan/cluster/classify print only at end; no stderr progress bar/log, no progress manifest until finish, `sift status` lacks embedding/classification counts.
- Memory spikes: peak 8.69 GB during embed on 16 GB machine. Likely variable flattened frame batch (up to 48 frames at batch-size 16), parallel full-res image decodes, ORT allocator high-water mark. Proposed: cap frames per ONNX batch, bound decode/extraction concurrency, pre-resize decoded images, tune ORT memory pattern/arena; benchmark safe defaults.
- Taxonomy is starter generic categories; user should edit `taxonomy.toml` and rerun classify/organize (new taxonomy hash reclassifies; old `sorted/` dirs remain unless undone or new out).
- `similar` 670 groups are review-only, not applied to quarantine.

### Verification
- `cargo fmt`, `cargo clippy --all-targets -- -D warnings`, `cargo test`: 28/28 pass (before full run final docs edits; no code changes after last release build except docs).
- Full output tree/build verified; user sign-off pending.

### Next
- Commit Batch 10. Follow-up iteration: progress reporting + bounded memory, then user taxonomy tuning and optional `similar` review workflow.

---

## 2026-12-24 — Batch 11: Live Progress Visualization

### Achieved
- Added `indicatif = "0.17"`.
- `src/progress.rs`: `Progress` handle with modes `auto|always|never`; TTY bar on stderr, plain lines (phase changes + every 10s) when non-TTY/forced without TTY, silent for never; phase/done/total/unit/rate/ETA/frames/failed/RSS; atomic throttled `<out>/.sift/progress.json` (~2s or phase changes); cleanup on finish/Drop; Linux RSS from `/proc/self/statm`.
- `src/main.rs`: global `--progress` flag; status expanded to `StatusData { catalog: Stats, progress }`, showing media hashes, roots, per-model embeddings/frames/pending, per-taxonomy/model classifications (done/unknown), active job state; fixed percent/rate/eta/rss formatting.
- `src/catalog.rs`: `Stats`/`ModelStat`/`ClassificationStat` queries added.
- Wired progress into `scan`, `dedup plan` (signatures), `dedup apply`, `embed` (media + frames/failed per batch), `cluster` (index/search/copy), `classify` (prompts/prototypes/classify), `organize` (plan/apply paths), `models fetch`, `undo`.
- Progress output never touches stdout; JSON/human final output unchanged.
- Tests: progress never no state; always writes/removes state + in-memory counters; throttle behavior; all command tests use `Progress::noop()`. Total 31 tests.

### Verification
- `cargo fmt`, `cargo clippy --all-targets -- -D warnings`, `cargo test`: clean, 31/31 pass.
- Fixture scan `--progress always --json`: stdout valid JSON, stderr plain lines `scan: walk ...`, `scan: hash 0/2 ...`; progress file removed after finish.
- `--progress never`: empty stderr and no progress file.
- Real gate embed (`--limit 100 --batch-size 8 --progress always` on gate catalog):
  - Live `<out>/.sift/progress.json` mid-run: `command: embed, phase: embed, done: 0, total: 100, unit: media, rss_bytes: 241922048`.
  - stderr plain lines: `embed: embed 0/100 media 0.0/s rss 230MB`, `embed: embed 56/100 media 5.2/s eta 9s rss 543MB`.
  - stdout JSON valid: 100 embedded, 0 failed, 13 batches.
  - Progress file removed at finish.
- `sift status` while embed ran showed embeddings per model + classifications + active job; format corrected and rebuilt.
- Gate catalog state: S2 450 done/995 pending, S3 100 done/1345 pending; classifications 2 taxonomies each 100 done, 2 unknown.

### Notes
- Memory spike bounding (frame batch cap, decode concurrency, pre-resize, ORT memory tuning) remains separate follow-up.
- Progress file is best-effort; write failures ignored so commands never fail due to progress I/O.
- `Progress::noop` is test-only (`#[cfg(test)]`).

### Next
- Commit Batch 11; optional follow-up: memory bounds for embed, labeled taxonomy tuning, similar-review workflow.

---

## 2026-12-24 — Batch 12: Packaging and Cross-Platform Readiness

### Achieved
- Default paths:
  - Added `directories = "6"`, clap `env` feature.
  - `src/main.rs`: `out: Option<PathBuf>` with `SIFT_OUT`; default platform `UserDirs::picture_dir()/sift-archive` (fallback `home/Pictures/sift-archive`, then `ProjectDirs.data_dir()/sift-archive`, then `sift-archive`).
  - `model_dir: Option<PathBuf>` with `SIFT_MODEL_DIR`; default platform cache `sift/models`, with legacy `<out>/.sift/models` fallback when present.
  - Removed hardcoded personal default from clap help.
- Scrubbed personal paths/test filenames from tracked README/docs/WORKLOG; genericized archive/subset/photo references; `authors = ["sift contributors"]`; kept public project repository URL.
- README restructured: Installation (prebuilt/cargo/source, Linux/macOS/Windows, ffmpeg requirements), Pipeline using default output, cache note, output layout.
- Packaging scripts:
  - `install.sh`: `--prefix`/`PREFIX`, `/usr/local` if writable else `~/.local`, sudo-safe build/install flow, PATH note, macOS-compatible.
  - `install.ps1`: PowerShell build + install `sift.exe` to `%LOCALAPPDATA%\Programs\sift\bin`, PATH note.
  - `scripts/package.sh`: builds host release archive `sift-<ver>-<target>.tar.gz` with binary + README/ACKNOWLEDGEMENTS/install scripts + sha256.
  - `scripts/release.sh`: portable awk version bump (no GNU sed -i), adds `cargo fmt --check` + clippy gate.
- CI/packaging workflows:
  - `.github/workflows/ci.yml`: Ubuntu/macOS/Windows matrix: fmt, clippy `-D warnings`, test, release build.
  - `.github/workflows/release.yml`: tag/dispatch builds Unix tar.gz and Windows zip + sha256, uploads artifacts, attaches to GitHub release.
- Cargo metadata: `exclude = ["source/**", ".github/**", "dist/**"]`, neutral author, env support.
- Docs updated: README, docs/01,02,03,07,08, `WORKLOG.md`; Config Resolution now documents env/platform defaults instead of unimplemented `--config`.

### Verification
- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`: clean, 31/31 pass.
- `sift --help`: default shown as platform `Pictures/sift-archive`; model dir platform cache + legacy fallback; no personal path.
- `SIFT_OUT=<tmp> sift status --json`: created catalog in temp out, valid JSON.
- Existing local archive compatibility via `--out` and legacy model dir fallback preserved in code.
- `./install.sh --prefix <tmp>`: built release, installed `sift` binary, ran `--version` = 0.1.0.
- `scripts/package.sh`: produced tar.gz + `.sha256`, checksum verified; tested on Linux x86_64.
- `cargo package --list --allow-dirty`: no `source/`, `dist/`, or personal paths; contains source, docs, scripts, installers.
- CI/release workflows added; Windows/macOS jobs not run locally.

### Decisions
- Default output name `sift-archive` under platform pictures dir; never a hardcoded absolute personal path.
- Model cache decoupled from archive output; legacy fallback avoids breaking existing archives.
- Public repository URL retained in Cargo metadata/README; author field neutral.
- `ffmpeg`/`ffprobe` remain external runtime dependencies; optional system `libheif`.

### Next
- Push commit; CI matrix verifies Windows/macOS builds; optional memory-bound follow-up remains.

---

## 2026-12-24 — Batch 13: Safety Hardening

### Achieved
- Added `src/fsutil.rs`: `resolve_existing`, `sync_file`/`sync_dir`, `tmp_path` (`.sift-tmp-<pid>-<seq>`), `is_tmp_name`, `atomic_write`, `copy_to_new_tmp`, `copy_create_new`, `place_no_replace`, `ensure_out_outside_roots`.
- `apply::place` now uses `fsutil::place_no_replace`: hardlink first; copy fallback writes synced temp, fsyncs, links into place without overwrite; if hardlinks are unsupported, falls back to exclusive `create_new` copy; failures remove temp/partial dst. Parent dir fsynced.
- Adds `journal.op_id`; catalog uses `synchronous=FULL` and 10s busy timeout. New catalog helpers: `insert_journal`, `set_journal_status`, `journal_intents`; `journal_entries` returns id/op_id/op/src/dst/hash for `status='ok'`.
- Durable intent journal: `apply::journal_start` commits an `intent` row before placement; `apply::journal_finish` sets `ok`/`failed` and appends the JSONL line (`op_id`, content hash, status). Applied in `apply`, `organize`, `cluster`, and `undo`; sources' real blake3 content hash is journaled instead of dedup group hash.
- Startup `apply::reconcile` called in `main` after catalog open: adopts in-output intents whose file still matches the journaled hash, marks missing/changed intents `failed`, removes orphan `.sift-tmp-*` files under `--out`.
- `undo` verifies the journaled blake3 hash before every removal; replaced or recreated files return `stage: modified` and stay on disk; journaled intent before unlink.
- All manifests (`scan`, `dedup.plan`, `dedup.apply`, `embed`, `cluster`, `classify`, `organize`) written with `atomic_write` (temp + fsync + rename + parent fsync). Video frame cache writes hidden temp, fsyncs, renames.
- `--out` inside/overlapping a scan root rejected for `scan`, `dedup apply`, `embed`, `cluster`, `classify`, `organize`; `scan` also filters the output directory from walks (`scan_with_out`).
- Docs: write-path safety table in `docs/02-architecture.md`; safety rules in `03-constraints.md`; journal fields/behavior in `07-cli-and-config.md`; batch recorded in `08-execution-batches.md`.

### Verification
- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`: clean, 45/45 pass.
- New tests: atomic write, no-overwrite placement, concurrent placement single winner, failed copy temp/dst cleanup, read-only destination failure cleanup, out/root overlap rejection, crashed-intent adoption + orphan temp cleanup, missing/changed intent failure, journal content hash + op_id, undo replaced file, undo recreated file at old path, scan out-tree exclusion, symlink skip; existing hardlink cache and conflict tests still pass.

### Decisions
- SQLite journal is the source of truth; `journal.jsonl` is an audit sink appended after status commit.
- Undo refuses hardlinked copies if content changed (e.g. user edited a linked copy), even though unlinking would be safe; conservative hash check wins.
- Full-disk ENOSPC was approximated by read-only destination and failed-copy cleanup tests, not real ENOSPC injection.
- Model cache writes remain best-effort temp+rename since they are regenerable; not user data.

### Next

---

## 2026-12-24 — Batch 15: Measured Dedup Accuracy

### Achieved
- Added `src/eval.rs` + `sift eval --set <DIR>`: reads `<set>/labels.json` (`items[]`: `id`, `kind`, `files`; singleton/unlabeled files are negatives), validates files exist inside set, scans in a temporary catalog (no pollution of archive catalog), runs full dedup plan, computes pair-level metrics per truth kind (positive/detected/missed/miss rate) and per predicted kind (groups/pairs/TP/FP/precision/false-positive rate), plus examples, overall metrics, and writes `<out>/manifests/eval.json` atomically. JSON envelope supported.
- Added `scripts/make_eval_set.py`: deterministic synthetic labeled set (110 files, 58 items) covering exact copies, Takeout creation edits, resized images, similar (recompress + screenshot chrome), burst hard negatives (half different resolution), and video re-encode pairs. Requires Pillow + ffmpeg/libx264.
- Published `docs/09-eval.md` with format, set composition, commands, results, tuning notes, JSON fields, limitations.
- Tuned `dedup::similar_max_bits` from 10 to 12 based on measurements; `resized` constants unchanged.
- Docs updated: `00-index`, `04` (similar <=12), `07` (eval command/manifest), `08` (Batch 15 done), `roadmap` (eval row + Phase 2 progress), `WORKLOG`.

### Verification
- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`: clean, 51/51 pass (3 new eval tests: scoring exact, miss report, bad labels rejected).
- `python3 scripts/make_eval_set.py --out /tmp/sift-eval`: 110 files / 58 items, 7.7 s.
- `sift eval --set /tmp/sift-eval` after tuning: 62 positive pairs, 5,933 negative pairs; applied kinds exact/creation/resized 10/10 detected, 0 FP, 100% precision; similar 30/30 detected, 47 pairs, 40 TP, 7 FP (burst negatives; review-only), precision 85.11%, FP rate 0.118%; video 2/2 missed (100%, pending Batch 16); overall detected 60/62 (miss 3.23%), 67 predicted pairs, precision 89.55%, FP rate 0.118%.
- Before tuning (`similar_max_bits=10`): similar missed 2/30 (one screenshot variant), 44 pairs 38 TP 6 FP, precision 86.36%, FPR 0.101%; overall miss 6.45%. After 12: similar miss 0/30, FP 7; accepted because similar is review-only.

### Decisions
- Evaluation counts any predicted dedup kind as detection for truth miss rate; precision/FPR attributed to predicted kind; `similar` TP includes creation pairs it also catches.
- Labels treat items as equivalence classes and unlabeled/singleton files as negatives; strict validation (missing/duplicate/outside-set/unsupported labeled files fail).
- Synthetic set is committed as a generator only (no binary fixtures); real-photo labeled set is still recommended before public release.
- Video re-encodes included as expected misses now; Batch 16 adds video kind and re-measures.

### Next
- Batch 16 Video Near-Duplicate Kind: keyframe dHash + luma confirmation in `dedup plan`, measure on eval set.

---

## 2026-12-24 — Batch 16: Video Near-Duplicate Kind

### Achieved
- Catalog: `video_signatures(hash, frame_idx, ts_ms, dhash, width, height, luma)`; `VideoFrameSig`, `load_video_signatures`, `put_video_signatures`, `video_rows`.
- `video::extract_dedup_frames`: aspect-preserving 256px-wide keyframes at 20/50/80% (50% if <3 s), cached as `d-<idx>-256.jpg` under the frames dir; hidden temp + fsync + rename; uses ffprobe/mp4 fallback via `duration_secs`.
- `dedup.rs`: new default kind `video`; `ensure_video_signatures` computes/caches keyframe signatures in parallel, errors recorded as `video_signature` (non-fatal); `video_confirms` requires equal frame count, last timestamp within max(5%, 200 ms), aspect within 2%, every frame dHash Hamming <= 8, every frame 64x64 luma MAD <= 4.0; `video_groups` candidate-bands first-frame dHash, verifies all frames, keeper = larger bytes/older mtime/path, confirms copies against keeper; groups applied (`review_only=false`).
- `dedup::plan` takes `frames_dir`; call sites updated (main, eval, tests); CLI `--kinds` defaults now include `video`; main dedup plan uses `<out>/.sift/frames`.
- Fixed `candidate_pairs` for thresholds where `64.div_ceil(threshold+1)` overflows the last slice (video threshold 8 exposed shift-by-64 panic); slices now clamp width at end. Added threshold-8 unit test.
- Eval: kinds include `video`; `scripts/make_eval_set.py` now 115 files (added 5 negative videos: hue30/150/240 testsrc2, smptehdbars, mandelbrot) and still 2 positive re-encode pairs.
- Docs updated: `04` (video kind), `07` (kinds/manifests), `08` (Batch 16 done), `09-eval.md` (115-file results), `roadmap` (video row done, Phase 2 done), README dedup line.

### Verification
- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`: clean, 54/54 pass (new: video_confirms, video_groups, candidate threshold 8).
- Generator: 115 files, 63 label items; total pairs 6,555, positive 62, negative 6,493.
- `sift eval --set /tmp/opencode/sift-eval`: video truth 2/2 detected, 0% miss; predicted video 2 groups / 2 pairs / 2 TP / 0 FP / 100% precision / 0% FPR; no negative video grouped. Overall 62/62 detected (0% miss), 69 predicted pairs (62 TP, 7 FP from similar), precision 89.86%, FPR 0.1078%. Applied kinds exact/creation/resized/video 0 FP.

### Decisions
- `video` kind is applied (not review-only) because re-encoded copies matched with 0 FP; quarantine/organize still never deletes originals.
- Grayscale-only signature cannot distinguish color-only edits; documented as limitation, revisit if real videos show color-grading false positives.
- Video keys are cached by content hash; invalidating = delete catalog row/rebuild catalog; frame files are content-addressed and regenerable.
- Eval set stays synthetic; real labeled videos needed before public release.

### Next
- Batch 17 Reversible Cleanup: verified duplicates to OS trash/recycle, crash-safe journal, restore via undo.

---

## 2026-12-24 — Batch 17: Reversible Cleanup

### Achieved
- Added `src/trash.rs` platform backends:
  - Linux/Freedesktop (and other Unix except macOS): `trash` 5.4 (`os_limited::list` + delete), snapshots trash item ids before move, finds the new item for the canonical source path, derives exact trash file + `.trashinfo` paths; hash verified before journal ok; restore = no-replace move back + remove `.trashinfo`; rollback finds items by original path + journal hash.
  - Windows: `trash` 5.4 Recycle Bin delete; metadata JSON (`WinMeta`) stored in journal `meta`; restore via `os_limited::restore_all`; unfinished rollback left failed/recoverable (no content path).
  - macOS: `~/.Trash` unique name via no-replace move; rollback scans Trash by filename prefix + hash.
- Added `fsutil::move_no_replace` (hardlink+unlink atomic no-replace, else exclusive-create synced copy + unlink + dir fsync).
- Catalog: `journal.meta TEXT NOT NULL DEFAULT ''`; `JournalEntry.meta`; `insert_journal_meta`, `update_journal`; journal JSONL includes `meta` when present.
- Added `src/clean.rs` + CLI `sift clean [--plan FILE] [--apply]`: dry-run default; reads dedup plan, skips `review_only`, refuses copy==keeper / non-regular / symlink / missing keeper / catalog hash mismatch / changed file / exact mismatch; verifies actual source and keeper hashes; apply journals intent (`clean:<kind>`) before trash move, verifies trash hash and rolls back on mismatch, commits trash location+meta with `ok`, writes `manifests/clean.json` atomically; tracks bytes planned/moved.
- `undo` handles `clean:` entries: restores only when original path is free and trash/content hash matches, removes `.trashinfo`, marks entry `restored`, reports `restored` count; refuses occupied original path; existing sift-created removal path unchanged.
- `apply::reconcile`: unfinished clean intents roll back (Linux/macOS hash match; Windows leaves failed note); startup message already reports reconcile changes.
- Cargo: added `trash` 5.4 target-specific deps.
- Docs updated: README, `02`, `03`, `04`, `07`, `08`, roadmap; 4 new tests in `clean.rs` plus existing suite.

### Verification
- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`: clean, 58/58 pass (new: dry-run/apply/undo restore, changed-since-scan refusal, unfinished-intent rollback, occupied-original undo conflict + retry).
- Fixture smoke (exact duplicate pair): dry-run planned 1, moved 0; `clean --apply` moved 1 / 4 bytes to `/tmp/.Trash-1000/files/b.jpg`, keeper `a.jpg` untouched, journal ok with `meta` trashinfo path; `sift undo` restored 1 file with equal content, trash file and `.trashinfo` removed; second undo restored 0/errors 0.
- Windows target compile not run locally (missing mingw for unrelated `aws-lc-sys` build); Linux path tested. macOS path compile-only by design.

### Decisions
- `clean` moves plan losers (duplicates) to OS trash; keepers are never touched, so originals remain.
- Physical disk space returns when the OS trash is emptied; clean reports bytes moved and removes the files from media roots immediately.
- Dry-run default for clean; `--apply` required for moves.
- Journal intent is committed before the trash move; incomplete clean intents roll back on next startup instead of being adopted, keeping clean atomic per file.
- If `undo` meets an occupied original path it refuses rather than overwriting; user clears the path and reruns undo.

### Next
- Batch 18 One-Command Workflow: `sift run <roots>` with sane defaults and bundled starter taxonomy.

---

## 2026-12-24 — Batch 18: One-Command Workflow

### Achieved
- Added `src/run.rs` + CLI `sift run <roots...> [--taxonomy FILE] [--model ID] [--fetch-model] [--apply]`.
- Flow: out/root overlap guard -> research model policy check -> model readiness (missing: guidance error unless `--fetch-model`, which downloads via `models::fetch` and records `model_fetched`) -> resolve taxonomy -> scan -> dedup plan (all kinds incl video) -> embed -> cluster -> classify -> organize dry-run -> organize `--apply` if requested. Writes scan/dedup plan manifests plus existing stage manifests and `manifests/run.json` (atomic).
- `resolve_taxonomy`: explicit `--taxonomy` must exist; default uses `<out>/taxonomy.toml`; creates from `taxonomy::repo_starter()` only when absent, reuses existing user file untouched; validates with `taxonomy::load` before pipeline work.
- `RunReport` summary fields: applied, out, model/model_dir/model_fetched, taxonomy/taxonomy_created, roots, scan counts/errors, dedup groups/copies/bytes/errors, embed/failed/pending, clusters/clustered_vectors, classified/unknown, organize planned/placed/copied/hardlinked/skipped/errors, elapsed_ms.
- Defaults: SigLIP2 SO400M, dedup all kinds, batch 8, cluster threshold 0.80 / k 10, starter taxonomy, organize dry-run unless `--apply`; run never cleans/trashes automatically.
- Docs updated: README, `02-architecture`, `07-cli-and-config`, `08-execution-batches`, roadmap, WORKLOG.
- Tests added (3): taxonomy bootstrap/reuse/explicit/missing; missing model guidance before scan (no run.json); out/root overlap rejection.
- Fixed parallel-test race in trash backend: added a process-wide mutex around trash list/move/restore/rollback calls (shared OS trash folder); repeated `cargo test` runs stable 15/15.

### Verification
- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`: clean, 61/61 pass.
- CLI smoke: `sift run <root>` with no model prints guidance mentioning `--fetch-model` and `sift models fetch`; `sift run --help` shows flags; out/root overlap rejected (unit test).
- Full pipeline run with a real downloaded model not executed locally: default SigLIP2 SO400M is ~4.6 GB and was not fetched; Scan/dedup/embed/cluster/classify/organize stages are existing tested stages called unchanged.

### Decisions
- `--fetch-model` is explicit (zero-network default kept); missing model fails fast before scan with clear guidance, so no partial work is done.
- `sift run` bundles starter taxonomy at `<out>/taxonomy.toml`; user taxonomy is never overwritten.
- `sift run --apply` only writes sorted copies/hardlinks; destructive `clean` to trash remains a separate explicit command.
- `--apply` still runs a dry-run organize first so run.json reports planned count before placement.

### Next
- Batch 19 Review UI and Audit Export: static HTML side-by-side review page, CSV/HTML audit export from manifests+journal.

---

## 2026-12-24 — Batch 19: Review UI and Audit Export

### Achieved
- Added `src/review.rs` + CLI `sift review [--plan FILE]`: renders review-only dedup groups (`similar`) to self-contained `<out>/review/index.html` (no server/network) with side-by-side keeper/copy cards, 360px JPEG previews in `review/thumbs/` (content/stat-keyed, atomic), Approve duplicate/Reject buttons, approve-all/reject-all, localStorage state, Download `decisions.json`; writes `manifests/review.json`.
- Stable group ids: blake3 of kind + keeper + copies (`g-<12hex>`). Decisions format `review.decisions.json` (`version`, `groups[{id,kind,keeper,copies,decision}]`); `review::approved_copies` validates version/id/keeper/copies against current plan and rejects stale/malformed decisions.
- `organize` now consumes `<out>/manifests/review.decisions.json` when present: validates against dedup plan, adds approved copies to skip set (`skipped_dedup`); reject/empty ignored; stale decisions or missing plan fail organize.
- Added `src/audit.rs` + CLI `sift audit [--format html|csv] [--file FILE]`: reads full catalog journal (`journal_all`, any status) plus dedup plan/classify manifest to attach a reason per action (duplicate of keeper, classification score/margin/source, cluster membership, clean, undo removal/restore); CSV proper escaping; HTML styled report with per-manifest summary cards + action table; atomic write; defaults `manifests/audit.csv|html`.
- Catalog: `JournalEntry.status`; journal queries include status/meta; new `journal_all`.
- Docs updated: README, `02-architecture`, `07-cli-and-config`, `08-execution-batches`, roadmap.
- Tests added (3): approved decisions validation, review HTML + thumbnails, audit CSV/HTML reasons + summaries.

### Verification
- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`: clean, 64/64 pass.
- Review smoke on fixture (3 similar groups, 6 copies): `sift review` generated `review/index.html` + 9 previews (0 unavailable), `manifests/review.json`; HTML contains cards/buttons/thumbs links.
- Audit smoke: `sift audit --format csv` and `--format html` wrote files; unit test checks reasons for quarantine/clean/organize/cluster/undo/failed rows and manifest summary cards.
- User offered `/home/paul/Pictures/google-photos-backup` for real runs; Batch 19 smoke used generated fixture under /tmp/opencode, no user archive touched.

### Decisions
- Review page is static HTML with browser-downloaded decisions file rather than a local server (keeps headless/no-network design).
- Organize consumes only explicitly saved decisions at `manifests/review.decisions.json`; stale decision ids fail loudly instead of being ignored silently.
- Audit is generated on demand from catalog journal + manifests; `journal.jsonl` remains the append-only mirror.
- Decisions→organize consumption is unit-tested at validation layer; no full embed/classify fixture run locally (default model not downloaded).

### Next
- Batch 20 Memory Bounds and Scale Benchmarks: streaming embed batch memory cap, decode concurrency/ORT tuning, 10k/100k/1M benchmark scripts.

---

## 2026-12-24 — Batch 20: Memory Bounds and Scale Benchmarks (partial)

### Achieved
- `src/embed.rs`: `EMBED_MAX_SIDE = 1024`; `bound_image` downscales decoded images over 1024px longest side before batching; decode pool limited to `DECODE_THREADS = 2`; `VisionEmbedder` built with `.with_memory_pattern(false)` in both `embed` and `embed_files`; default `--batch-size` 8 -> 4 in CLI and `run`.
- `Catalog::load_embeddings_f16` + cluster rewrite to f16 vectors: HNSW add/search fills one reusable f32 buffer, dot products compute from f16 on the fly, removed the cloned f32 `vectors` array; test helpers updated. `MODEL`/`delete` no longer need full f32 duplicate in memory.
- Added `scripts/bench_scale.py`: synthetic sharded dataset generator (256 dirs), configurable sizes/stages (`scan,dedup,embed,cluster,classify,organize,run`), child CPU/wall time and peak RSS via `os.wait4`, set/out disk allocation, markdown + JSON output, cleanup/keep flags.
- Added `docs/10-benchmarks.md`, `docs/benchmarks-results.json`, index/doc updates.
- Tests: added `bound_image_caps_large_side_and_preserves_aspect`; existing cluster tests pass with f16 storage.

### Verification
- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`: clean, 65/65 pass.
- Release binary benchmark (i5-8250U, 16GB, Linux):
  - 10k: scan 2.561s wall / 3.843s CPU / 33.8MB RSS / 39.1MB set disk / 4.0MB out; dedup exact 0.111s / 25.8MB.
  - 100k: scan 19.567s / 27.593s CPU / 93.9MB RSS / 390.6MB set disk / 39.7MB out; dedup exact 1.534s / 80.7MB.
  - 1M: generated 1,000,000 placeholder files (3.9GB allocated), but generation + scan exceeded the 600s harness timeout; no completed 1M row. Cleanup of the 1M set was started (background rm on many files).
- Real-model re-measurement not run: default SigLIP2 (~4.6GB) model still not downloaded; classify remains f32.

### Decisions
- Memory cap downscales decoded images to 1024px (well above model input 256-384) instead of changing model preprocessing; documented as a preprocessing-affecting bound for huge images, default SigLIP2 caches not yet produced/published.
- Keep benchmark harness separate from CI; synthetic scan/exact-plan rows measure catalog and walk scaling, not model inference.
- 1M gate left open/partial: 1M dataset creation and scan need a faster filesystem (or tmpfs) / longer timeout; report projections explicitly marked as not measured.

### Next
- Batch 21 Platforms, Releases and Support: external/network drive detection and resume tests; functional cross-OS CI; catalog upgrade tests; signed releases; installer dependency checks; `sift doctor` + issue template. Also re-run 1M + live-model benchmarks when model is available.

---

## 2026-12-24 — Batch 21: Platforms, Releases and Support

### Achieved
- Offline/external roots: `scan` checks each root is a directory; missing root becomes `ScanError { stage: "offline_root" }` while other roots continue. `embed` filters pending media to existing files, reports `skipped_missing`, leaves missing files pending for later resume. `sift doctor` reports root online/offline.
- `src/doctor.rs` + `sift doctor [--model ID]`: prints/writes support bundle to `<out>/doctor/` (`report.json`, `summary.txt`, `journal-tail.jsonl` last 200 lines, `progress.json` if present); checks ffmpeg/ffprobe versions, dynamic libheif availability (`heif::available`), model installed, roots, catalog stats, manifests list, warnings (offline roots, missing tools/model).
- Catalog upgrade test builds a legacy DB (journal table), opens through `Catalog::open`, and verifies journal meta/status plus `video_signatures`.
- CI `.github/workflows/ci.yml`: added functional smoke on Unix + Windows (scan fixture → dedup plan exact → dedup apply → quarantine exists → undo removes only sift copy, originals stay → audit CSV exists → doctor report exists).
- Release `.github/workflows/release.yml`: release job perm `id-token: write`; generates `artifacts/SHA256SUMS`; installs cosign; keyless `cosign sign-blob` produces `SHA256SUMS.sigstore.json`; both attached to GitHub release.
- Installers: `install.sh` / `install.ps1` check ffmpeg/ffprobe (warning + hint), libheif optional note, mention `sift doctor`.
- Added `.github/ISSUE_TEMPLATE/bug_report.md`; README support/troubleshooting + cosign verify command; docs `03`, `07`, `08`, roadmap updated.
- Tests added (4): catalog upgrade; scan offline root + other root; embed skips missing files and stays pending; doctor bundle/offline root/missing model.

### Verification
- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`: clean, 69/69 pass.
- `sift doctor` smoke on temp out: printed versions (ffmpeg/ffprobe n9.1, libheif loaded), model not downloaded warning, wrote `doctor/report.json` + `summary.txt`.
- Not verified locally: GitHub Actions run on Windows/macOS, Sigstore signing on a tag (requires push/CI), real network-drive disconnect, 3 user pilots, 1M/live-model benchmarks (open from Batch 20).

### Decisions
- Offline root is non-fatal during scan and embed; catalog retains pending work so reconnect + rerun resumes.
- Doctor bundle stays text/JSON (no media) so it is safe to attach to issues.
- Release signing is keyless Sigstore via GitHub OIDC (no long-lived signing key to manage); local `scripts/package.sh` still emits per-archive SHA256.
- Windows/macOS functional CI and tag signing remain pending observation (gate partial); pilots not started.

### Next
- Push and observe CI across Linux/macOS/Windows; tag a release to verify checksums + Sigstore bundle; run 3 real-user pilots (gate). Re-run 1M scan/dedup + live default-model embed/cluster/classify benchmark when model is downloaded.

---

## 2026-12-24 — Batch 21 CI fixes: Windows build, macOS rollback flake, Intel macOS matrix

### Achieved
- Windows `src/scan.rs`: replaced unstable `std::os::windows::fs::MetadataExt::{volume_serial_number,file_index}` (`windows_by_handle` E0658) with stable `GetFileInformationByHandle` via target-only `windows-sys 0.61` features `Win32_Foundation`/`Win32_Storage_FileSystem`; `file_identity(path, meta)` opens file and formats volume serial + file index; returns `None` on failure. Cargo.lock adds `windows-sys 0.61.2` to sift-media deps (already in dependency inventory).
- macOS trash backend (`src/trash.rs`): each trashed item gets hidden sidecar `.<name>.sift.json` storing absolute original path; `restore_to` removes sidecar; `rollback_unfinished` matches sidecar original path + hash instead of filename prefix, eliminating parallel-test wrong-item restore. `clean::tests::clean_reconcile_rolls_back_unfinished_intent` now uses unique content `rollback-unique`.
- CI matrix: removed `macos-x86_64` (`macos-26-intel`) because `ort-sys 2.0.0-rc.15` has no prebuilt ONNX Runtime binaries for `x86_64-apple-darwin`; README/docs note macOS arm64 support.
- Docs updated: README requirements/platform, `02-architecture` trash restore, `03-constraints`, `08-execution-batches`, roadmap.

### Verification
- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test --offline`: clean, 69/69 pass.
- Repeated clean tests pass locally (Linux); macOS sidecar logic compile-path not run locally; Windows target check still blocked locally by missing mingw C compiler for `aws-lc-sys`, so Windows compile will be confirmed by CI.

### Decisions
- Keep Windows hardlink identity via stable Win32 API rather than dropping hardlink dedup.
- macOS rollback requires sidecar metadata; old pre-fix unclosed macOS trash intents without sidecars are not auto-rolled back (recover manually from Trash).
- Drop Intel macOS from CI/support instead of source-building ONNX Runtime.

---

## 2026-12-24 — Windows CI clippy fix: gate `move_no_replace` to Unix

### Achieved
- `src/fsutil.rs`: `move_no_replace` is only used by Unix Freedesktop and macOS trash backends; gated it with `#[cfg(unix)]` so Windows builds do not emit `-D dead-code` (Windows uses Recycle Bin via `trash` crate instead).

### Verification
- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test --offline`: clean, 69/69 pass.
- Windows compile confirmation still requires CI push (local mingw C compiler unavailable for unrelated `aws-lc-sys` build script).

---

## 2026-12-24 — Linux CI fix: clean tests shared-trash filename race

### Achieved
- `src/clean.rs` tests: `setup(tag)` now uses test-specific file names (`a-<tag>.jpg`, `b-<tag>.jpg`) so parallel tests no longer reuse the same trash location name (`files/b.jpg`), which could reappear after another test moved its file there between undo and the `!trash.exists()` assertion.

### Verification
- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test --offline`: clean, 69/69.
- Repeated `cargo test clean::` local runs pass; CI Linux test failure targeted (was `clean_dry_run_then_apply_then_undo_restores` at `clean.rs:389`).

---

## 2026-12-24 — Windows CI link fix: static CRT for MSVC target

### Achieved
- Added `.cargo/config.toml`: `[target.x86_64-pc-windows-msvc] rustflags = ["-C", "target-feature=+crt-static"]`.
- Cause: `esaxx-rs` (via `tokenizers`) hardcodes `.static_crt(true)` `/MT`, while `usearch` via `cxx-build` uses `/MD`; MSVC link failed LNK2038 `RuntimeLibrary` mismatch + fatal LNK1319. Cargo propagates `crt-static` into `CARGO_CFG_TARGET_FEATURE`, so cc-rs builds all native deps with `/MT` and rustc links static CRT.
- Docs updated: README build note, `03-constraints`, `08-execution-batches`.

### Verification
- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test --offline`: clean, 69/69 (Linux; config only affects Windows MSVC target).
- Windows link verification requires CI (local cross-compile unavailable).

---

## 2026-12-24 — Windows CI link fix v2: force /MD instead of static CRT

### Achieved
- Static CRT (`+crt-static`) fixed esaxx `/MT` vs cxx `/MD` but exposed mismatches against prebuilt `ort-sys` objects built `/MD`; reverted it.
- `.cargo/config.toml` now sets target-specific environment `CFLAGS_x86_64_pc_windows_msvc = "/MD"` and `CXXFLAGS_x86_64_pc_windows_msvc = "/MD"`. cc-rs reads these target env vars after build-script flags (`envflags` are appended last), so esaxx's hardcoded `/MT` is overridden by `/MD` at compile time, matching usearch/cxx, ort-sys and Rust std dynamic CRT. Other targets ignore the Windows-specific variable names.
- CI rust-cache key bumped (`native-crt-md-v1`) so Windows rebuilds native objects cleanly.
- README/docs updated with `cargo install` note (`set CXXFLAGS=/MD`).

### Verification
- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test --offline`: clean, 69/69 (Linux; config affects Windows MSVC only).
- Windows link verification requires next CI push.

---

## 2026-12-25 — Windows test fixes (path normalization, JSON journal paths, test fixtures)

### Achieved
- `src/trash.rs` Windows backend: added `norm_path`/`same_path` (canonicalize via `fsutil::resolve_existing`, strip `\\?\`/UNC verbatim prefixes, normalize slashes, ASCII lowercase) for matching Recycle Bin items by original path; `move_to_trash` and `rollback_unfinished` now match correctly despite 8.3 short paths (`RUNNER~1`) / verbatim prefixes. Windows `rollback_unfinished` now restores the newest matching recycle item, verifies content hash, and re-trashes on mismatch.
- `src/apply.rs` test: parse journal JSONL line and compare `src` value instead of raw substring (Windows backslash escaping).
- `src/dedup.rs` creation test: build platform-native paths (`PathBuf` with `C:\\p` on Windows) instead of `/p/...` so `with_file_name` lookups match.
- `src/clean.rs` tests: skip path.exists assertions on Windows because `CleanItem.trash` stores the Recycle Bin item id (not a filesystem path) on Windows; other assertions still verify moved/restored counts and bytes.

### Verification
- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test --offline`: clean, 69/69 on Linux.
- Windows CI test confirmation pending push.


---

## 2026-12-25 — Remove license gates; restore MobileCLIP2-S2 default; test S0

### Achieved
- Removed licensing machinery and docs: deleted `scripts/check_licenses.py` and CI license step; removed `--allow-research-model` / `SIFT_ALLOW_RESEARCH_MODEL`, model registry/gating (`check_usable`, license fields), `SIFT_MODEL_LICENSE.json`, doctor license/commercial fields, installer/model license docs. Renamed `THIRD_PARTY_LICENSES.md` to `ACKNOWLEDGEMENTS.md` with upstream credits only; docs stripped of license text. Project `LICENSE` file kept.
- `src/models.rs`: default restored to `RuteNL/MobileCLIP2-S2-OpenCLIP-ONNX`; fetch report simplified; removed model policy tests (67 tests remain).
- Benchmarked live models on 100 real archive images (release binary): MobileCLIP2-S2 fetched 404,816,488B and embedded 100 images in 24.373s (0.244s/image); MobileCLIP2-S0 fetched 305,503,819B and embedded in 13.494s (0.135s/image, ~1.8x faster). S2 kept default for quality; S0 selectable via `--model`.
- Docs updated: README, 02/03/05/06/07/08, roadmap, 10-benchmarks, worklog (licensing text removed from md docs).

### Verification
- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test --offline`: clean, 67/67.
- Real 100-image benchmark as above, 0 failures both models.


---

## 2026-12-25 — Real archive run, fsync batching, results

### Achieved
- Real archive `/home/paul/Pictures/google-photos-backup` (11,195 media: 10,142 images, 1,053 videos, ~44 GB) processed with `sift run --apply` to default `/home/paul/Pictures/sift-archive` using MobileCLIP2-S2.
- Results: scan 11,195 files; dedup plan 1,135 groups / 10 non-review copies / 18,332,390 bytes reclaimable; embed 11,195 total (0 failed; run split after tool timeout: first 7,696, resume 3,495 in 1,952 s); cluster 1,298 clusters / 6,600 clustered vectors; classify 11,195 (293 unknown) in 6.2 s; organize 11,185 placed as hardlinks (10,892 `sorted/` + 293 `_review/unknown/`), 0 copied; `_review/clusters` 6,600 hardlinks.
- Observed peak RSS: signatures ~1.84 GB; embed ~0.97 GB (under 2 GB target); video signature extraction was slow (~19 min for 1,053 videos).
- Efficiency fix: per-file parent-directory fsync in `fsutil::place_no_replace` caused cluster 618.8 s and organize 1,122.9 s. Removed per-file dir fsync; apply/cluster/organize collect touched parent dirs and call `fsutil::sync_dirs` once at command end (file fsync for copies and SQLite FULL journal unchanged). Cached rerun: cluster 6.6 s, organize skip 0.12 s.
- Restored default `--batch-size` 8 (image cap 1024px still bounds memory); benchmarked S2 24.373 s vs S0 13.494 s for 100 real images, S2 default kept for quality, S0 via `--model`.
- Docs updated: 08 Batch 20/22, 10-benchmarks real archive section, roadmap, worklog.

### Verification
- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test --offline`: clean, 67/67.
- Output `/home/paul/Pictures/sift-archive`: manifests/run.json, sorted/ (10,892 files), _review/unknown + clusters, taxonomy.toml, review/audit available.
- Cached `sift cluster` 6.6 s, `sift organize ... --apply` skip 0.12 s (all 11,185 already present).


---

## 2026-12-25 — Version bump 0.2.0

### Achieved
- `Cargo.toml` version `0.1.0` -> `0.2.0`; `cargo update` ran (no transitive updates needed beyond package version).
- Release binary rebuilt; `sift --version` reports 0.2.0.
- Roadmap status header updated to v0.2.0.

### Verification
- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test --offline`: clean, 67/67.

---

## 2026-12-25 — Date timeline default; semantic pipeline demoted (Batch 23)

### Achieved
- Product pivot after real-archive report analysis: default sorter is dedup + virtual date timeline. Phase 2 semantic commands (`models`, `taxonomy`, `embed`, `cluster`, `classify`, `organize`) kept as opt-in experimental commands, excluded from default `run` and Android target.
- Catalog: `files.taken_at TEXT`, `files.taken_src TEXT` (`exif`/`video`/`filename`/`none`); `Catalog::dated_media`; scan extracts dates in parallel and reuses cached dates by `taken_src`; scan report adds `dated`.
- `src/dates.rs`: EXIF via `kamadak-exif` (`DateTimeOriginal` > `DateTimeDigitized` > `DateTime`), MP4/MOV `mvhd` creation time (1904 epoch -> UTC date), validated filename dates (compact/separated calendar dates, unambiguous MM-DD-YYYY, 10-digit epoch seconds, 13-digit epoch ms); mtime never used.
- `src/timeline.rs` + `sift dates [--granularity month|year|week]`: virtual groups newest first, ISO-8601 week keys, undated last; writes `manifests/dates.json` and `<out>/dates/index.html` (lazy previews); no files moved.
- `sift run <roots...>` now scan -> dedup plan -> month date view (no model/taxonomy/network); `run.json` reports scan/dedup/date counts. CLI help marks semantic commands experimental.
- Docs updated: README, 01, 02, 03, 05, 07, 08, 10, roadmap, ACKNOWLEDGEMENTS (kamadak-exif).

### Verification
- Real archive copied catalog: scan 11,195 reused hashes + dates in 2.15 s; `sift dates` 0.40 s -> 11,174 dated (EXIF 10,106, video 1,053, filename 15), 21 undated, 85 month groups.
- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test --offline`: clean, 70/70.

---

## 2026-12-25 — Drop catalog schema-version tracking

### Achieved
- Removed `PRAGMA user_version` ladder, `Catalog::schema_version`, and `catalog_schema` from the doctor report/summary and CLI output.
- Catalog setup is now idempotent: `CREATE TABLE IF NOT EXISTS` for core tables, `ALTER TABLE ... ADD COLUMN` for missing `files.taken_at/taken_src` and `journal.op_id/meta`, and current-shape rebuild for regenerable cache tables (`signatures`, `embeddings`, `classifications`, `frame_embeddings`, `text_embeddings`, `prototype_embeddings`, `video_signatures`).
- Scrubbed schema-version references from current and historical docs.

### Verification
- Real archive catalog copy: files 11,195, embeddings 11,195, journal 17,785 preserved after scan + dates; `user_version` left untouched (9 before and after); 11,174 dated / 21 undated / 85 month groups.
- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test --offline`: clean, 70/70.

---

## 2026-12-25 — Hardlink date sort; split media/data/cache dirs (Batch 24)

### Achieved
- Split paths: `--out` media only (default `Pictures/sift-sorted`); state in platform data dir (`catalog.sqlite`, `progress.json`, `manifests/`, `review/`, `doctor/`); frames/HNSW/models in platform cache dir. Added `--data-dir`/`SIFT_DATA_DIR`, `--cache-dir`/`SIFT_CACHE_DIR`.
- Replaced virtual date HTML with `sift dates [--granularity ...] [--apply]`: dry-run plan, apply hardlinks into `<out>/<key>/<root-id>/<rel>` with `dates:<key>` journal + undo; skips dedup copies; removed date index.html. `sift run --apply` does month sort.
- Updated modules/tests to pass state dir separately from media out; review/audit/doctor/eval moved to data dir.
- Docs updated: README, 01, 02, 03, 04, 05, 07, 08, 09, 10, roadmap.

### Verification
- Real archive copied catalog: `dates --apply` 11,195 hardlinks (0 copies, 0 skipped, 0 errors) in 85 month folders; output dir has only date folders; state dir has catalog + manifests/journal.
- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test --offline`: clean, 70/70.

---

## 2026-12-25 — CLI finalization batch 1: CI smoke paths (temp data/cache + date apply/undo)

### Achieved
- CI smoke tests now use isolated temp media out, data dir, and cache dir on Unix and Windows.
- Assertions check audit/doctor/dates manifests under `--data-dir` and verify no manifests/doctor leak into media `--out`.
- Added smoke coverage for `dates --apply` date hardlink placement and `undo` removal while leaving source intact.

### Verification
- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test --offline`: clean, 70/70.
- Local Unix smoke run matches CI script.

---

## 2026-12-25 — CLI finalization batch 2: move safety red specs

### Achieved
- Added `tests/move_safety.rs` black-box safety specs, all initially `#[ignore]` so main CI stays green while behavior is pending batches 3-4:
  - destination collision never overwrites and keeps source
  - changed source after scan is revalidated and not moved
  - symlink source is not followed or moved
  - `--out` inside root allowed with scan exclusion and no recursion
  - undo after user edits destination refuses and preserves edit
  - crash failpoints `intent_before_move` and `move_before_commit` recover via reconcile
  - disk-full failpoint `copy_write_enospc` keeps source, no partial/tmp files
  - dedup duplicate moves to `<out>/_staging/<op-id>/` and undo restores
- Verified all 8 specs fail against current code (`cargo test --test move_safety -- --ignored --test-threads=1`).
- Failpoints use debug-only `SIFT_TEST_FAILPOINT` contract to be implemented by move engine.

### Verification
- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test --offline`: clean, 70/70 (8 ignored red specs).
- Red run: 0 passed, 8 failed as expected.

---

## 2026-12-25 — CLI finalization batch 3: reversible move engine core

### Achieved
- Added `src/mover.rs`:
  - `MoveRequest`/`MoveReport`; full source hash revalidation before mutation; symlink/regular-file checks; destination no-overwrite.
  - same-fs `hard_link` + unlink path; copy fallback (cross-volume/unsupported hardlink) with temp fsync, hash verify, mtime preserve, no-replace install, fsync dst, then unlink source; rollback dst on unlink failure.
  - batched durable journal intents (256/batch transaction) and batched status + catalog path commits; parent dir fsync before status commit; JSONL audit lines.
  - debug-only `SIFT_TEST_FAILPOINT` hooks: `intent_before_move`, `move_before_commit`, `copy_write_enospc` (forced copy partial write cleanup).
- Catalog: `insert_journal_intents`, `commit_moves` (journal statuses + files path rename in one tx), `rename_file_path`.
- Reconcile handles `move:` intents: adopts completed destination (updates catalog path), finishes both-present same-hash state by unlinking source, marks unstarted intents failed.
- Undo handles `move:` ops by hash-verified move back to source with conflict refusal; old copy/date ops still remove links; user-edited destinations refused.
- Unit tests: changed source refusal, collision no-overwrite, forced copy hash verify+unlink, disk-full partial cleanup, catalog path update+journal batch, failpoint intent/move reconcile, undo move edited/restore.
- Batch 2 black-box specs remain ignored until batch 4 wires dates/dedup CLI to move engine.

### Verification
- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test --offline`: clean, 78/78 (8 ignored red specs).

---

## 2026-12-25 — CLI finalization batch 4: dates/dedup move, staging, path updates

### Achieved
- Date sort now uses move engine:
  - dry-run unchanged (planned items, no files); `--apply` moves into `<out>/<key>/<root-id>/<rel>`.
  - revalidates source content hash before commit, no overwrite, same-fs link+unlink or cross-volume copy+fsync+verify+unlink, updates catalog path via batched commit.
  - `move:dates:<key>` journal ops; undo moves files back to source, refuses edited destination/occupied source; old `dates:` copy journals still remove links.
- Dedup apply now moves duplicates into deterministic `<out>/_staging/stage-<plan-hash>/<root-id>/<rel>` (`move:staging:<kind>`); idempotent skip when source gone/destination exists, conflict when both exist; undo restores original.
- Catalog path updates on move/reconcile/undo; old `_quarantine`/`quarantine:` journal entries remain undoable as copy removal.
- `--out` inside scan root is now allowed with scan exclusion; root-inside-out still rejected (`ensure_out_not_covering_roots`).
- Unignored all 8 black-box safety specs in `tests/move_safety.rs`; all pass.
- Updated existing unit tests for move/staging/undo semantics (no tests deleted; coverage preserved and expanded).
- Updated CI functional smoke to assert `_staging` instead of `_quarantine` and staging cleanup after undo.
- Docs updated: README, 01, 02, 03, 04, 07, 10.

### Verification
- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test --offline`: 78 unit + 8 integration tests pass.
- Local Unix CI smoke updated and passing.

---

## 2026-12-25 — CLI finalization batch 5: minimal review-flow cleanup

### Achieved
- Review decisions now actually affect the default sorter:
  - `dedup apply` reads `<data-dir>/manifests/review.decisions.json`, validates against plan, and moves approved review-only copies to staging with same move engine.
  - `dates` reads decisions, validates, and skips approved copies (same as removable dedup copies).
  - Stale/malformed decisions fail loudly.
- Review thumbnails use a bounded 2-thread rayon pool to limit memory on ~1.1k review groups.
- Review page copy updated: apply moves approved copies to staging; dates skips them; hint says run `sift dedup apply` or `sift dates --apply`.
- Added integration test: approved review copy skipped by dates, staged + undo-restored by dedup apply.

### Verification
- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test --offline`: 78 unit + 9 integration tests pass.

---

## 2026-12-25 — CLI finalization batch 6: workspace split, typed errors, semantic feature flag

### Achieved
- Split into Cargo workspace:
  - `crates/sift-core`: reusable library engine (all algorithms/catalog/move/review/sort modules).
  - `crates/sift-cli`: clap CLI binary `sift`, thin wrapper over `sift-core`; integration tests moved to `crates/sift-cli/tests/`.
- Semantic stack now behind Cargo feature `semantic` (default off):
  - core: `classify`, `cluster`, `embed` and optional deps `hf-hub`, `open_clip_inference`, `usearch`; `models` fetch/ensure cfg-gated.
  - CLI: semantic commands (`models`, `taxonomy`, `classify`, `organize`, `cluster`, `embed`) only present with `--features semantic`.
  - doctor reports optional model as not downloaded / feature not enabled in slim build.
- Added typed errors: `sift_core::error::{ErrorCode, ErrorInfo}`; `ScanError`, `MoveError`, `TimelineError` carry `code`; CLI JSON envelope errors include typed `code`.
- CI adds semantic feature test step (`cargo test --locked --features semantic -p sift-core`).
- Docs updated: README (workspace/install/features), 01, 02 (workspace layout + typed errors), 05, 07 (feature + error schema).

### Verification
- Default: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test --offline`: 68 core + 9 CLI integration tests pass.
- Semantic: `cargo clippy --all-targets --features semantic -- -D warnings`, `cargo test --offline --features semantic`: 79 core + 9 integration pass.
- `cargo build --release` workspace produces `target/release/sift` slim binary.

---

## 2026-12-25 — CLI finalization batch 7: benchmarks, license audit, docs, 11k gate

### Achieved
- Workspace release scripts updated: `sift-cli` depends on `sift-core` with version; `scripts/release.sh` bumps both and publishes with `cargo publish --workspace`; `scripts/bench_scale.py` updated for `--out`/`--data-dir`/`--cache-dir`, dates stage, semantic flags.
- Accuracy benchmark rerun on release slim build: synthetic 115-file eval set, 62/62 positive pairs detected (0% miss), 69 predicted pairs (62 TP, 7 FP), precision 89.86%, FPR 0.1078%, 1.097 s; matches docs/09 published metrics.
- Release benchmark (slim workspace binary): 10k scan 0.772 s / dedup exact 0.041 s; 100k scan 7.125 s / dedup exact 0.285 s; peak RSS < 100 MB.
- 11k move + undo safety gate on hardlink snapshot of real library (temp dirs, originals untouched):
  - scan 11,195 media (1 unsupported) 106.155 s
  - `dates --apply`: 11,195 moved (same-fs link moves), 85 month groups, 0 errors, 128.330 s
  - `undo`: restored 11,195, 0 errors, 447.707 s
  - sha256 manifest of all 11,196 files before/after identical; output empty; source restored.
- License audit: created `docs/11-license-audit.md` from `cargo metadata --locked` default (158 packages, 0 missing licenses) and `--all-features` (512 packages, 0 missing); no GPL/AGPL; MPL-2.0 option-ext via directories, semantic adds colored/r-efi dual; workspace crates Apache-2.0.
- Docs updated: README docs link, 00-index, 09-eval rerun, 10-benchmarks release + 11k gate, roadmap status, 11-license-audit new, WORKLOG.

### Verification
- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` + `--features semantic`, `cargo test --offline --locked` default 68 core + 9 integration; semantic 79 core + 9 integration.
- 11k gate passed (hashes match, moved and restored).
- Open: undo per-entry SQLite FULL sync makes 11k undo 7.5 min; batch it later if needed.

---

## 2026-12-25 — CLI finalization batch 8: batched undo, CI cross-platform fix, UI plan docs

### Achieved
- Batched move undo (`undo_move_entries`): 256-entry chunks, one transaction for undo intents, source hash verified once,
  move back via `move_path_preverified` (copy fallback still verifies temp), parent dirs synced per batch, statuses/catalog
  paths committed in one transaction, JSONL lines appended after commit. `undo:move` intents handled by reconcile (adopt
  completed restore, rollback/unstarted fail); catalog `mark_move_entries_restored`. Old copy/clean undo paths preserved.
- Performance: 11k move + undo on hardlink snapshot: move 122.8 s (scan+move), undo 127.0 s vs 447.7 s before; output empty,
  source restored 11,196 files, 0 errors. Tests added: 260-file chunk undo restore, reconcile crash before/after undo move.
- CI runner fix: macOS CI moved to `macos-15-intel` slim build after repeated macos-latest arm64 capacity queues; semantic feature test step runs on Linux/Windows only. Cross-platform test fixes: review_approved_copy canonicalizes plan paths to match scan catalog paths on macOS `/private/var` and
  Windows `\\?\` prefixes; mover unit tests use canonical temp dirs; `fsutil::sync_file` opens read-write because Windows
  `FlushFileBuffers` requires a write handle.
- Docs: added `docs/12-ui-architecture.md` (shared core/API contract, GPUI plan, Compose/Android plan, post-CLI roadmap);
  updated 00-index, 02/07/10/roadmap/README; restored and refreshed `docs/benchmarks-results.json` with slim release results.

---

## 2026-12-25 - Safety batch A: no-replace rename moves for exFAT/FAT32

### Achieved
- `fsutil::rename_no_replace`: platform atomic no-replace rename using Linux/Android `renameat2(RENAME_NOREPLACE)`, macOS `renamex_np(RENAME_EXCL)`, Windows `MoveFileExW` without replace flag. Added `libc` target dependency for Unix.
- `mover::move_path_inner` now tries no-replace rename first on same-fs moves, then hardlink+unlink, then copy+fsync+verify+unlink fallback. `MoveVia::Rename` reports `move` in manifests to preserve schema. `fsutil::move_no_replace` (trash restore/path moves) also uses rename first.
- Refuses existing destination on all paths, including raw Windows error codes 80/183; rename failures other than exists fall through safely (EXDEV/unsupported -> link/copy fallback).
- Tests added: no-replace rename rejects existing dst and preserves both, concurrent rename has exactly one winner, same-fs mover uses rename path. Forced-copy fallback and ENOSPC cleanup tests remain passing.
- Docs updated: 02 architecture move path/write table, 03 constraints, 04 phase1, 07 CLI behavior/apply manifest wording.

### Verification
- `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings`, `cargo test --locked`: 73 core + 9 CLI integration pass.
- exFAT/FAT32 loopback test gap: no `mkfs.exfat` installed and loop mount unavailable without root (`mount: Permission denied`). Forced-copy tests cover fallback; manual exFAT/FAT32 hardware test still open (verify renameat2/mount behavior and no-overwrite on a real volume).

---

## 2026-12-25 - Safety batch B: data-dir lock and journal crash consistency

### Achieved
- Added `sift_core::lock::DataDirLock`: exclusive advisory OS lock on `<data-dir>/.sift.lock` using std file locks (no new dependencies). CLI mutating commands acquire before `Catalog::open`, fail fast with `catalog busy` (typed `ErrorCode::CatalogBusy`), hold for process lifetime, and OS releases on crash. `status` is read-only and allowed to read progress/catalog while a job is active; audit/doctor/undo/writers require the lock.
- Journal schema: added `journal.kind` and `journal.ts_epoch` columns with in-place migration/backfill; move intent batches store kind; finish paths store kind and completion time.
- `apply::repair_journal_jsonl`: SQLite journal is source of truth; startup after `reconcile` atomically rebuilds `manifests/journal.jsonl` from finished SQLite rows when missing, partial, stale, or changed; no file created when journal empty. Verified before status/audit/history work.
- Added debug failpoint `journal_before_jsonl` after DB commit before JSONL append.
- Tests added: lock exclusive/refusal/unit; CLI second process blocked before catalog open; crash between DB commit and JSONL append repairs on next startup; 260-file partial undo crash after first 256 chunk commit, startup repair (516 lines), rerun restores remaining 4, second undo no-op with 0 restored/errors; JSONL repair unit for missing/partial/stale file.
- Docs updated: 02 architecture journal schema/lock/startup recovery/table, 03 constraints safety, 07 CLI lock/startup/journal behavior, WORKLOG.

### Verification
- `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings`, `cargo test --locked`: 75 core + 12 CLI integration tests pass.
- Note: `status` intentionally stays readable during an active mutating job; all other commands fail fast with `catalog busy`.

---

## 2026-12-25 - Safety batch C: CI macOS arm64 attempt removed

### Achieved
- Added separate `macos-arm64` job on `macos-15` with `continue-on-error: true` (fmt, clippy, test, release build, Unix smoke, functional smoke).
- Removed the job on user direction after `macos-15` arm64 queue went stale again; required `build-test` matrix remains linux-x86_64, linux-arm64, macos-x86_64 (`macos-15-intel`), windows-x86_64 with no queued arm64 dependency.
- Docs updated: `03-constraints.md` CI matrix wording; `12-ui-architecture.md` question 5; `WORKLOG.md`.

### Verification
- Workflow YAML checked locally after removal; required CI observed on push.

---

## 2026-12-25 - GPUI Linux Material Design 2 gallery spike

### Achieved
- Added workspace crate `crates/sift-gpui` (binary `sift-gpui`, lib `sift_gpui`).
  - Linux target dependency: pinned `gpui-kit = 1.1.0` with `gpui-pre`, `component`, `assets` (`gpui = 0.3.0`, `gpui-component = 1.1.0`, all Apache-2.0; Rust 1.101+ for `trim_prefix_suffix`).
  - Non-Linux targets compile a stub binary/lib dependencies only on `walkdir`, keeping required CI matrix slim.
- Material Design 2 tokens in `src/design.rs`: primary `#6200EE`, primary variant `#3700B3`, secondary `#03DAC6`, error `#B00020`, surface/background, muted text, divider, 4dp corners, primary app bar, tabs, elevated cards, Roboto font. `Theme::update` pushes MD2 colors into gpui-component global theme.
- `src/library.rs`: recursive read-only scan of supported images (`jpg/jpeg/png/webp/gif/bmp/tif/tiff/avif`), deterministic sort, default limit 10,000, total found count, `MediaFilter` (ALL/JPG/PNG/WEBP), responsive virtualized grid columns (2-8) and rows; CLI args `--root`, `--limit`, positional (default current dir).
- `src/app.rs`: `uniform_list` virtualized row grid, bounded 48-image LRU cache adapted from GPUI `image_gallery.rs` example, filter tabs, OPEN FOLDER path prompt, RELOAD, click selection with status bar detail, error banner, empty state, summary card showing loaded/shown/found/columns/rows.
- Docs updated: README (workspace, GPUI run section, out of scope), 02 architecture workspace layout, 03 constraints interface, 11 license audit counts (825 default / 954 all-features packages, no required GPL), 12 UI architecture spike status, ACKNOWLEDGEMENTS (GPUI example cache attribution), WORKLOG.

### Verification
- `cargo test --locked -p sift-gpui`: 4 unit tests pass (MD2 palette values, arg parsing, sorted scan/limit/filter, 10k grid math 1,667 rows at 6 columns).
- `cargo clippy --locked -p sift-gpui --all-targets -- -D warnings`: clean.
- `cargo build --locked -p sift-gpui`: binary built.
- Wayland smoke: launched against real corpus (`/home/paul/Pictures/google-photos-backup/clean --limit 10000`) stayed running with no stderr until timeout; launched against a temporary 10,000-file hardlink snapshot under `/home/paul/Pictures/.sift-gpui-10k` (created and removed) and logged `loaded 10000 of 10000 images ... (Material Design 2, virtualized grid)`, stayed running until timeout. Originals untouched.
- Open: no pixel screenshot assertion; core service API wiring, Windows/macOS GPUI, release packaging still pending.

### Notes
- Local stable toolchain updated to Rust 1.101.0 (same as CI stable) because `gpui-macros 0.3.0` uses `str::trim_prefix_suffix` stabilized there.
- Root workspace `cargo test --locked` / clippy / release build now also compile `sift-gpui` on Linux (heavy first build; release build 7m14s locally); macOS/Windows compile only the stub.
- CI Linux build deps extended with `libwayland-dev`, `libxkbcommon-dev`, `libxkbcommon-x11-dev`, `libvulkan-dev`, `libfontconfig1-dev`, `libfreetype-dev` for GPUI; fontconfig dev headers were required by `yeslogic-fontconfig-sys`.

---

## 2026-12-25 - Phase 9: core service API, events/cancel, history, clap removal

### Achieved
- Added `crates/sift-core/src/service.rs`:
  - `CoreConfig` (data/cache/out dirs, roots, optional catalog/model dir, jobs) with catalog/model/frames path helpers.
  - `Engine::open` acquires data-dir lock, opens catalog, runs startup reconcile and journal JSONL repair; holds lock for session. `recovery()` exposes reconcile summary; `config()` accessor.
  - Service methods: `scan`, `plan_dedup`, `apply_dedup`, `plan_dates`/`apply_dates`/`dates`, `review`, `clean`, `undo`, `run`, `audit`, `eval`, `doctor`, `history`, `taxonomy_init`; semantic wrappers `models_fetch`, `embed`, `cluster`, `classify`, `organize`. Methods write manifests atomically and return reports.
  - `Engine::history` returns `HistoryEntry` rows from SQLite journal (`Catalog::journal_history`), newest first.
- Progress/cancel:
  - `CancelToken { new, cancel, is_cancelled }` and `ProgressEvent { op_id, phase, done, total, unit, message }`.
  - `Progress::events` is event-only service mode (no stderr, no progress file, no TTY read); `new_with_cancel` for CLI/tests; `op_id`, `is_cancelled`, `check_cancel`; events emitted on phase/updates/finish.
  - Cancellation checks added in scan walk/dates/hash, dedup plan stages, dates/timeline, mover batches, apply, undo batches/loop, review thumbnails, clean loop, run start, semantic entry points; new `ErrorCode::Cancelled` (`operation cancelled`).
- Clap removed from `sift-core` dependency; CLI defines `CliProgressMode`, `CliGranularity`, `CliAuditFormat` ValueEnum wrappers converting to core enums.
- CLI `main.rs` refactored to thin `Engine` consumer for scan, dedup plan/apply, dates, run, review, clean, undo, audit, eval, doctor, taxonomy, models fetch, classify, organize, cluster, embed; status remains read-only lock-aware path.
- Docs updated: 02 architecture service layer/typed errors, 03 lock/service note, 07 CLI/service contract, 12 phase 9 complete/service prerequisite, WORKLOG.

### Verification
- `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings` default and `--features semantic`: clean.
- `cargo test --locked`: 80 core + 12 CLI integration + 4 GPUI tests pass; `cargo test --locked --features semantic -p sift-core`: 91 tests pass.
- New service tests: engine lock/release; scan/dates/undo flow with progress events + history; cancelled scan returns `cancelled`; progress event-only no progress.json and stable op_id; cancel token classification.
- CLI smoke: `--help`, `dates --help`, `audit --help` parse CLI wrapper enums; integration tests cover scan/apply/undo/crash recovery through Engine path.

---

## 2026-12-25 - Phase 10: GPUI Linux desktop MVP on Engine API

### Achieved
- Service additions: `Engine::overview()` (catalog counts + manifest summaries + history count), `stats()`, `roots()`, `ErrorCode::as_str()`.
- GPUI crate now depends on `sift-core` and `directories`; rewritten `crates/sift-gpui/src/app.rs` around the Engine service API:
  - Worker thread owns `Engine` (data-dir lock + catalog), handles Open/Refresh/Scan/Dates plan/apply/Dedup plan/apply/Review/Undo; sends `Opened`, `OpenFailed`, `Progress`, `Finished`, and throttled `Sync` overview/history messages. UI foreground polls channel via GPUI background timer and updates state.
  - Screens: Library (virtualized 10k grid, filter tabs, choose root, rescan), Overview (catalog/plan/date/history metrics, SCAN ROOT, refresh), Plan (Dates/Duplicates/Review tabs; dry-run plan buttons; confirm panel before Apply Dates / Apply Dedup; review page generation), History (journal rows with status colors; confirm before Undo; refresh), Settings (Year/Month/Week granularity, folder paths, policy notes).
  - Progress sheet screen with phase/done/total/progress bar/message and CANCEL token; typed error banner with code + dismiss; result banner; startup recovery note; engine offline gate with retry.
  - Kept Material Design 2 palette/Roboto/4dp/app bar/nav tabs/cards and bounded 48-image LRU image cache.
- Added headless `model.rs` view model with reducer methods and tests (navigation/confirm, progress/payload, cancel/error, sync); added worker integration test (open, pre-cancelled scan typed `cancelled`, scan, plan dates dry-run, apply dates, undo, history sync).
- Docs updated: README GPUI section, 02 workspace layout, 03 interface, 12 UI architecture Phase 10 status/questions, WORKLOG.

### Verification
- `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings` default+semantic: clean.
- `cargo test --locked`: 80 core + 12 CLI integration + 8 GPUI lib model/design/library + 1 GPUI worker binary test pass; semantic core 91 tests pass.
- Wayland smoke with temp `SIFT_DATA_DIR`/`SIFT_CACHE_DIR`/`SIFT_OUT` and real archive folder: `sift-gpui` opened, worker created catalog + `.sift.lock` in temp data dir, stayed alive until timeout with no stderr errors; temp dirs removed.
- CLI fallback unaffected; Engine lock means open GUI blocks CLI writers by design.

---

## 2026-12-25 - GPUI desktop polish: icon sidebar, asymmetric bento, photo preview

### Achieved
- Light and dark palettes from seed `#4A7C59` with System, Light, and Dark theme modes. Saved UI settings (`ui.settings.json`) for theme, sidebar open state, tile size, details panel, and last screen. Header has only the theme toggle button.
- Background thumbnail cache with two 256 px grid workers and one 1600 px preview worker. Cache key uses path, size, modified time, and target size. Atomic temp write and rename.
- Sidebar uses icons and labels at 224 px when open. It uses icons only at 56 px when closed. Removed the sidebar resize handle, drag state, width setting, and mouse resize code. Old settings files with `sidebar_width` still load.
- Replaced the fixed wide-first grid with deterministic two-row bento bands. Bands contain mixed 2x2, 2x1, 1x2, and 1x1 tiles, cover every cell with no overlap, and stay stable for each column count. Layout is cached and rebuilt when item count or columns change.
- Click a photo to open a full-window preview overlay. It loads a cached 1600 px image, blocks input to the grid below, prefetches the next photo, and moves with Previous/Next buttons or arrow keys. `Esc` or Close returns to the grid.
- Keyboard shortcuts: `Ctrl+B`, `Ctrl+F`, `Ctrl+I`, `Ctrl+R`, `Ctrl+-`, `Ctrl+=`, `Ctrl+0`, `Ctrl+Shift+S`, `Esc`.
- Docs updated: README desktop section; roadmap appended with the current changes.

### Verification
- `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings`: clean.
- `cargo test --locked`: 80 core + 12 CLI integration + 15 GPUI lib + 1 GPUI worker tests pass. `cargo test --locked --features semantic -p sift-core`: 91 tests pass.
- Critical tests: bento bands cover all cells without overlap and vary by band; old settings JSON with `sidebar_width` loads; thumbnail generation and cache key. No extra preview UI tests.
- Wayland smoke with temp `SIFT_DATA_DIR`/`SIFT_CACHE_DIR`/`SIFT_OUT`, old dark settings JSON, and 30 real images: app loaded 30 of 1,328 images, ignored `sidebar_width`, generated 7 cached thumbnails, and stayed alive until timeout.
- Open check: manual visual review for sidebar collapse, bento shapes, and preview overlay.

---

## 2026-12-25 - GPUI grid expansion replaces full-window preview

### Achieved
- Removed the full-window preview overlay, scrim, Previous/Next/Close buttons, arrow-key preview navigation, focus swap, and 1600 px preview requests.
- Clicking a grid tile now expands it in place inside the bento layout: 5x5 cells at 5 or more columns, 4x4 at 4, 3x3 at 3, and 2x3 at 2. The expanded band uses a cached 1024 px thumbnail from the large worker; normal tiles stay at 256 px.
- Clicking another tile moves the expansion. Clicking the expanded tile again or pressing `Esc` collapses it. Filter or search changes clear selection when the selected photo is hidden.
- Layout cache key now includes the selected filtered position. Bands before the expanded tile keep the normal layout; tiles after it flow below. Switched the virtualized grid from `uniform_list` to GPUI `list` so expanded bands can have variable height, and preserved the scroll anchor across layout resets.
- Docs updated: README grid interaction text; roadmap appended with the in-grid expansion update; WORKLOG appended.

### Verification
- `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings`.
- `cargo test --locked`: 80 core + 12 CLI integration + 16 GPUI lib + 1 GPUI worker tests pass. `cargo test --locked --features semantic -p sift-core`: 91 tests pass.
- Critical tests: expanded layout covers every item once with no overlap, clamps tile span per column count, keeps prefix bands equal to normal layout, and collapses to normal layout. Thumbnail test covers both 128 px and 1024 px worker paths.
- Wayland smoke with temp folders and real images: app loaded, generated thumbnails, and stayed alive until timeout.
- Open check: manual visual review for expanded tile sizing, scroll behavior, and click/collapse interaction.

---

## 2026-12-25 - Smooth dynamic in-grid expansion

### Achieved
- Dynamic span: `expanded_span(columns, view_height, cell, gap)` fits rows to the visible grid height (2 to 5 rows), caps columns at 5 and the column count, and drops from 5 to 4 columns on a 6-column grid to keep 2 neighbor columns.
- Anchored layout: `bento_bands_expanded` now takes `ExpandedTile { item_index, cols, rows }`. It finds the clicked tile's old column center, clamps the expanded block to grid bounds, and packs following items into deterministic strip slots beside the expanded tile. Remaining items continue in normal bands below. Bands before the clicked band stay identical.
- Smooth layout transition: `toggle_tile` captures old bands, old scroll position, new bands, and centered target scroll. `GridTransition` runs for 220 ms with ease-out cubic and a 16 ms ticker. During the transition, a clipped overlay renders visible old/new tiles at interpolated `TileRect` positions and sizes, fades entering/leaving tiles, and eases scroll. The normal virtualized `list` resumes after the transition.
- Collapse reverses the animation. Clicking another tile retargets it. Filter, search, navigation, geometry changes, and density changes cancel it. Clicks are ignored while a transition runs.
- Tests added or updated: dynamic span fit, expanded anchor contains old tile center, side-strip packing covers each item once with no overlap, prefix bands stay normal, collapse restores normal layout, and transition rect interpolation hits both endpoints.
- Docs updated: README grid interaction text; roadmap appended; WORKLOG appended.

### Verification
- `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings`.
- `cargo test --locked`: 80 core + 12 CLI integration + 16 GPUI lib + 2 GPUI app/worker tests pass. `cargo test --locked --features semantic -p sift-core`: 91 tests pass.
- Wayland smoke with temp folders and real images: normal launch generated thumbnails; a temporary auto-click hook exercised expand and retarget transitions without panic, then was removed.
- Open check: manual visual review for animation feel, side-strip packing, and scroll centering.

---

## 2026-12-25 - Dimension-aware bento expansion

### Achieved
- Aspect-aware span selection: `expanded_span_for_aspect(columns, view_height, cell, gap, aspect)` tries candidate rectangles inside the visible grid footprint (columns capped at 5 with the 6-column 4-wide rule; rows fit window height clamped 3 to 5). It classifies landscape (`>= 1.1`), portrait (`<= 0.91`), and square, keeps orientation-matching candidates within 15% log aspect error, and picks the largest area; fallback picks closest aspect. Unknown aspects use square fallback.
- Dimension metadata: `ThumbnailStore` records decoded `(width, height)` per image and exposes `dimensions()`. App caches `(path, modified time)` dimensions with a header-only fallback probe (`probe_image_dimensions`). Rescan clears the cache. Details panel shows `Width x Height · Orientation`.
- Rendering: expanded tile uses `ObjectFit::Contain` for the full photo; normal tiles stay `Cover`; transition overlay uses `Contain` for old/new expanded tiles. Adaptive thumbnail request uses 1024 px normally and 1536 px when expanded tile width exceeds 1024 px.
- Tests updated: orientation examples for landscape, 16:9, portrait, square, tall grid, extreme panorama, unknown aspect; layout coverage for wide and tall spans across all column counts; thumbnail test asserts decoded dimensions; transition helper test covers thumbnail size buckets.
- Docs updated: README expansion and details text; roadmap appended; WORKLOG appended.

### Verification
- `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings`.
- `cargo test --locked`: 80 core + 12 CLI integration + 17 GPUI lib + 2 GPUI app/worker tests pass. `cargo test --locked --features semantic -p sift-core`: 91 tests pass.
- Wayland smoke with temp folders and real images: temporary auto-click hook exercised aspect-aware expand and retarget transitions without panic, then was removed.
- Open check: manual visual review for landscape and portrait shapes, full-photo fit, and animation feel.
---

## 2026-12-26 - One-window Material 3 expressive desktop redesign

### Achieved
- Replaced sidebar/header with one-window custom title bar: app mark, centered floating pill tabs, hamburger, minimize, maximize, close. Removed sidebar actions, Overview/Plan/Settings screens, side details panel, and `Ctrl+B`/`Ctrl+I`.
- Tabs: Library, Sort, Dedup, History, plus AI when `sift-gpui` is built with `--features semantic`. Settings, Audit, Doctor live in hamburger menu. Settings is an overlay.
- `design.rs`: removed hardcoded MD2 palette; added seed-based Material 3 light/dark role generation, rounded tonal cards, pill controls, 56 px titlebar, flat surfaces. Shared app palette updates from dynamic color swatches in Settings; persisted seed color in `ui.settings.json` with old-field compatibility.
- Library no longer scans `.` on launch. Empty state says `Choose pictures folder`; picker scans selected folder (auto catalog scan), persists library root, and prompts for output folder. Output path has no GUI default; every apply confirmation shows destination and Change.
- Exposed backend actions in compact tabs: Library scan/rescan, Sort Year/Month/Week preview/apply, Dedup kind toggles/preview/stage/clean/review, optional AI model download/index/cluster/label/plan/apply, History undo, menu Audit/Doctor. Video files are indexed into the gallery and get ffmpeg frame thumbnails.
- Core: `Engine::set_out_dir` lets worker update destination without restart; `fsutil::place_no_replace` now always copies through synced temp + no-replace rename and never hardlinks; organize/cluster stop creating hardlink outputs. Added `place_never_creates_hardlinks` test.
- Docs: README desktop section, 02 architecture write path/UI, 03 constraints, 12 UI architecture, roadmap update, this entry.

### Verification
- `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings` pass.
- `cargo test --locked` pass: core 81, CLI integration 12, GPUI lib 17 + bin 2.
- `cargo build -p sift-gpui` and `cargo check -p sift-gpui --features semantic` pass.
- Wayland smoke with empty data/cache dirs: app opened, worker created catalog and lock, no stderr; screen capture showed custom titlebar/pill tabs/empty Library/menu overlay. Output folder selection and real-folder pilot remain manual checks.
---

## 2026-12-26 - Focused duplicate/date/tag workflow and history grouping

### Achieved
- UI shell: removed persistent logo/name; always-visible floating pill tabs now labelled Photos, Duplicates, Dates, Tags (semantic build), History; menu Close + About sift last. Fixed comfortable sizes (48px controls, 64px title bar, 44px pills, 16px body, 28px metrics). Removed density setting/toolbar actions; Photos has one media count.
- Duplicates: auto plan on entry and kind changes; standard match labels; in-app carousel with keeper/duplicate previews, Keep both / Remove copy, persisted per-copy decisions and one Remove N copies action.
- Dates: granularity changes auto-preview; removed Preview button.
- Tags: structured tag editor with add/remove and prompt words; Download model + Tag photos (embed then classify) + Copy tagged; removed separate index/cluster/label/plan/apply buttons from primary UI.
- History: operation cards grouped by op_id and selective Undo per operation; removed per-file table and refresh button.
- Core: review decisions schema v2 per-copy `remove`, `load_review_groups`, `save_review_decisions`; `clean` honors v2 decisions for all groups; mover/clean/organize/cluster share operation ids per action; `operation_summaries`, `undo_operation`; structured `TaxonomySpec` load/save. Tests added for per-copy decisions, clean decisions, taxonomy roundtrip; GPUI worker test covers selective undo.
- Docs updated: README desktop section, 02 architecture, 03 constraints, 12 UI architecture, roadmap, WORKLOG.

### Verification
- `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings`, `cargo test --locked -p sift-gpui` pass.
- Semantic check `cargo check -p sift-gpui --features semantic` pass.
- Core targeted tests pass: review v2, clean decisions, taxonomy spec save.
- Wayland smoke screenshot showed no logo, top pill bar, comfortable controls.


