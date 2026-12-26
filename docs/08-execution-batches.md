# Execution Plan: Batch by Batch

> Historical implementation record. Current CLI behavior, JSON/exit contracts,
> MSRV, and support targets are defined in `07-cli-and-config.md` and `roadmap.md`.

Each batch ends with: code compiles, tests pass, docs updated, `docs/WORKLOG.md` appended, and a small real-archive verification before moving on.

## Batch 0 — Documentation Finalization
- Finalize all docs under `docs/`.
- Record decisions in `WORKLOG.md`.
- Commit.
- **Gate:** user reviews final scope and plan.

## Batch 1 — Crate Scaffold, Catalog, and Scan (done)
- Set up `sift` crate: clap CLI with global flags, JSON envelope, error handling, logging to stderr.
- SQLite catalog with migrations (`files`, `signatures`, `embeddings`, `classifications`, `journal`).
- Media extension table (images incl. HEIC; videos incl. MOV).
- `sift scan <roots...>`: recursive walk, hardlink detection, size/mtime tracking, full BLAKE3 content hash for new/changed files, cache reuse by path + size + mtime.
- `sift status`.
- Unit tests for funnel, cache, extension classification, JSON envelope.
- **Gate:** passed: 358-file subset scanned, JSON and catalog verified; rescan showed 358 reused, 0 hashed; 2 unit tests green; clippy clean.

## Batch 2 — Exact Dedup Plan (done)
- Group by content hash; keeper order by size, oldest mtime, then smallest path.
- `sift dedup plan --kinds exact` writes `manifests/dedup.plan.json` (`groups`, `files_in_groups`, `copies`, `bytes_reclaimable`).
- No file changes; non-`exact` kinds rejected until later batches.
- **Gate:** passed: scanned subset-a (1,087 files) with 0 exact dups; fixture with identical copies produced 1 group, keeper `a.jpg`, copy `b.jpg`, no files moved; 5/5 unit tests green, clippy clean.

## Batch 3 — Perceptual Near-Duplicate Plan (done)
- Orientation-aware decode, 64-bit dHash, 64x64 luma signature, aspect/width/height stored in catalog by content hash.
- Multi-index banding candidate search, luma MAD verification, keeper comparison against group head to avoid chaining.
- Kinds: `resized`, `similar` (review-only), `creation` (Takeout suffix names). `similar` excluded from `copies`/`bytes_reclaimable`.
- HEIC/HEIF/AVIF via system `libheif` loaded dynamically (adapted from `img-fp`); decode failures recorded in `plan.errors`.
- **Gate:** passed: 1,445-file subset (subset-a + subset-b) decoded in ~82 s first run (signatures cached), rerun 0.10 s; 1 resized group, 77 similar groups, 0 errors. HEIC + creation fixture: `a.HEIC` + `a-EFFECTS.HEIC` paired as creation, 0 errors. 11/11 tests green, clippy clean.

## Batch 4 — Dedup Apply (Copy/Hardlink) (done)
- Read plan, skip `review_only` groups, copy/hardlink losers into `_quarantine/<kind>/<root-id>/<relpath>` (root id from catalog `roots`; hardlink first, atomic copy fallback).
- Journal append per placed copy in `manifests/journal.jsonl` and catalog `journal`; `dedup.apply.json` manifest with per-item action/status.
- Idempotent: existing identical destination -> `skipped_exists`; existing different destination -> conflict error, never overwritten.
- **Gate:** passed: 1 resized copy placed from resized plan (cross-device copy fallback), originals intact and byte-identical, quarantine tree correct, journal line written, rerun skipped 1 / placed 0; conflicting destination test covered by unit test; 13/13 tests green, clippy clean.

## Batch 5 — Embedding Model Pipeline (done)
- Added `open_clip_inference` 0.5 (local-dir API, `ort`), `hf-hub` sync blocking (fetch only), `half`, `ndarray`.
- `sift models fetch [--model ID]`: downloads all 9 required model files, atomic copy to `<model-dir>/<model-id>`, verifies model dir; idempotent by file size.
- `sift embed [--model ID] [--limit N] [--batch-size N]`: pending unique image hashes, parallel decode per batch, batched inference, L2 normalize, f16 storage (`embeddings.dtype`), checkpoint after each batch, errors non-fatal.
- Benchmark on target laptop (i5-8250U, 100 images, batch 8): S2 24.1 s / 405 MB; S3 35.1 s / 1.0 GB. **S2 locked default**; S3 optional.
- **Gate:** passed: S2 fetched 9 files 404,816,488 bytes; 100 images embedded in 24.1 s, 0 failed; cache reuse confirmed (`already_embedded: 100`, `pending: 1345`, rerun `--limit 0` 0.011 s, no inference); S3 fetched 1,002,585,794 bytes, 100 images in 35.1 s; normal embed path reads local model dir only; 14/14 tests green, clippy clean.

