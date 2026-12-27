# Scale Benchmarks and Memory Bounds

## Memory Bounds (Batch 20)

- **Embed decode**: default `--batch-size` lowered 8 -> 4; decode runs on a
  2-thread rayon pool instead of all workers; decoded images are downscaled to
  <= 1024px on the longest side before batching (`EMBED_MAX_SIDE`, still well
  above the model input size of 256-384). Video frames are already extracted at
  model size. This bounds held decoded pixels to a few MB per image instead of
  depending on source photo size.
- **ONNX Runtime**: `VisionEmbedder`/`Embedder` built with
  `with_memory_pattern(false)` to avoid pre-allocating the memory-pattern arena
  for the worst-case batch.
- **Cluster**: loads f16 vectors directly from the catalog
  (`Catalog::load_embeddings_f16`) and computes dHash/HNSW inputs with one
  reusable f32 buffer; removed the extra full f32 vector clone. Memory is
  roughly half the previous f32 + clone footprint.
- **Catalog**: scan/dedup rows stream through SQLite; embeddings stay on disk
  unless a stage loads them.
- Not yet converted to f16: `classify` still loads embeddings as f32 for
  prototype scoring; 1M-file classify memory is not yet bounded.

## Benchmark Harness

`scripts/bench_scale.py` generates synthetic sets at target counts, runs sift
stages, and records wall time, CPU time, child peak RSS (`ru_maxrss`) and disk
use (st_blocks allocated):

```bash
cargo build --release
python3 scripts/bench_scale.py --sizes 10k,100k --stages scan,dedup \
  --workdir target/bench --json bench-results.json
```

- Synthetic files are tiny unique placeholder `.jpg` files (unique bytes) in
  256 shard directories; scan hashes them, `dedup plan --kinds exact` groups by
  hash. This measures catalog/scan/exact-plan scaling, **not** image decode,
  embedding inference, or near-duplicate signatures.
- To include model stages pass `--stages scan,dedup,embed,cluster,classify,organize`
  or `--stages run` with a downloaded model and real media.
- Benchmarking default vs faster research models on 100 real archive images
  (`embed --model ...`): MobileCLIP2-S2 24.373s (0.244s/image), MobileCLIP2-S0
  13.494s (0.135s/image, ~1.8x faster but lower quality).
- Results saved: `docs/benchmarks-results.json` (10k/100k rows below).

## Measured Results

Machine: Dell Latitude 5490 (i5-8250U 4c/8t, 16 GB RAM, Linux), release binary,
warm page cache not controlled. Wall clock includes process startup.

| Files | Stage | Wall s | CPU s | Peak RSS MB | Set disk MB (alloc) | Out disk MB (alloc) |
|---:|---|---:|---:|---:|---:|---:|
| 10,000 | scan | 2.561 | 3.843 | 33.8 | 39.1 | 4.0 |
| 10,000 | dedup plan exact | 0.111 | 0.051 | 25.8 | 39.1 | 4.0 |
| 100,000 | scan | 19.567 | 27.593 | 93.9 | 390.6 | 39.7 |
| 100,000 | dedup plan exact | 1.534 | 0.537 | 80.7 | 390.6 | 39.7 |

Observations: scan scales linearly (~20 s per 100k tiny files) and RSS stays
under 100 MB at 100k. Disk on this filesystem is dominated by 4 KiB block
allocation per tiny file (39 MB per 10k files; 390 MB per 100k).

## 1M Files (measured 2026-12-26)

Completed in this environment with the release binary (`target/release/sift`,
default features, workspace commit `175dfa1`) on:
Dell Latitude 5490, Intel Core i5-8250U (4 cores / 8 threads, 1.6-3.4 GHz),
16 GiB RAM, `/dev/sda3` ext4, ~11 GB free before run, rustc 1.101.0,
`x86_64-unknown-linux-gnu`.

Command:

```bash
python3 scripts/bench_scale.py --sizes 1m --stages scan,dedup \
  --workdir target/bench1m --json /tmp/opencode/bench-1m-results.json
```

