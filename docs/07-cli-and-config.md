# CLI, JSON Output, and Configuration

## Global Flags
```text
sift [--out <DIR>] [--catalog <FILE>] [--json] [--jobs <N>] [--model-dir <DIR>] <command> ...
```
- `--out`: output root. Default `/home/paul/Pictures/paul-archive/`.
- `--catalog`: catalog path. Default `<out>/.sift/catalog.sqlite`.
- `--json`: emit machine-readable JSON on stdout. Human logs go to stderr.
- `--jobs`: worker threads. Default number of logical CPUs.
- `--model-dir`: local model directory. Default `<out>/.sift/models`.

## Commands
```text
sift scan <roots...>              Walk roots, record files, compute content hashes
sift dedup plan [--kinds ...]     Kinds: exact,creation,resized,similar (default all); writes manifests/dedup.plan.json, no changes
sift dedup apply [--plan <FILE>]  Copy/hardlink duplicates into _quarantine/; default plan is manifests/dedup.plan.json
sift models fetch [--model ID]    Download/verify model files into local model dir (default MobileCLIP2-S2)
sift embed [--model ID] [--limit N] [--batch-size N]  Embed pending images + videos (keyframes), checkpoint per batch
sift cluster [--model ID] [--threshold 0.80] [--k 10]  Build HNSW index, mutual-neighbor clusters, copy/hardlink to _review/clusters/
sift classify --taxonomy <FILE>   Zero-shot / prototype classify against taxonomy
sift organize                      Copy/hardlink classified media into sorted/
sift taxonomy init [--out FILE]   Write starter taxonomy.toml
sift status                        Show catalog counts and pending work
```

## Behavior Contract
- Plan/classify commands never modify media files.
- Apply/organize copy or hardlink only; never delete or move originals by default.
- Every command exits non-zero on fatal error and reports partial progress in JSON.
- Long commands are resumable; re-run skips cached work.
- JSON payloads are deterministic (sorted keys/order where applicable).

## JSON Envelope
All `--json` command output uses one top-level object:
```json
{
  "command": "dedup plan",
  "version": 1,
  "ok": true,
  "errors": [],
  "data": {}
}
```
`data` shape is command-specific. Errors include path, stage, and error kind.

## Taxonomy File (`taxonomy.toml`)
User-supplied, not stored in the repository by default.

```toml
version = 1

[[categories]]
name = "memes"
output = "memes"                     # optional folder override
prompts = [
  "a meme image with text captions overlaid",
  "a funny internet reaction image",
]
examples = []                        # optional folders/files for prototypes
threshold = 0.25
margin = 0.05

[[categories]]
name = "family"
prompts = ["a photo of family members"]
examples = ["/path/to/labeled/family"]
threshold = 0.22
margin = 0.04
```

Rules:
- At least one of `prompts` or `examples` is required per category.
- `threshold` and `margin` default from config (`0.25` and `0.05` initially, tuned after real runs).
- Categories with neither enough confidence nor margin go to `_review/unknown/`.
- Different categories must have unique output folder names.
- Taxonomy hash is stored with classifications so reruns are traceable.

## Config Resolution
1. CLI flags
2. `--config <FILE>` TOML if provided
3. Defaults

Config file keys mirror CLI flags: `out`, `catalog`, `jobs`, `model_dir`, `embed_model`, `taxonomy` (path), `batch_size`, clustering `threshold`, `k`.
Model files are local-only; no network unless `sift models fetch` is invoked.