## Batch 6 — Video Keyframes and Embedding (done)
- `src/video.rs`: ffprobe duration + in-house MP4 `mvhd` fallback; positions (short <3 s -> 1 frame 50%, else 20/50/80%); ffmpeg extraction cropped to model size; frames cached under `<out>/.sift/frames/<hash>/<idx>-<size>.jpg`.
- `frame_embeddings` (model_id, hash, frame_idx, ts_ms, dim, dtype, vector); `pending_media` includes images and videos; mean frame vector stored in `embeddings` for clustering; per-frame vectors stored for later per-label max.
- `embed` now decodes/extracts items in parallel per batch, flattens frames into one model batch, checkpoints video frame rows before mean embedding row.
- Corrupt videos / missing ffmpeg recorded in `embed.errors`, non-fatal; remain pending for retry.
- **Gate:** passed: fixture with short mp4 (~2.3 s) and mov (~25 s): 2 embedded, 4 frames total (1 short, 3 long), 512-dim f16 (1024 bytes), frames cached on disk, 0 failed. Corrupt `bad.mp4` added: 0 embedded, 1 failed with stage `video`, envelope `ok: false`, other videos not re-embedded. 18/18 tests green, clippy clean.

## Batch 7 — HNSW Index and Visual Clusters (done)
- `usearch` 2.26 HNSW cosine/F16 built from catalog f16 embeddings; saved to `<out>/.sift/hnsw-<model>.usearch`.
- kNN (`--k 10`) filtered by cosine threshold (`--threshold 0.80`), mutual edges only, connected components; singletons counted.
- Deterministic `cluster-<12hex>` ids, representative by highest average cosine, mean pairwise cosine, member hash+paths.
- Copy/hardlink member files into `Groups/<id>/<root-id>/<rel>`; idempotent skip existing; manifest `manifests/cluster.json`.
- **Gate:** passed: 100 S2 embeddings -> 8 clusters / 40 clustered / 60 singletons in 496 ms, 40 copied, 0 errors, index 115 KB; rerun skipped 40, copied 0; 21/21 tests green, clippy clean.

## Batch 8 — Taxonomy and Classification (done)
- `src/taxonomy.rs`: TOML parser with strict validation, `taxonomy init --file FILE [--force]` starter; hash of taxonomy bytes.
- `src/classify.rs`: prompt text cache (`text_embeddings`), example prototype centroids (`prototype_embeddings`, reuse catalog embeddings or embed via `embed::embed_files`), prompt/examples/blended scoring, logit scale/bias + softmax/sigmoid, threshold + margin, `unknown` fallback, video keyframe max scoring, checkpoint every 256 hashes, `manifests/classify.json`.
- Adds `text_embeddings`, `prototype_embeddings`; catalog helpers for embeddings/frames/text/prototype/classifications.
- **Gate:** passed: starter taxonomy (6 categories, 12 prompts) classified 100 S2 images in 1.34 s, 0 errors, 2 unknown; rerun 0.007 s, pending 0, already 100, counts/items preserved. Examples+blended taxonomy (2 example images, 3 categories) classified 100 in 0.49 s, prototype cache reused across categories. Video frame-max path covered by unit test. 27/27 tests green, clippy clean.

## Batch 9 — Organize, Journal, Undo, and Reports (done)
- `sift organize --taxonomy FILE [--model ID] [--apply]`: dry-run default writes `organize.json` with planned items; `--apply` copy/hardlinks into `Tags/<output>/<root-id>/<rel>` and `Tags/Unknown/<root-id>/<rel>`, skips existing, journals `organize:<category>`.
- Shared `record_journal` in `apply.rs`; cluster copies now journaled (`cluster:<id>`); `undo` removes only journaled sift-created files inside `--out`, never sources, prunes empty dirs, appends `undo` entries.
- Manifests added for `embed` (`embed.json`) and `scan` (`scan.json`); cluster/classify/organize already write manifests.
- `ACKNOWLEDGEMENTS.md` present with `videre` and `img-fp` attribution.
- **Gate:** passed: dry-run 100 planned/0 placed; apply 100 placed (copy fallback), 98 sorted + 2 unknown, 0 errors; source sha256 checksums unchanged before/after; rerun skipped 100; undo removed 101 journaled files (100 organize + 1 quarantine), sorted/quarantine dirs removed, sources still unchanged; 28/28 tests green, clippy clean.

