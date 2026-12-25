# sift Documentation Index

This directory defines the scope, constraints, and technical direction for **sift** — a local, zero-token, Rust CLI pipeline for photo and video deduplication and semantic grouping.

> **Status:** Scope finalized v0.1 on 2026-12-24. Implementation runs batch by batch as defined in `08-execution-batches.md`. Each batch updates docs and `WORKLOG.md`.

## Reading Order
1. `01-scope.md` — Problem statement, goals, in/out of scope, success criteria.
2. `02-architecture.md` — Pipeline, catalog, output layout, code reuse.
3. `03-constraints.md` — Hardware, scale, safety, platform constraints.
4. `04-phase1-dedup.md` — Exact and perceptual deduplication.
5. `05-phase2-semantic.md` — Keyframes, local embeddings, indexing, clustering, taxonomy classification.
6. `06-references.md` — Upstream repositories and reuse boundaries.
7. `07-cli-and-config.md` — CLI contract, JSON output, taxonomy config.
8. `08-execution-batches.md` — Batch-by-batch implementation and verification plan.
9. `WORKLOG.md` — Running record of completed work and decisions.
10. `09-eval.md` — Labeled eval set format, `sift eval`, published dedup accuracy and threshold tuning.
11. `10-benchmarks.md` — Memory bounds, benchmark harness, measured scale results and open 1M gate.
12. `11-license-audit.md` — Dependency license audit (default and all-features graphs).
13. `12-ui-architecture.md` — Shared core/UI contract, GPUI desktop and Android Compose plan.
14. `roadmap.md` — Release-readiness audit, defects, and phased roadmap to industry standard.
