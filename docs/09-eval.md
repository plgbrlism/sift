# Dedup Accuracy Evaluation

`sift eval --set <DIR>` measures dedup false-positive and miss rates against a
labeled set. Results are written as envelope v1 JSON (`docs/schemas/v1/eval.schema.json`)
and `<data-dir>/manifests/eval.json`. Eval measures detection only; non-exact
kinds remain review-only.

## Labeled Set Format

`<DIR>/labels.json`:

```json
{
  "version": 1,
  "items": [
    {"id": "exact-00", "kind": "exact", "files": ["exact/e00.jpg", "exact/e00_copy.jpg"]},
    {"id": "creation-00", "kind": "creation", "files": ["takeout/t00.jpg", "takeout/t00-edited.jpg"]},
    {"id": "resized-00", "kind": "resized", "files": ["resized/r00.jpg", "resized/r00_half.jpg"]},
    {"id": "similar-00", "kind": "similar", "files": ["similar/s00.jpg", "similar/s00_q30.jpg"]},
    {"id": "video-00", "kind": "video", "files": ["video/v0.mp4", "video/v0_reencoded.mp4"]},
    {"id": "neg-00-a", "kind": "singleton", "files": ["negatives/n00_a.jpg"]}
  ]
}
```

- Every file in an item is expected to be grouped with the others (`kind` is the
  truth label).
- Singleton items and unlabeled files are negatives: grouping any two across
  different truth items counts as a false positive.
- All labeled files must exist inside the set and be supported media; missing,
  duplicate, outside-set, or unscanned files fail the command.
- Pairs are unordered file pairs. Precision/FPR are pair-level; misses are
  reported per truth kind.

## Reproducible Synthetic Set

`scripts/make_eval_set.py --out <DIR>` builds a deterministic 115-file set
(requires Pillow and ffmpeg with libx264):

- `exact`: 10 items, 20 files (byte copies).
- `creation`: 10 items, 20 files (Takeout `x.jpg` + `x-edited.jpg` with a visual edit).
- `resized`: 10 items, 20 files (1200x800 + 600x400 Lanczos JPEG).
- `similar`: 10 items, 30 files (original, quality-30 recompress, screenshot with
  viewer chrome).
- `video`: 2 items, 4 files (`testsrc2` H.264 640x360 + 480x270 CRF-33 re-encode).
- `singleton`: 21 files — 16 hard-negative burst-style images (same scene with
  small overlay; half at a different resolution, so 8 negative pairs) and 5
  negative videos (three hue-shifted `testsrc2` patterns, `smptehdbars`,
  `mandelbrot`; all should never group).

This set is synthetic and small. It catches algorithm regressions and threshold
drift; real-world labeled photos are still recommended before a public release.

## Published Results

Command:

```bash
python3 scripts/make_eval_set.py --out /tmp/sift-eval
sift --data-dir /tmp/sift-eval-state --out /tmp/sift-eval-out eval --set /tmp/sift-eval
```

Set: 115 files, 63 label items, 62 positive pairs, 6,493 negative pairs.

### Miss rates (truth kind, detection by any dedup kind)

| Truth kind | Items | Positive pairs | Missed | Miss rate |
|---|---:|---:|---:|---:|
| exact | 10 | 10 | 0 | 0.00% |
| creation | 10 | 10 | 0 | 0.00% |
| resized | 10 | 10 | 0 | 0.00% |
| similar | 10 | 30 | 0 | 0.00% |
| video (re-encoded) | 2 | 2 | 0 | 0.00% |

Overall: 62/62 positive pairs detected, miss rate 0.00%.

### False positives (predicted kind)

| Predicted kind | Groups | Pairs | TP | FP | Precision | FP rate (of 6,493 negative pairs) |
|---|---:|---:|---:|---:|---:|---:|
| exact | 10 | 10 | 10 | 0 | 100.00% | 0.000% |
| creation | 10 | 10 | 10 | 0 | 100.00% | 0.000% |
| resized | 10 | 10 | 10 | 0 | 100.00% | 0.000% |
| similar (review only) | 27 | 47 | 40 | 7 | 85.11% | 0.1078% |
| video | 2 | 2 | 2 | 0 | 100.00% | 0.000% |

Non-exact kinds (`creation`, `resized`, `video`) produced zero false positives
on this set, but they remain review-only and never stage or trash without
per-copy approval. The 7 `similar` false positives are burst-style negatives
(same frame plus a small overlay); `similar` is review-only and never
auto-quarantined. `similar` also recovers 10 creation pairs, which is why its TP
(40) exceeds the 30 `similar` truth pairs. Overall: 69 predicted pairs, 62 TP,
7 FP, precision 89.86%, false-positive rate 0.1078%. None of the 5 negative
videos grouped with anything. Eval measures detection only, not apply/clean
eligibility.

## Threshold Tuning