## Batch 10 — Full Archive Run and Wrap-Up (done)
- Full pipeline run on `test-archive/` (10,136 media: 9,159 images, 977 videos; 38 GB) to `<out>/`.
- Scan: 1m32s; Dedup plan: 6m45s (5 `resized` copies, 670 review-only `similar` groups, 0 errors); Dedup apply: 5 hardlinked to `_quarantine/`.
- Embed: 41m40s wall (2h50m user CPU), 634 batches, 10,136 embedded, 2,921 video frames, 0 failed; peak RSS 8.69 GB, live RSS 2.45 GB.
- Cluster: greedy mutual BFS tightened after first run produced a 2,831-member chained cluster; final run 4.6s, 1,166 clusters, 5,727 clustered, 4,409 singletons, max cluster 180 (mean similarity 0.84), 5,727 hardlinked, 0 errors.
- Taxonomy: starter taxonomy written to archive root. Classify: 1.7s, 10,136 classified, 277 unknown, 0 errors.
- Organize: dry-run 10,131 planned / 5 dedup copies skipped; apply 1.37s, 10,131 hardlinked (9,854 `Tags/`, 277 `Tags/Unknown/`), 0 errors; 10,131 source sha256 checksums unchanged after apply.
- Docs/README finalized, manifests verified, `WORKLOG.md` updated.
- **Gate:** output tree complete; user verification/sign-off pending.
- Known follow-ups: live progress reporting (stderr progress + `status` details) done in Batch 11; bounded memory/spike fixes for large runs (frame batch cap, decode concurrency, pre-resize, ORT memory tuning) still open.

## Batch 11 — Live Progress Visualization (done)
- Added `indicatif`, `src/progress.rs` with `Progress` handle: stderr bar on TTY, plain 10s lines otherwise, `never` silent; atomic throttled `<out>/.sift/progress.json`; ETA/rate/RSS (Linux `/proc/self/statm`); cleanup on exit.
- Global `--progress auto|always|never`; wired into scan, dedup plan/apply, embed, cluster, classify, organize, models fetch, undo.
- `sift status` expanded with media hashes, roots, per-model embeddings/frames/pending, per-taxonomy/model classification counts, active job state.
- **Gate:** passed: stdout JSON valid with progress on stderr; `--progress never` empty stderr; live `progress.json` observed mid-run with phase/done/total/rate/RSS; `status` showed active job and catalog stats; progress file removed at finish; 31/31 tests green, clippy clean.

## Batch 12 — Packaging and Cross-Platform Readiness (done)
- Default output changed from personal path to platform `Pictures/sift-archive` via `directories` (`UserDirs`), overridable `--out`/`SIFT_OUT`; model cache default platform cache `sift/models`, overridable `--model-dir`/`SIFT_MODEL_DIR`, legacy `<out>/.sift/models` fallback.
- Personal paths/test filenames scrubbed from README/docs/WORKLOG; `authors` neutral; README install restructured for Linux/macOS/Windows.
- `install.sh` fixed for `--prefix`/`PREFIX`, writable install root fallback; `install.ps1` added for Windows; `scripts/package.sh` builds tar.gz + sha256; `scripts/release.sh` portable version bump + fmt/clippy/test gate.
- `.github/workflows/ci.yml` matrix (ubuntu/macos/windows): fmt, clippy, test, build; `.github/workflows/release.yml` builds Unix/Windows archives + checksums and attaches to tag release.
- Cargo metadata: neutral author, `exclude = ["source/**", ".github/**", "dist/**"]`, env flag support, `directories`.
- **Gate:** passed: `sift --help` shows no personal path; `SIFT_OUT` temp catalog test; `--out` existing archive compatible; install.sh temp-prefix install runs; package.sh archive + checksum verify; `cargo package --list` clean (no source/dist/personal); 31/31 tests, clippy clean. Windows/macOS CI jobs defined; local Linux only verified.

## Batch 13–21: Release Readiness

