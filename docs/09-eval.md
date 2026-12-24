# Dedup Accuracy Evaluation

`sift eval --set <DIR>` measures dedup false-positive and miss rates against a
labeled set. Results are written to stdout/JSON and
`<out>/manifests/eval.json`.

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

`scripts/make_eval_set.py --out <DIR>` builds a deterministic 110-file set
(requires Pillow and ffmpeg with libx264):

- `exact`: 10 items, 20 files (byte copies).
- `creation`: 10 items, 20 files (Takeout `x.jpg` + `x-edited.jpg` with a visual edit).
- `resized`: 10 items, 20 files (1200x800 + 600x400 Lanczos JPEG).
- `similar`: 10 items, 30 files (original, quality-30 recompress, screenshot with
  viewer chrome).
- `video`: 2 items, 4 files (`testsrc2` H.264 640x360 + 480x270 CRF-33 re-encode).
- `singleton`: 16 hard-negative burst-style files (same scene with small overlay;
  half at a different resolution, so effectively 8 negative pairs).

This set is synthetic and small. It catches algorithm regressions and threshold
drift; real-world labeled photos are still recommended before a public release.

## Published Results

Command:

```bash
python3 scripts/make_eval_set.py --out /tmp/sift-eval
sift --out /tmp/sift-eval-out eval --set /tmp/sift-eval
```

Set: 110 files, 58 label items, 62 positive pairs, 5,933 negative pairs.

### Miss rates (truth kind, detection by any dedup kind)

| Truth kind | Items | Positive pairs | Missed | Miss rate |
|---|---:|---:|---:|---:|
| exact | 10 | 10 | 0 | 0.00% |
| creation | 10 | 10 | 0 | 0.00% |
| resized | 10 | 10 | 0 | 0.00% |
| similar | 10 | 30 | 0 | 0.00% |
| video (re-encoded) | 2 | 2 | 2 | 100.00% |

Overall: 60/62 positive pairs detected, miss rate 3.23%. All misses are video
re-encodes; the dedicated video near-duplicate kind is Batch 16.

### False positives (predicted kind)

| Predicted kind | Groups | Pairs | TP | FP | Precision | FP rate (of 5,933 negative pairs) |
|---|---:|---:|---:|---:|---:|---:|
| exact | 10 | 10 | 10 | 0 | 100.00% | 0.000% |
| creation | 10 | 10 | 10 | 0 | 100.00% | 0.000% |
| resized | 10 | 10 | 10 | 0 | 100.00% | 0.000% |
| similar (review only) | 27 | 47 | 40 | 7 | 85.11% | 0.118% |

Applied kinds (`exact`, `creation`, `resized`) produced zero false positives on
this set. The 7 `similar` false positives are burst-style negatives (same frame
plus a small overlay); `similar` is review-only and never auto-quarantined.
`similar` also recovers 10 creation pairs, which is why its TP (40) exceeds the
30 `similar` truth pairs.

## Threshold Tuning

Baseline constants were inherited from videre: `resized_max_bits=4`,
`resized_max_mad=0.5`, `similar_max_bits=10`.

- First run with `similar_max_bits=10`: `similar` missed 2/30 pairs (one item's
  screenshot variant against original and recompress), 44 predicted pairs, 38 TP, 6 FP, precision 86.36%, FPR
  0.101%; overall miss 6.45%.
- Raised `similar_max_bits` to 12: `similar` misses dropped to 0/30, FP rose to 7
  (one extra burst negative), precision 85.11%, FPR 0.118%; overall miss 3.23%.
- Kept `similar_max_bits=12` because `similar` is review-only and the recall gain
  (screenshot variants) outweighs one extra review-only pair.
- `resized` stayed at `4` bits / `0.5` MAD: 10/10 caught, 0 FP, including
  different-resolution burst negatives.

## JSON Fields

`manifests/eval.json` (global `sift --json eval --set DIR` uses the same shape):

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
