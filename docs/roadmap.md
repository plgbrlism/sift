# Roadmap to an Industry-Standard Release

Status: v0.2.0 + CLI finalization batches 1-7, audited 2026-12-24; moved-date safe gate validated 2026-12-25.
Default sorter is dedup + reversible dated-folder move sorter; Phase 2 semantic pipeline is experimental and opt-in. CLI finalization batches 1-8 complete; GPUI/Compose planned in `12-ui-architecture.md`.

This document maps the release-readiness table to the current codebase, records the
critical defects found in the audit, and gives an ordered, doable plan. Each phase
has a gate: do not start the next one until the gate passes.

## 1. Where We Are

| Need | Priority | State | Evidence |
|---|---|---|---|
| Code audit of every write, copy and undo path | Critical | Done (Batch 13) | Write-path safety table in `02-architecture.md`. Write paths: `fsutil::place_no_replace` (shared by dedup, cluster, organize), durable intent journal, `undo.rs` hash check, atomic manifests, frame cache temp+rename, model cache, catalog. Defects in section 2 were fixed. |
| Data safety tests: crash, full disk, name clash, symlink, hardlink, `--out` inside scan folder | Critical | Done (Batch 13) | 45 tests. Crash intents reconciled, orphan tmp removed, no-overwrite/concurrent/read-only/failed-copy cleanup, replaced/recreated file undo refusal, out/root overlap, scan out exclusion, symlink skip. Real ENOSPC approximated by read-only destination and failed-copy tests. |
| Measured dedup accuracy on a labeled set | Critical | Done (Batches 15–16) | `sift eval --set`, synthetic 115-file set, rates in `docs/09-eval.md`: applied kinds exact/creation/resized/video 100% precision and recall (video 2/2); similar review-only 85.11% precision, 0.1078% FPR; overall 62/62 detected, precision 89.86%, FPR 0.1078%. Real-photo labeled set still recommended before public release. |
| Actual cleanup: reversible move or recycle | Critical | Done (Batch 17) | `sift clean [--apply]` moves verified duplicate copies to OS trash/recycle (Freedesktop trash Linux, Recycle Bin Windows, `~/.Trash` macOS); journal intent + hash verify + crash rollback; `sift undo` restores. Space returns when OS trash is emptied. |
| Installable builds with `ffmpeg` and `libheif` handled | Critical | Partial | Installers build the binary only. `ffmpeg`/`ffprobe` are hard runtime requirements; system `libheif` is optional. No dependency check at install or startup. |
| Review UI with side-by-side previews | High | Done (Batch 19) | `sift review` static HTML page with side-by-side keeper/copy thumbnails, approve/reject, downloads `review.decisions.json`; `sift organize` skips approved copies. No server. Browser JS not automated; organize consumption unit-tested. |
| One-command workflow with sane defaults | High | Done (Batches 18, 23, 24) | Default `sift run <roots> [--apply]` now runs scan, dedup plan, and month date sort with no model/network (Batch 24). Historical semantic run (Batch 22) completed on 11,195 files. |
| Date sorter (`year\|month\|week`) | High | Done (Batches 23, 24) | `sift dates --apply` / `run --apply` reads EXIF, MP4/MOV `mvhd` creation time, validated filename dates and hardlinks into `<out>/<key>/<root-id>/<rel>`; dry-run manifest in `<data-dir>/manifests/dates.json`; journaled + undoable. Real archive: 11,174/11,195 dated (10,106 EXIF, 1,053 video, 15 filename), 21 undated, 85 month groups, 11,195 hardlinks, 0 errors. |
| Phase 2 semantic grouping | Low (experimental) | Built, opt-in (Batch 22) | Real run showed collapsed categories (people 51%, memes 32%, screenshots 20%) and 32.5 min embed for pending media; clusters mostly templates/bursts. Kept as explicit commands, excluded from default run and Android. |
| Scale benchmarks at 10k, 100k and 1M files | High | Partial (Batch 20) | Release-binary scan/dedup exact at 10k (2.6s/34MB/39MB) and 100k (19.6s/94MB/391MB); real 11k archive pipeline completed (peak RSS ~1.84 GB signatures, ~0.97 GB embed; after fsync batching cluster 6.6s); 1M generation+scan exceeded 600s timeout locally (projections only). Embed/cluster memory bounds implemented; `docs/10-benchmarks.md`. |
| Video near-duplicate detection | High | Done (Batch 16) | `video` kind in `dedup plan` using cached 256px keyframe dHash + luma confirmation; eval: 2/2 re-encoded pairs caught, 0 FP on 5 negative videos; published in `docs/09-eval.md`. Synthetic test set and grayscale-only signature remain limits. |
| Pilot with real users | High | Missing | No pilots yet. |
| Audit report export (CSV or HTML) | Medium | Done (Batch 19) | `sift audit --format csv|html` exports every journal action with reason (duplicate keeper, classification score/margin/source, cluster, clean, undo) plus manifest summaries; CSV/HTML atomic. |
| Network drive and external disk support | Medium | Partial (Batch 21) | Offline root detection in scan (`offline_root`, continue others), embed skips missing paths and leaves pending for resume, doctor lists offline roots; tests for scan/embed offline. No real network-disconnect integration test; organize/clean still report missing files until reconnect. |
| CI on Linux, Windows and macOS | Medium | Partial (Batch 21) | Matrix covers Linux x86/arm64, macOS arm64, Windows (Intel macOS dropped: no `ort-sys` prebuilt runtime); functional scan/plan/apply/undo/audit/doctor smoke added for Unix + Windows; local Linux verified only; CI run not yet observed. |
| Signed releases and catalog upgrades | Medium | Partial (Batch 21) | Release workflow computes `SHA256SUMS` and keylessly signs it with cosign/Sigstore (id-token); legacy catalog upgrade test added. Signature workflow not yet run on a tag locally. |
| Short user docs and a support channel | Medium | Done (Batch 21) | `sift doctor` support bundle (`<data-dir>/doctor/`), GitHub issue template asking for bundle, README support/troubleshooting + signature verify command, installer dependency checks. |
| Android app | Medium | Missing | Target is a helpful local sorter: dedup + date timeline using MediaStore `DATE_TAKEN`; no ONNX/models. Start after desktop date sort is used. |
| RAW, XMP and DAM integrations | Low | Missing | Deferred until a pilot asks. |
| Custom or optional larger models | Low | Partial | `--model` accepts any compatible model id. No dimension or compatibility checks. |