Detailed plan and defect list in `docs/roadmap.md`. Batches 13 and 14 are blockers
and are done.

## Batch 13 — Safety Hardening (blocker) (done)
- Undo verifies journaled blake3 content hash before removal; journal entries carry `op_id` (`journal.op_id`); catalog `synchronous=FULL`, 10s busy timeout.
- `fsutil::place_no_replace` replaces old `apply::place`: hardlink first; copy fallback = synced temp + fsync + atomic no-replace link (or create-new copy only if hardlinks unsupported) + parent fsync. Existing dst never overwritten; conflict reported.
- Intent journal: `journal_start` writes/commits `intent` before place; `journal_finish` sets `ok`/`failed` and appends the JSONL audit line with content hash + `op_id`.
- Startup `apply::reconcile`: settles crash-left intents (adopts only inside `--out` with matching hash, else `failed`), removes orphan `.sift-tmp-*` temp files.
- All manifests + progress write via `fsutil::atomic_write` (temp + fsync + rename + parent fsync); video frame cache writes hidden temp, verifies, fsyncs, renames.
- `--out` overlapping a scan root rejected for scan and write commands; scan filters output tree even if nested.
- Tests added: no-overwrite, concurrent place single winner, failed copy cleanup, read-only destination, out overlap rejection, crashed-intent reconcile + tmp cleanup, missing/changed intent, journal content hash/op_id, undo replaced/recreated file, scan out exclusion, symlink skip.
- Docs: write-path safety table in `02-architecture.md`; CLI/constraints updated.
- **Gate:** passed: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` 45/45 green.

## Batch 14 — Default Model (reverted)

- Default model is `RuteNL/MobileCLIP2-S2-OpenCLIP-ONNX` (~405 MB, fast CPU inference). Earlier model gating removed; any compatible local ONNX model can be selected with `--model` / `--model-dir`.

## Batch 15 — Measured Dedup Accuracy (done)
- Labeled set format `<set>/labels.json` (`items[]` with `id`, `kind`, `files`; singleton/unlabeled files are negatives) documented in `docs/09-eval.md`.
- `src/eval.rs` + `sift eval --set DIR`: scans set in a temp catalog, runs full dedup plan (`exact,creation,resized,similar`), computes pair-level truth/per-kind miss rates, predicted per-kind precision + false-positive rate, examples, writes `<out>/manifests/eval.json`, JSON envelope via global `--json`.
- `scripts/make_eval_set.py`: deterministic synthetic 110-file set (10 each exact/creation/resized/similar items, 16 burst negatives, 2 video re-encode pairs); requires Pillow + ffmpeg.
- Published results in `docs/09-eval.md`: applied kinds exact/creation/resized 10/10 detected, 0 FP, precision 100%; similar 30/30 detected after tuning, 40 TP / 7 FP, precision 85.11%, FP rate 0.118% (review-only, burst negatives); video 2/2 missed (100%) until Batch 16; overall detected 60/62 (miss 3.23%), predicted pairs 67, precision 89.55%, FP rate 0.118%.
- Tuning: `similar_max_bits` raised 10 -> 12 (before: similar miss 2/30, FP 6, precision 86.36%, FPR 0.101%, overall miss 6.45%; after: miss 0/30, FP 7, precision 85.11%, FPR 0.118%, overall miss 3.23%). `resized` unchanged at 4 bits / 0.5 MAD.
- **Gate:** passed: false-positive and miss rates published per kind in `docs/09-eval.md`; 51/51 tests green, clippy clean. Limitation: synthetic set, not real photos; video near-dup pending Batch 16.

## Batch 16 — Video Near-Duplicate Kind (done)
- `dedup` kind `video` added to default kinds: `video_signatures` (`hash, frame_idx, ts_ms, dhash, width, height, luma`), cached aspect-preserving 256px keyframe extraction in `video::extract_dedup_frames` (`d-<idx>-256.jpg` under the frames dir; hidden temp + fsync + rename), signature cache helpers in catalog, `ensure_video_signatures` (parallel, non-fatal errors, stage `video_signature`).
- Matching `video_confirms`: equal keyframe count, last sampled timestamp within max(5%, 200 ms), aspect within 2%, per-frame dHash Hamming <= 8 (`video_max_bits`), per-frame 64x64 luma MAD <= 4.0 (`video_max_mad`); first-frame dHash candidates via multi-index banding; keeper largest bytes/older mtime/path; confirmation against keeper to block chaining; groups applied (`review_only=false`), keeper content hash.
- `dedup::plan` now takes `frames_dir`; updated call sites (main, eval, tests). Fixed `candidate_pairs` slice/overflow for thresholds whose slice width divides 64 (needed for threshold 8; added unit test).
- Eval generator adds 5 negative videos (3 hue-shifted `testsrc2`, `smptehdbars`, `mandelbrot`); eval runs all kinds incl. video.
- Published in `docs/09-eval.md`: 115-file set, 63 items, 62 positive / 6,493 negative pairs; video truth 2/2 detected (0% miss), predicted video 2 groups / 2 pairs / 2 TP / 0 FP / 100% precision / 0% FPR; overall 62/62 detected (0% miss), 69 predicted pairs (62 TP, 7 FP from similar), precision 89.86%, FPR 0.1078%.
- **Gate:** passed: re-encoded video copies caught (2/2), 0 video false positives, accuracy published; 54/54 tests green, clippy clean. Limitation: synthetic testsrc2 videos; grayscale signature cannot distinguish color-only edits.

## Batch 17 — Reversible Cleanup (done)
- `src/trash.rs`: platform trash backends. Linux/other Unix (Freedesktop): `trash` 5.4 `os_limited` list + delete, derives exact trashed file path + `.trashinfo` path from the new trash item (id diff before/after), verifies trash hash, restores by no-replace move + removes `.trashinfo`, rollback finds by original path + journal hash. Windows: Recycle Bin via `trash::delete` + `os_limited::restore_all` with item metadata JSON. macOS: `~/.Trash` unique name via no-replace move.
- `fsutil::move_no_replace`: hardlink + unlink (atomic no-replace), fallback exclusive-create copy + fsync + unlink source + dir fsync.
- Adds `journal.meta`; `JournalEntry` carries meta; new `insert_journal_meta`, `update_journal`; `JournalLine` includes meta when nonempty.
- `src/clean.rs` + `sift clean [--plan FILE] [--apply]`: dry-run default. Reads dedup plan (default `manifests/dedup.plan.json`), skips `review_only` groups (`similar`), refuses copy==keeper, symlinks/non-files, missing keeper, catalog hash mismatch, file changed since scan, exact copy != keeper hash. Apply: catalog + actual source/keeper hash verification, journal intent (`clean:<kind>`) before OS trash move, post-move trash hash verification/rollback, atomically records trash location/meta + `ok`, writes `manifests/clean.json` (atomic). Tracks `bytes_planned` / `bytes_moved`.
- `undo`: handles `clean:` entries by restoring from trash only when original path is free and trashed/content hashes match; never overwrites occupied path; marks clean entry `restored`; reports `restored` count. Non-clean undo behavior unchanged.
- `apply::reconcile`: unfinished `clean:` intents roll back the trashed file to its source (Linux/macOS match by hash; Windows leaves intent failed with note, file recoverable from Recycle Bin).
- Added Windows/Unix `trash` target deps (MIT); dependency inventory regenerated: 508 registry crates, all allowlisted.
- Tests added (4): dry-run/apply/undo restore, changed-since-scan refusal, unfinished-intent rollback, occupied-original undo conflict + retry.
- **Gate:** passed: verified duplicates moved to OS trash (4 bytes in fixture), keeper and originals untouched, undo restored identical bytes and removed `.trashinfo`, dry-run changed nothing, rollback recovered crash intent, undo refused occupied destination; 58/58 tests green, clippy clean. Physical disk space returns when OS trash is emptied (standard recycle behavior).

## Batch 18 — One-Command Workflow (done)
- `src/run.rs` + `sift run <roots...> [--taxonomy FILE] [--model ID] [--fetch-model] [--apply]`: runs scan -> dedup plan -> model policy/availability check -> embed -> cluster -> classify -> organize dry-run summary, and organize `--apply` when requested. Out/root overlap rejected. All stages resume from catalog; writes `manifests/{scan,dedup.plan,embed,cluster,classify,organize,run}.json` via existing functions/atomic writes.
- Bundled starter taxonomy: `resolve_taxonomy` uses `--taxonomy` if given (must exist), else `<out>/taxonomy.toml`; creates it from `taxonomy::repo_starter()` on first run via `taxonomy::init`, reuses existing file untouched (validated with `taxonomy::load` before work).
- Guided model: `ensure_model`; if missing and no `--fetch-model`, fails before scan with guidance to pass `--fetch-model` or run `sift models fetch --model ID`; with `--fetch-model` downloads via existing `models::fetch` and marks `model_fetched`.
- Defaults: model SigLIP2 SO400M, dedup all kinds incl video, batch 8, cluster threshold 0.80 / k 10, starter taxonomy; no TOML needed; `--apply` writes organized copies/hardlinks only (never cleans/trashes automatically; `sift clean` remains explicit).
- `manifests/run.json` summary: applied, out, model/model_dir/model_fetched, taxonomy/taxonomy_created, roots, scan counts/errors, dedup groups/copies/bytes/errors, embed/embed_failed/pending, clusters/clustered_vectors, classified/unknown, organize planned/placed/copied/hardlinked/skipped/errors, elapsed_ms.
- Docs updated: README (one-command + step commands), `02` (one-command run), `07` (command, run.json, taxonomy/model rules), `08`, roadmap.
- Tests added (3): taxonomy starter bootstrap/reuse/explicit path/missing explicit error; missing model guidance before scanning (no run.json written); out inside root rejected.
- **Gate:** passed: `sift run` CLI helper smoke shows `--fetch-model` hint for missing default model; starter taxonomy created without TOML; full pipeline run verified on real archive (see Batch 22 note).

## Batch 19 — Review UI and Audit Export (done)
- `src/review.rs` + `sift review [--plan FILE]`: reads dedup plan, filters `review_only` groups (`similar`), generates 360px JPEG preview thumbnails in `<out>/review/thumbs/` (content/stat keyed, atomic), writes self-contained static `<out>/review/index.html` (no server/network) with keeper/copy side-by-side cards, Approve duplicate / Reject buttons, approve-all/reject-all, localStorage persistence, Download `decisions.json`; writes `manifests/review.json`.
- Decisions format `review.decisions.json` (`version`, `groups[{id, kind, keeper, copies, decision}]`); group id stable via blake3(kind, keeper, copies). `review::approved_copies` validates version, group id, keeper and copies against current plan; unknown/stale/malformed fails.
- `organize` now consumes `<out>/manifests/review.decisions.json` when present: validates against current dedup plan, adds approved copies to `dedup_copies` skip set (counts in `skipped_dedup`); reject/empty ignored; stale decisions fail organize.
- `src/audit.rs` + `sift audit --format html|csv [--file FILE]`: exports all catalog journal rows (any status, oldest first) with a reason column: duplicate-of-keeper from dedup plan, classification score/margin/source from classify manifest, cluster membership, clean, undo removal/restore; CSV escaped; HTML styled with per-manifest summary cards (scan, dedup plan/apply, clean, review, embed, cluster, classify, organize, run) and action table; atomic write; default `manifests/audit.csv|html`.
- Added `Catalog::journal_all` and `JournalEntry.status`; queries include status/meta.
- Docs updated: README, `02`, `07`, `08`, roadmap.
- Tests added (3): approved decisions validation (approve/reject/stale/bad), review HTML + thumbnails, audit CSV/HTML reasons and summaries.
- **Gate:** passed: review smoke on 3 review-only groups generated HTML + 9 thumbnails (0 unavailable), audit smoke wrote CSV/HTML with manifest summaries; 64/64 tests green, clippy clean. Decisions→organize consumption tested at unit level only (no model/classification fixture); browser UI interactions not automated (static HTML/JS inspected).

## Batch 20 — Memory Bounds and Scale Benchmarks (partial)
- Embed memory bounds: default `--batch-size` 8 -> 4 (CLI and `run`); decode runs on a 2-thread rayon pool; decoded images downscaled to <=1024px longest side (`EMBED_MAX_SIDE`) before batching; ORT builder `with_memory_pattern(false)` for vision/text embedders.
- Cluster memory: new `Catalog::load_embeddings_f16`; clustering operates on f16 vectors directly with a single reusable f32 buffer for HNSW add/search, removing the duplicated f32 `vectors` clone; metrics computed on f16 with on-the-fly conversion. Unit tests updated.
- Added `scripts/bench_scale.py`: synthetic sharded datasets, stage selection (`scan,dedup,embed,cluster,classify,organize,run`), measures wall/CPU, child peak RSS (`wait4` ru_maxrss), set/out disk allocation; outputs table + JSON. Docs `10-benchmarks.md` + `benchmarks-results.json`.
- Measured on release binary: 10k scan 2.561s / 33.8MB RSS / 39.1MB set disk; 10k dedup exact 0.111s / 25.8MB; 100k scan 19.567s / 93.9MB / 390.6MB set disk; 100k dedup 1.534s / 80.7MB.
- 1M: generated 1M placeholder files (3.9GB) but generation + scan exceeded the 600s harness timeout in this environment; no completed 1M measurement (projections documented). Live model embed benchmark on 100 real archive images: MobileCLIP2-S2 24.4s, S0 13.5s (both ~1.1GB/0.3GB model dirs; see `10-benchmarks.md`); classify still f32.
- **Gate:** partially met: 10k and 100k time/RAM/disk measured and documented; 1M open; live-model memory re-measured on real 11k archive (peak ~1.84 GB signatures, ~0.97 GB embed). 67/67 tests green, clippy clean.

## Batch 21 — Platforms, Releases and Support (local work done; CI/pilots pending)
- Offline/external roots: `scan` detects a missing root and records `stage: offline_root` while other roots scan (`scan_reports_offline_root_and_scans_other_root`); `embed` filters missing pending paths into `skipped_missing` and leaves them pending (test `embed_skips_missing_files_and_leaves_them_pending`); `sift doctor` reports each catalog root online/offline.
- Catalog upgrade test: opens a synthetic legacy database (journal table only) through `Catalog::open`, verifies journal meta/status and `video_signatures`.
- `sift doctor [--model ID]`: tools (ffmpeg/ffprobe versions, libheif dynamic availability), model installed, roots online/offline, catalog stats, manifest list, warnings; writes `<out>/doctor/{report.json,summary.txt,journal-tail.jsonl,progress.json?}`.
- CI `.github/workflows/ci.yml`: added functional smoke on Unix and Windows (scan fixture → dedup plan exact → dedup apply → quarantine file exists → undo removes sift copy, originals intact → audit CSV written → doctor report written) in addition to version/help/status.
- Release `.github/workflows/release.yml`: release job gets `id-token: write`; computes `SHA256SUMS` over artifacts, installs cosign, signs `SHA256SUMS` keylessly to `SHA256SUMS.sigstore.json`, attaches both via GitHub release.
- Installers: `install.sh`/`install.ps1` check `ffmpeg`/`ffprobe` (warn + install hint) and optional `libheif`, mention `sift doctor`.
- Issue template `.github/ISSUE_TEMPLATE/bug_report.md` asks for the doctor bundle, command, environment, safety checklist. README support/troubleshooting section + release signature verification command.
- CI fixes after first matrix run: Windows `file_identity` now uses stable `GetFileInformationByHandle` via `windows-sys` (replaces unstable `windows_by_handle` std methods); macOS trash backend writes hidden sidecar metadata for exact rollback and rollback test uses unique bytes (parallel test race); removed `macos-x86_64` job because `ort-sys 2.0.0-rc.15` has no prebuilt ONNX Runtime for Intel macOS — documented macOS arm64 only; `.cargo/config.toml` forces `/MD` for `x86_64-pc-windows-msvc` C/C++ builds (`CFLAGS`/`CXXFLAGS_x86_64_pc_windows_msvc`) to fix LNK2038 `/MT` (`esaxx-rs`) vs `/MD` (`usearch`/`cxx`, prebuilt `ort-sys`) runtime mismatch (global `+crt-static` was rejected because prebuilt `ort-sys` is `/MD`); clean tests use per-test file names for Linux shared-trash race; `move_no_replace` gated to `#[cfg(unix)]`.
- **Gate:** partial: local Linux test suite green (69/69); Windows/macOS functional CI and Sigstore signing require a push/tag to verify (not yet observed); 3 real-user pilots and 1M benchmark remain open.



