# sift Documentation Index

sift is a local, offline Rust CLI pipeline for photo and video deduplication, date sorting, and optional semantic tagging.

1. `01-scope.md` — Problem statement, goals, scope, success criteria.
2. `02-architecture.md` — Pipeline, catalog, output layout, safety.
3. `03-constraints.md` — Hardware, scale, safety, platform constraints.
4. `04-phase1-dedup.md` — Exact and perceptual deduplication.
5. `05-phase2-semantic.md` — Local embeddings, clustering, taxonomy classification.
6. `06-references.md` — Upstream references and reuse boundaries.
7. `07-cli-and-config.md` — CLI contract, JSON output, manifests, taxonomy config.
8. `08-execution-batches.md` — Historical implementation batches.
9. `09-eval.md` — Accuracy evaluation and thresholds.
10. `10-benchmarks.md` — Scale and memory benchmarks.
11. `11-license-audit.md` — Dependency license audit.
12. `WORKLOG.md` — Running CLI worklog.
13. `roadmap.md` — CLI roadmap.
14. `schemas/v1/` — JSON Schema files for the envelope and each command.
15. `generated/` — Generated shell completions and man pages (`scripts/gen_cli_docs.sh`).