## 2. Critical Defects Found (fixed in Batch 13)

Each must be fixed before any release that touches user files.

1. **Undo can delete a user file.** `undo.rs` checks that the path is inside
   `--out` and differs from the source, but never checks the file's content against
   the journaled hash. If the user replaces a journaled copy, or creates a new file
   at an old journaled path, `sift undo` removes it.
2. **Overwrite race in the copy fallback.** `place()` checks `dst.exists()` in the
   caller, then copies to a temp file and renames it onto `dst`. On Unix, `rename`
   overwrites a destination created in between. The hardlink path fails safely; the
   copy path does not.
3. **Journal is not atomic with the file.** The file is placed, then the SQLite
   journal, then the JSONL journal, all without fsync. A crash or full disk can
   leave an unjournaled file (leaked by undo) or a journal entry without a file.
   A journal error aborts the run after the file was already placed.
4. **No durability.** No fsync of file or directory before rename. Power loss can
   leave a zero-length destination. Manifests use plain `fs::write`, which can
   truncate on failure.
5. **Orphan temp files.** A crash leaves `.name.sift-tmp-<pid>` files in the output
   tree. Undo never cleans them.
6. **`--out` inside a scan root is unprotected.** Scan indexes sift's own `sorted/`,
   `_quarantine/` and `_review/` trees, and later runs can copy copies.
7. **Case-insensitive filesystems (macOS, Windows).** Existence and same-path checks
   are not case-aware, so clashes can be misclassified.

Already correct and to be kept: symlinks are not followed during walks, hardlink
identity is tracked, undo checks the canonical prefix and refuses the source,
quarantine conflicts compare content and are never overwritten, and planning
commands default to dry-run.

## 3. Roadmap

### Phase 0: Safety hardening (Critical, blocker) — done in Batch 13

Goal: no code path can lose or overwrite user data.