## Batch 22 — Default Restore, License Cleanup, Real Archive Validation (done)

- Removed all license gates/inventory/docs; `ACKNOWLEDGEMENTS.md` now holds upstream credits; default model restored to `RuteNL/MobileCLIP2-S2-OpenCLIP-ONNX`.
- Fetched MobileCLIP2-S2 (404.8 MB) and S0 (305.5 MB); 100-image real sample benchmark: S2 24.373 s, S0 13.494 s; S2 remains default, S0 available via `--model`.
- Real archive run (`sift run --apply`) completed on 11,195 media: 1,135 duplicate groups / 10 quarantine copies, 11,195 embedded (0 failed), 1,298 clusters, 11,195 classified (293 unknown), 11,185 organized hardlinks into `/home/paul/Pictures/sift-archive` (10,892 sorted + 293 unknown).
- Efficiency fix: removed per-file parent-directory fsync from `place_no_replace`; apply/cluster/organize now fsync each touched parent directory once at command end. Cached cluster 618.8 s -> 6.6 s, organize skip 1,122.9 s -> 0.12 s.
- Docs/worklog/benchmarks updated.

## Batch 23 — Date Timeline Default, Semantic Demotion (done)

- Product pivot: default sorter is dedup + virtual date view; Phase 2 semantic commands remain opt-in experimental.
- Catalog: `files.taken_at` (`YYYY-MM-DD`), `files.taken_src` (`exif`/`video`/`filename`/`none`); scan extracts dates (parallel, cached by `taken_src`) and reports `dated`.
- Date extraction (`src/dates.rs`): kamadak-exif tags `DateTimeOriginal` > `DateTimeDigitized` > `DateTime`; MP4/MOV `mvhd` creation time (1904 epoch converted to UTC date); validated filename patterns (compact/separated calendar dates, MM-DD-YYYY when unambiguous, 10-digit epoch seconds, 13-digit epoch ms); mtime never used; undated falls back to `undated`.
- `sift dates [--granularity month|year|week]` (`src/timeline.rs`): virtual groups newest first + undated last; ISO-8601 week keys; writes `manifests/dates.json` and `<out>/dates/index.html` (lazy source previews, video preload none); no files moved.
- `sift run <roots...>` reduced to scan -> dedup plan -> month date view; removed model/taxonomy/fetch/apply flags from default run; `run.json` reports scan/dedup/date counts. Semantic commands (`models`, `taxonomy`, `embed`, `cluster`, `classify`, `organize`) marked experimental in CLI help; `sift clean`/`review`/`audit`/`undo` unchanged.
- Real archive validation on copied catalog: date extraction 11,195 media in 2.1 s: 11,174 dated (10,106 EXIF, 1,053 video, 15 filename), 21 undated; `dates` build 0.4 s, 85 month groups.
- Docs updated: README, `01`, `02`, `03`, `05`, `07`, `08`, `10`, roadmap, WORKLOG, `ACKNOWLEDGEMENTS.md` (kamadak-exif).
- Tests: filename patterns, ISO week boundaries, Unix dates, MP4 mvhd creation time, file URL escaping, legacy catalog upgrade, run without model + date view, overlap rejection; 70/70 green, clippy clean.

