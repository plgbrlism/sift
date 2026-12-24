# Phase 1: Safe Deduplication

## Objective
Reduce total file volume before semantic processing, without touching originals.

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
- `creation`: Google Takeout creation names beside their original (`-edited`, `-EFFECTS`, `-SMILE`). Original kept.
- `resized`: same picture at different pixel size. Requires:
  - dHash Hamming distance `<= 4`
  - aspect difference `<= 0.01`
  - 64x64 luma mean absolute difference `<= 0.5`
  - Different pixel dimensions only. Same-size near pictures never group (burst shots overlap).
  - Keeper: largest resolution, then largest file size.
- `similar`: review only, never auto-quarantined. dHash Hamming distance `<= 10`.

Candidate lookup:
- BK-tree over dHash values (`bk-tree` crate, as in `RustDupe`/`czkawka`).
- Verification by luma signature prevents false groups.
- Group membership is validated against the group's keeper, avoiding transitive chaining.

Later optional deep stage (not default):
- Local-feature matching (`img-fp` style) for crops/rotations/collages.
- `hoshihash` star matching as alternative.

## 4. Keeper Selection
Deterministic priority:
1. Highest pixel resolution (`width * height`), once image dimensions are decoded in Batch 3.
2. Largest file size.
3. Has EXIF metadata, once EXIF extraction lands.
4. Oldest mtime (`mtime_ns`).
5. Lexicographically smallest path.

Exact copies in Batch 2 tie on size, so the keeper is the oldest copy, then smallest path.

## 5. Reversible Output
- Plan command writes JSON only, no file changes.
- Apply command copies (or hardlinks when same filesystem; fallback to copy) losers to:
  `_quarantine/<kind>/<root-id>/<relative-path>`
- Writes `manifests/dedup.plan.json` and appends `manifests/journal.jsonl`.
- Never deletes or moves originals by default. `--move` is a separate explicit future option.

## CLI Sketch
```bash
sift --out /home/paul/Pictures/paul-archive scan ~/Pictures/archive
sift --out /home/paul/Pictures/paul-archive dedup plan --json > plan.json
sift --out /home/paul/Pictures/paul-archive dedup apply --plan plan.json --json
```

## Open Items
- Exact JSON schema fields finalized in Batch 2.
- HEIC decoding: dynamic `libheif` if system library present; otherwise record decode error and continue.
