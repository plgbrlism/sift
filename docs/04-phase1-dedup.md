# Supporting Feature: Safe Deduplication

## Objective
Reduce file noise in large archives without touching originals. Deduplication supports the primary date-bucket sorting workflow. It is not the primary purpose.

## Supported Media
- Images: `jpg`, `jpeg`, `png`, `webp`, `heic`, `gif`, `bmp`, `tiff`, `avif`
- Videos: `mp4`, `mov`, `mkv`, `webm`, `m4v`

## 1. Scan
- Recursive walk with `ignore`/`jwalk`/`walkdir` (parallel where practical), skipping symlink loops.
- Record path, size, mtime, extension, media kind.
- Hardlinks: same `(dev, ino)` grouped, not treated as independent duplicates.
- Track scan roots with stable ids so quarantine paths mirror relative structure.

## 2. Exact Deduplication (Images & Videos)
- `scan` computes full `blake3` once for every new/changed media file (parallel with `rayon`, 1 MiB buffered reads) and caches it in the catalog.
- Prefix hashing is not used in `scan`: every file needs a content hash for cache keying, so a prefix pass would add reads without avoiding a full hash.
- Exact groups derive from cached full hashes: size is grouped implicitly, identical hashes are duplicates. No re-reads during `dedup plan`.
- Cache by path + size + mtime_ns; re-hash only changed files.
- Rescan prunes missing catalog rows only inside fully scanned roots (walk/metadata complete, not cancelled, root online); offline/unreadable/cancelled scans never prune. Journal history is kept.
- Hardlinks share one hash: unchanged hardlinks reuse by `(dev, ino)` / volume file index; a modified inode re-hashes.
- All files in an exact group share one content hash in the catalog.

## 3. Near-Duplicate Detection (Images Only)
Adopt the `videre` approach, proven at 14k-image scale:
- Decode orientation-aware (`image` crate; `libheif` dynamically for HEIC if available).
- Compute 64-bit dHash (9x8 grayscale difference hash after resize).
- Compute 64x64 grayscale luma signature + upright aspect ratio.
- Store in catalog, keyed by content hash.

Grouping rules:
- `exact`: same content hash. Keeper: oldest copy by default (configurable).
- `creation`: Google Takeout creation names beside their original (`-edited`, `-EFFECTS`, `-SMILE`). Original kept. Review-only.
- `resized`: same picture at different pixel size. Review-only. Requires:
  - dHash Hamming distance `<= 4`
  - aspect difference `<= 0.01`
  - 64x64 luma mean absolute difference `<= 0.5`
  - Different pixel dimensions only. Same-size near pictures never group (burst shots overlap).
  - Keeper: largest resolution, then largest file size.
- `similar`: review only, never auto-quarantined. dHash Hamming distance `<= 12` (tuned from 10 in Batch 15 eval; see `09-eval.md`).
- `video`: near-duplicate videos, review-only. Cache aspect-preserving 256px-wide keyframes in `<cache-dir>/frames/<hash>/d-<idx>-256.jpg` (ffmpeg; 20/50/80% positions for clips >=3 s, 50% for shorter), store per-frame 64-bit dHash + 64x64 luma in catalog `video_signatures`. Pair when frame count matches, sampled timestamp within max(5%, 200 ms), aspect within 2%, every frame dHash Hamming `<= 8`, and luma MAD `<= 4.0`; keeper = larger file (then older mtime, path). Eval results in `09-eval.md`. Requires `ffmpeg`/`ffprobe`; errors recorded per file, non-fatal.

Candidate lookup:
- Multi-index banding over dHash values (the `videre` approach): with threshold `t`, `t + 1` slices of the 64-bit hash; pairs sharing a slice are compared by Hamming distance. No BK-tree dependency.
- Verification by luma signature prevents false groups.
- `resized` group membership is validated against the group's keeper, avoiding transitive chaining.
- `similar` is greedy pivot grouping: review only, never auto-quarantined.
- Non-exact kinds (`creation`, `resized`, `similar`, `video`) are not counted in `copies`/`bytes_reclaimable`.
- `creation` pairs Google Takeout names (`-edited`, `-EFFECTS`, `-SMILE`, with `(1)` counters) in the same folder; original kept.
- Perceptual groups use one canonical path per hash (the exact keeper if that hash has exact copies); `scan`/`plan` caches 64x64 luma signatures keyed by hash in `signatures`.
- HEIC/HEIF/AVIF decode: orientation-aware `image` decode first; on failure loads system `libheif` dynamically (`libloading`, adapted from `img-fp`). Missing library or decode failure recorded in `plan.errors`, never fatal.