Dataset: 1,000,000 deterministic tiny placeholder `.jpg` files (`sift-bench-<i>`,
256 shard directories; generated in ~52 s; set allocated 3,906.2 MB, apparent
16.1 MB). This measures traversal/catalog/BLAKE3 hashing and exact plan banding;
it does **not** measure image decode, perceptual signatures, embeddings, or video.

| Files | Stage | Wall s | CPU s | Peak RSS MB | Set disk MB (alloc) | Out disk MB (alloc) | Files/s | Exit |
|---:|---|---:|---:|---:|---:|---:|---:|---:|
| 1,000,000 | scan | 113.734 | 320.392 | 876.3 | 3,906.2 | 411.1 | 8,793 | 0 |
| 1,000,000 | dedup plan exact | 4.116 | 4.067 | 682.7 | 3,906.2 | 411.1 | 242,954 | 0 |

Scaling vs the 100k run: wall time grows ~16x for 10x files (superlinear
walk/canonicalize/SQLite work), peak RSS ~9x (97.7 -> 876.3 MB). Peak RSS stays
under the 2 GB design target for this placeholder 1M scan. Temporary output and
the generated set were cleaned up by the harness; `docs/benchmarks-results.json`
contains the raw rows for 10k/100k/1M.

The 1M placeholder gate is **met**. Representative real-media decode/signature,
video, and full semantic pipeline scale measurements remain separate open work;
placeholder runs must not be presented as media accuracy or decode throughput.

## Live Model Measurements (Batch 20 follow-up)

- Fetched `RuteNL/MobileCLIP2-S2-OpenCLIP-ONNX` (404,816,488 bytes) and
  `RuteNL/MobileCLIP2-S0-OpenCLIP-ONNX` (305,503,819 bytes).
- 100-image sample from real archive (`google-photos-backup`, release binary,
  default batch 4, 1024px cap): S2 24.373s / 100 embedded / 0 failed;
  S0 13.494s / 100 embedded / 0 failed. Default S2 for quality; S0 is available via
  `--model RuteNL/MobileCLIP2-S0-OpenCLIP-ONNX`.

## Date View (2026-12-25, Batch 23)

Real archive, copied catalog, debug binary, warm page cache:

- `scan` (reused all 11,195 hashes, extracted dates): 2.15 s wall, 0.79 s user.
- `dates` dry-run month plan: 0.40 s wall; 11,195 files, 11,174 dated
  (EXIF 10,106, MP4/MOV 1,053, filename 15), 21 undated, 85 groups.
- Batch 24 historical hardlink apply: 11,195 hardlinks in 85 date folders, ~116 s debug (per-file SQLite sync). Batch 4 move engine uses batched intents/statuses and real moves; 11k move+undo gate tracked in final batch.
- No model, no ffmpeg; media output folder contains only date directories.
  Reports/catalog/journal live in platform data dir; frames/indices in cache dir.

## Real Archive Date Sort Validation (2026-12-26)

Fixture: real `google-photos-backup/clean` archive, **10,136 files** (9,159 images,
977 videos, ~38 GB), release binary with canonical output-path fix, isolated
state/cache dirs under `/tmp/opencode`, output root recreated at
`sorted-backup-by-sift/`.

- `scan`: 107.096 s wall; 10,136 hashed, 0 reused/errors; 10,115 dated.
- `dedup plan --kinds exact`: 0.043 s; 0 groups (archive already deduplicated).
- `dates` dry-run: 0.351 s; 10,136 files, 10,115 dated (`exif` 9,123, `video`
  977, `filename` 15), 21 undated, 49 month groups, 0 errors.
- `dates --apply`: 120.438 s wall; 10,136 placed (all same-filesystem
  hardlink+unlink moves, 0 copies), 0 skipped, 0 errors; final output tree has
  10,136 files under `Dates/YYYY-MM/...`, source input left empty; output root
  contained only `Dates/` directories. Journal/state stayed in `/tmp/opencode`.

## Real Archive Run (2026-12-25)

Archive: `/home/paul/Pictures/google-photos-backup` — 11,195 media
(10,142 images, 1,053 videos, ~44 GB). Output: default
`/home/paul/Pictures/sift-archive`, historical command `sift run <archive> --apply`
(pre-Batch 23; default run no longer embeds or organizes),
release binary, MobileCLIP2-S2, default batch 8, 1024px image cap.