- Undo verifies the journaled hash before removal. Journal entries carry an
  operation id so undo can reason about whole operations.
- `place()` never replaces: hardlink first; copy fallback writes a temp file,
  fsyncs it, then links it into place with an atomic no-replace operation
  (`hard_link` on the temp, then unlink the temp), and fsyncs the parent directory.
- Durable intent journal: write "intent" before placing, "done" after, using
  `synchronous=FULL`. A startup reconciler resolves intent rows left by a crash
  and removes orphan temp files.
- Manifest writes are atomic (temp plus rename).
- Reject `--out` inside a scan root, and exclude the output directory during walks.
- Test suite for: kill mid-run at each step, ENOSPC injection, name and case
  clashes, symlinked and hardlinked sources, `--out` inside the root, user-replaced
  journaled files, two concurrent runs.

Gate: all safety tests pass; each write path documented with why it is safe.

### Phase 2: Measured dedup and video near-duplicates (Critical/High) — done in Batches 15–16

Goal: published accuracy, not assumed accuracy.

- Build a labeled set: exact copies, resizes, re-encodes, screenshots, edited
  Takeout names, hard negatives (burst photos, similar scenes), and video
  re-encodes.
- `sift eval --set DIR` reports false positives, misses and per-kind metrics.
- Add a dedicated video near-duplicate kind to `dedup plan` (keyframe dHash plus
  luma confirmation), separate from semantic clustering.
- Tune thresholds against the measurements instead of inherited constants.

Gate: false-positive and miss rates published in the docs for each dedup kind,
including video.

### Phase 3: Reversible cleanup (Critical) — done in Batch 17

Goal: users get disk space back safely.

- `sift clean`: move verified duplicates to the OS trash/recycle bin (FreeDesktop
  trash on Linux, Recycle Bin on Windows, Trash on macOS), with a crash-safe
  journal and restore support through `sift undo`.
- Keep `--keep`/`--dry-run` defaults and require explicit confirmation.

Gate: space is reclaimed; every removed file can be restored; originals untouched.

### Phase 4: Usability (High/Medium) — Batches 18–19 done; doctor/issue template moved to Batch 21

Goal: a non-developer can run it end to end.

- `sift run <roots>`: one command, sane defaults, bundled starter taxonomy,
  guided model fetch, dry-run summary, then apply. (Superseded in Batch 23:
  default run is scan + dedup + month date sort; semantic steps are opt-in.)
- Static HTML review page: side-by-side keeper and copy previews, approve or
  reject, writes a decisions file consumed by `organize`.
- Audit export: CSV and HTML from manifests and the journal.
- `sift doctor`: checks `ffmpeg`, `ffprobe`, `libheif`, model files, catalog health,
  permissions, and writes a report bundle for support. Issue template in the repo.

Gate: a non-dev completes the flow in one command and approves matches in the
review page.

### Phase 5: Scale, platforms and releases (High/Medium) — Batch 21 local work done; open: 1M/live-model benchmarks, CI/signing observed on push/tag, 3 pilots

Goal: known limits, tested platforms, repeatable releases.

- Bound embedding memory: streaming batches, decode concurrency caps, ORT memory
  tuning. Target under 2 GB RSS.
- Benchmark scripts for 10k, 100k and 1M files, publishing time, RAM and disk.
- External and network drives: detect disconnected roots, resume, and document
  behavior.
- Cross-OS CI with functional tests (scan, plan, apply, undo on a fixture), not
  just a smoke test. Upgrade tests from older catalog shapes.
- Signed releases (minisign or cosign) plus checksums. Installer checks for
  `ffmpeg`/`ffprobe` and offers `libheif` guidance.

Gate: 1M-file run within the documented budget; functional CI green on all three
OS; 3 pilots have run it more than once.

### Deferred

- Android app: after desktop repeat users exist.
- RAW, XMP and DAM integrations: when a pilot asks.
- Custom or larger models: when accuracy data shows the need.

## 4. Summary Order

Phase 0 was the initial blocker: data safety first.
Phase 2 and Phase 3 make the product trustworthy and actually useful.
Phase 4 makes it usable by non-developers. Phase 5 makes it measurable,
portable and publishable.