Later optional deep stage (not default):
- Local-feature matching (`img-fp` style) for crops/rotations/collages.
- `hoshihash` star matching as alternative.

## 4. Keeper Selection
Deterministic priority:
1. Highest pixel resolution (`width * height`) for `resized` groups (decoded dimensions).
2. Largest file size.
3. Has EXIF metadata, once EXIF extraction lands.
4. Oldest mtime (`mtime_ns`).
5. Lexicographically smallest path.

Exact copies tie on size and pixels, so the keeper is the oldest copy, then smallest path. `similar` keeper order is resolution (pixels), size, older mtime, then path; `resized` keeps highest resolution then size. Nothing is removed without review.

## 5. Reversible Output
- `review list` displays keeper/copy resolution and per-copy match distance against the keeper (dHash Hamming bits and luma MAD; exact 0; video max over matched keyframes; `null`/unknown when signatures are absent).
- Plan command writes JSON only, no file changes. Plan includes schema/policy/algorithm versions, sorted scan roots, match thresholds, per-file content hashes, `digest`, `groups`, `copies`, `bytes_reclaimable`, `errors`, and per-group `review_only`; `exact` is `review_only=false`; all non-exact groups are `review_only=true` and excluded from removable counts.
- Apply command (`sift dedup apply [--plan FILE] [--apply]`) is dry-run unless `--apply`; it validates plan schema, policy/algorithm versions, thresholds, digest, catalog roots, per-file catalog hashes/size/mtime, and policy consistency before any mutation. It auto-stages only `exact` copies and places approved copies at:
  `Duplicates/Staged/<plan-hash>/<folder-name>/<relative-path>`
  Root id comes from the catalog `roots` table; the path is mirrored relative to the matched scan root. No scan root match is an error, not a guess.
- `manifests/review.decisions.json` (schema v4, bound to `plan_digest`) stores per-copy `keep`/`remove`/`undecided` states. `clean`, `dedup apply`, `dates`, and `organize` share one `ActionPolicy`: exact + undecided is removable even if shared with a non-exact group; non-exact + undecided is kept; explicit keep wins conflicts; a keeper in any group is never removable as another group's copy. Latest `review keep`/`review remove` updates every occurrence across groups; stale/old decisions are backed up by review updates and refused by mutations.
- Edited, wrong-root, policy-mismatched, or stale plans fail closed before apply/clean; a catalog identity change (hash/size/mtime) requires rescan and replan.
- Move engine moves duplicate copies (hash revalidation, no overwrite, same-fs no-replace rename or link+unlink, else copy+fsync+verify+unlink); batch journal intents; undo restores; old `_quarantine` copy journals still undoable.
- Idempotent: if destination exists with identical content, it is skipped and recorded as `skipped_exists`. If destination exists with different content, it is reported as a conflict and never overwritten.
- Writes `<data-dir>/manifests/dedup.apply.json` and appends to both `<data-dir>/manifests/journal.jsonl` and the catalog `journal` table.
- Never deletes or moves originals by default.
- `sift clean [--plan FILE] [--apply]`: dry-run lists eligible duplicate copies that pass catalog + content hash verification and keeper checks; `--apply` moves them to OS trash/recycle (FreeDesktop trash on Linux, Recycle Bin on Windows, `~/.Trash` on macOS), journals intent before the move, and records trash location/meta. The plan must pass the same freshness/digest validation as apply. Without a decisions file, exact copies are eligible and non-exact copies stay; schema v4 states can keep exact copies, approve non-exact copies, or leave copies undecided. Keeper-protected copies are never removed. `sift undo` restores them to their original paths without overwriting.

## CLI Sketch
```bash
sift --out ~/Pictures/Sift scan ~/Pictures/archive
sift --out ~/Pictures/Sift dedup plan --json > plan.json
sift --out ~/Pictures/Sift dedup apply --plan plan.json --apply --json
```

## Open Items
- HEIC decoding: dynamic `libheif` if system library present; otherwise record decode error and continue.