- Scan/hash: ~50 s; image signatures: ~9 min (peak RSS observed ~1.84 GB);
  video keyframe signatures (1,053 videos): ~19 min.
- Embed: 11,195 media total, 0 failed. Split across two invocations after a
  tool timeout: first 7,696; resume 3,495 in 1,952 s (~1.8 media/s).
- Dedup plan: 1,135 groups, 10 non-review copies, 18.3 MB reclaimable.
- Clusters: 1,298 clusters, 6,600 clustered vectors.
- Classify: 11,195 classified, 293 unknown (6.2 s).
- Organize: 11,185 planned/placed as hardlinks (10,892 sorted + 293 unknown),
  0 copied; `Groups` 6,600 links.
- Total wall ≈ 2 h across the initial 60 min timeout and 61.7 min resume
  (includes 32.5 min resume embed, 10.3 min cluster, 18.7 min organize).
- **Efficiency fix found during this run**: `place_no_replace` fsynced the
  parent directory per file, making cluster 618.8 s for 6,600 links and organize
  1,122.9 s for 11,185 links. Batching directory fsync once per command dropped
  cached cluster to 6.6 s and organize skip to 0.12 s (hardlink placement back
  to seconds). Full rerun after fix not performed; archive output already
  complete.

## Earlier Full-Pipeline Measurements (pre-Batch-20, historical)

From Batch 10 (real 10,136-file / 38 GB archive, MobileCLIP2-S2 default):
scan 1m32s; dedup plan 6m45s; embed 41m40s wall with **peak RSS 8.69 GB**;
cluster 4.6 s; classify 1.7 s; organize 1.37 s. Batch 20 added memory bounds
(decode cap, batch 4, f16 cluster); a fresh full-archive run is in progress for
updated numbers.


## Workspace Slim Release Benchmarks (2026-12-25, CLI finalization batch 7)

Binary: `target/release/sift` (workspace `sift-media-core` + `sift-media`, default features, no semantic deps),
`scripts/bench_scale.py --sizes 10k,100k --stages scan,dedup --workdir target/bench7`.

| Files | Stage | Wall s | CPU s | Peak RSS MB | Set disk MB (alloc) | Out disk MB (alloc) |
|---:|---|---:|---:|---:|---:|---:|
| 10,000 | scan | 0.772 | 2.772 | 24.4 | 39.1 | 4.1 |
| 10,000 | dedup plan exact | 0.041 | 0.030 | 19.2 | 39.1 | 4.1 |
| 100,000 | scan | 7.125 | 31.626 | 97.7 | 390.6 | 39.9 |
| 100,000 | dedup plan exact | 0.285 | 0.275 | 72.6 | 390.6 | 39.9 |

Synthetic placeholder JPEGs; wall includes startup; out disk includes state data dir. Exact dedup rejects
invalid image signatures only when perceptual kinds are requested; exact stage is hash-only.

### 11k Move + Undo Safety Gate (2026-12-25)

Fixture: hardlink snapshot of real library under `/home/paul/Pictures/.sift-11k-snapshot`
(11,196 files: 11,195 media + 1 unsupported; originals untouched), output/state/cache under temp dirs,
release slim binary.

- `scan`: 11,195 hashed, 0 reused, 1 unsupported skipped; 106.155 s wall.
- `dates --apply` (month): 11,195 moved (11,195 same-fs link moves, 0 cross-volume copies), 11,174 dated,
  21 undated, 85 groups, 0 errors; 128.330 s wall. Source tree left only 1 unsupported file; output 11,195 files.
- `undo` (before batching): restored 11,195 moved files, removed 0, skipped 0, errors 0; 447.707 s wall. Output empty;
  source tree back to 11,196 files. sha256 manifest of all 11,196 files before and after `diff` exact match.
- `undo` (after batching batch 8): restored 11,195 in 127.023 s wall, 0 errors; source tree 11,196 files, output 0 files.
  Batch undo writes 256-wide intent/status transactions, verifies each source hash once, syncs parent dirs per batch,
  and uses `move_path_preverified`; 3.5x faster than per-entry undo. Remaining wall time is hash + link/unlink IO.
