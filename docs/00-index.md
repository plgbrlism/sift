# sift Documentation Index

sift is a local Rust CLI for fast, reversible date-bucket sorting of large photo and video archives. Deduplication and optional local vision grouping support manual sorting.

1. `01-scope.md`: Problem, primary workflow, supporting features, scope, success criteria.
2. `02-architecture.md`: Pipeline, catalog, storage, output layout, safety.
3. `03-constraints.md`: Hardware, scale, platform, safety constraints.
4. `04-phase1-dedup.md`: Supporting duplicate planning, review, and cleanup.
5. `05-phase2-semantic.md`: Experimental local vision grouping and classification.
6. `06-references.md`: Upstream references and reuse boundaries.
7. `07-cli-and-config.md`: CLI contract, JSON output, manifests, taxonomy config.
8. `08-execution-batches.md`: Historical implementation batches.
9. `09-eval.md`: Duplicate accuracy evaluation and thresholds.
10. `10-benchmarks.md`: Scale and memory benchmarks.
11. `11-license-audit.md`: Dependency license audit.
12. `12-ai-agent-onboarding.md`: Agent scope, commands, paths, safety, automation.
13. `13-release.md`: Versioning, crate publishing, and GitHub releases.
14. `WORKLOG.md`: Running CLI worklog.
15. `roadmap.md`: Implementation roadmap.
16. `schemas/v1/`: JSON Schema files for the envelope and each command.
17. `generated/`: Generated shell completions and man pages (`scripts/gen_cli_docs.sh`).