Baseline constants were inherited from videre: `resized_max_bits=4`,
`resized_max_mad=0.5`, `similar_max_bits=10`. The `similar` tuning below ran on
the initial 110-file image-only set (5,933 negative pairs), before the 5
negative videos were added in Batch 16.

- First run with `similar_max_bits=10`: `similar` missed 2/30 pairs (one item's
  screenshot variant against original and recompress), 44 predicted pairs, 38 TP, 6 FP, precision 86.36%, FPR
  0.101%.
- Raised `similar_max_bits` to 12: `similar` misses dropped to 0/30, FP rose to 7
  (one extra burst negative), precision 85.11%, FPR 0.118% on that initial set.
- Kept `similar_max_bits=12` because `similar` is review-only and the recall gain
  (screenshot variants) outweighs one extra review-only pair.
- `resized` stayed at `4` bits / `0.5` MAD: 10/10 caught, 0 FP, including
  different-resolution burst negatives.
- Video kind (Batch 16): compared on cached aspect-preserving 256px-wide keyframes
  (20/50/80% for clips >=3 s, 50% for shorter). Match requires equal frame count,
  sampled timestamp within max(5%, 200 ms), aspect within 2%, every frame dHash
  Hamming <= 8, and every frame 64x64 luma MAD <= 4.0. On this set: 2/2 re-encoded
  pairs caught, 0 FP across 5 negative videos. Signature is grayscale only, so
  color-only edits are a known false-positive/false-negative risk; review before
  expanding the video cohort. Video constants were chosen before the eval run; no
  post-hoc video tuning was needed.

## JSON Fields

`manifests/eval.json` (global `sift --json eval --set DIR` uses the same shape):

Runs all dedup kinds including `video`.

- Top level: `set`, `files`, `unlabeled_files`, `truth_items`, `negative_files`,
  `positive_pairs`, `negative_pairs`, `predicted_pairs`, `detected_pairs`,
  `missed_pairs`, `miss_rate`, `true_positive_pairs`, `false_positive_pairs`,
  `precision`, `false_positive_rate`, `truth[]`, `predicted[]`, `plan_errors`,
  `elapsed_ms`.
- `truth[]`: `kind`, `items`, `positive_pairs`, `detected_pairs`,
  `missed_pairs`, `miss_rate`, `missed_examples` (up to 5).
- `predicted[]`: `kind`, `groups`, `predicted_pairs`, `true_positive_pairs`,
  `false_positive_pairs`, `precision`, `false_positive_rate`,
  `false_positive_examples` (up to 5).


## Rerun (2026-12-26, current release binary)

- Command: `python3 scripts/make_eval_set.py --out /tmp/opencode/sift-eval-current` then release `sift --progress never --json eval --set ...` with temp `--out/--data-dir/--cache-dir`.
- Set: 115 files, 63 label items, 62 positive pairs, 6,493 negative pairs; wall 1.164 s, `plan_errors` 0.
- Result: 62/62 positive pairs detected, miss 0%; predicted 69 pairs (62 TP, 7 FP), precision 89.86%, FPR 0.1078%; per-kind detection/precision unchanged (exact/creation/resized/video 100%; similar 85.11% precision review-only).
- This is still the synthetic regression fixture; it does not establish real-world precision.

## Rerun (2026-12-25, workspace slim release build)

- Command: `scripts/make_eval_set.py --out /tmp/opencode/sift-eval-7` (115 files, 63 label items) then release `sift eval --set ...` with temp `--out/--data-dir/--cache-dir`.
- Result: 62/62 positive pairs detected, miss 0%; predicted 69 pairs (62 TP, 7 FP), precision 89.86%, FPR 0.1078%; same per-kind numbers as above (exact/creation/resized/video 100% precision/recall; similar 85.11% precision review-only).
- Wall time: 1.097 s (release slim binary, no semantic feature).


## Real-Media Held-Out Evaluation Status (2026-12-26)

- **Open:** no consented/licensed real-media corpus with versioned provenance and held-out labels is present in this repository; no real-media precision/recall or confidence-interval claim is made here.
- **Required before heuristic promotion:** real-media cohorts (rotation/mirror, resize/crop, recompression, screenshots, bursts, RAW/JPEG, HEIC/JPEG, video re-encode/trim/VFR), hard negatives (same scene/burst, adjacent video frames, date-only matches, altered text), recorded dataset/source rights/file hashes/labeler/version, held-out split separate from threshold tuning, paired metrics with confidence intervals, and explicit policy approval. Promotion requires a predeclared lower confidence bound and review volume, not this synthetic fixture.
- **Date/video evidence currently available:** synthetic date/filename/video unit tests and the 11k real-archive date extraction run recorded in `10-benchmarks.md` (11,174/11,195 dated; 10,106 EXIF, 1,053 video, 15 filename; 21 undated). Real-corpus timezone/conflict and video codec strata remain open.