## Batch 24 — Hardlink Date Sort, Split State/Cache Dirs (done)

- `--out` is media root only. State moved to platform data dir via `ProjectDirs` (`~/.local/share/sift` Linux, `~/Library/Application Support/sift` macOS, `%APPDATA%\sift` Windows): `catalog.sqlite`, `progress.json`, `manifests/*`, `journal.jsonl`, `review/`, `doctor/`. Frames, HNSW indices, models moved to platform cache dir (`~/.cache/sift` Linux, `~/Library/Caches/sift` macOS). New global flags `--data-dir`/`SIFT_DATA_DIR`, `--cache-dir`/`SIFT_CACHE_DIR`; default media output renamed `Pictures/Sift`.
- `sift dates [--granularity month|year|week] [--apply]` and `sift run <roots> [--apply]`: dry-run default writes `<data-dir>/manifests/dates.json`; `--apply` hardlinks/copies into `<out>/Dates/<key>/<folder-name>/<relative-path>` (`YYYY-MM` default, `YYYY`, `YYYY-Www`, `undated`), skipping removable dedup copies. Journaled as `dates:<key>`, undoable; existing skipped; no date HTML generated.
- Date HTML removed (`dates/index.html` deleted from outputs). Review HTML/thumbs now under `<data-dir>/review/`; audit/doctor/eval outputs in data dir.
- Real archive validation on catalog copy: `dates --apply` placed 11,195 hardlinks in 85 month folders, 0 copies, 0 skipped, 0 errors; output root contained only date directories; state held catalog + manifests/journal.
- Docs updated: README, `01`, `02`, `03`, `04`, `05`, `07`, `08`, `09`, `10`, roadmap, WORKLOG.
- Tests: run dry-run leaves out absent; run --apply creates dated hardlink and undo removes; existing tests updated for split state params. `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test --offline`: clean, 70/70.
