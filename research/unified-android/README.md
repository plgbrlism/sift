# Unified sift Research and Planning

Status: **Research only**. This branch does not change product code, tests, build files, or existing documentation.

This tree records the research and design for one sift product with two front ends:

- **CLI:** the reference surface for scripts and agents.
- **Android:** the main touch surface for phone photo libraries.
- **Rust core:** the single owner of media rules, plans, moves, journals, undo, and semantic records.

The baseline sources are listed in [references/sift-codebase.md](references/sift-codebase.md) and [references/photo-sorter-codebase.md](references/photo-sorter-codebase.md).

## Status of decisions

- **Accepted:** The owner confirmed the decision. All 13 former open questions are resolved or set as conditional targets as of 2026-12-31.
- **Proposed:** The plan recommends the choice. It still needs confirmation before implementation.
- **Conditional / Gate:** The direction is accepted, but release or implementation depends on an unpassed technical or licensing gate.

The complete register is [15-open-questions.md](15-open-questions.md). No owner question is still open. Technical and licensing gates stay unpassed until a dated test record or written determination exists.

## Reading order

Start with the product and the code facts. Read the design documents after that.

| File | Purpose |
|---|---|
| [00-glossary.md](00-glossary.md) | Terms used across all documents |
| [01-product-charter.md](01-product-charter.md) | Product goal, invariants, scope, and non-goals |
| [02-feature-parity.md](02-feature-parity.md) | Feature comparison of sift 0.3.1, Photo Sorter 1.0.0, and the target |
| [03-architecture.md](03-architecture.md) | Components, ownership, data flow, and boundaries |
| [04-library-state.md](04-library-state.md) | Library layout, portable state, rebuildable cache, locks, and legacy reset |
| [05-safety-contract.md](05-safety-contract.md) | Plan, apply, undo, recovery, and failure rules |
| [06-date-planning.md](06-date-planning.md) | Capture dates, calendar buckets, busy days, naming, and time zones |
| [07-sort-modes.md](07-sort-modes.md) | One by one, Events, Location, Camera, Type, Extension, and all-file date sort |
| [08-dedup-review-clean.md](08-dedup-review-clean.md) | Duplicate plans, review decisions, portable trash, and cleanup |
| [09-mobileclip2.md](09-mobileclip2.md) | MobileCLIP2-S2 default, local model import, license limits, virtual groups, and materialization |
| [10-android-ux.md](10-android-ux.md) | Information architecture, onboarding, screens, and Material 3 Expressive rules |
| [11-cli-contract.md](11-cli-contract.md) | Command, plan, JSON, and automation contract |
| [12-android-bridge.md](12-android-bridge.md) | JNI facade, media adapters, progress, cancellation, and thread rules |
| [13-build-release.md](13-build-release.md) | Repository layout, CI, Android build, signing, and F-Droid gates |
| [14-delivery-slices.md](14-delivery-slices.md) | Internal build slices and exit gates |
| [15-open-questions.md](15-open-questions.md) | Resolved owner decisions, proposed choices, and unpassed verification gates |
| [16-g-storage-report.md](16-g-storage-report.md) | G-STORAGE harness, host evidence, cache decision, and missing device evidence |
| [17-android-screen-spec.md](17-android-screen-spec.md) | Verified Compose pins, screen specs, fixture boundary, and UI test evidence |

Reference notes:

| File | Purpose |
|---|---|
| [references/sift-codebase.md](references/sift-codebase.md) | Analysis of sift at `ccc87b7` |
| [references/photo-sorter-codebase.md](references/photo-sorter-codebase.md) | Analysis of Photo Sorter at `0129bd4` |
| [references/photo-sorter.md](references/photo-sorter.md) | Photo Sorter facts, license, and reuse boundaries |
| [references/mobileclip2-license.md](references/mobileclip2-license.md) | MobileCLIP2 weight, ONNX derivative, and redistribution license notes |
| [references/android-ffi-recipe.md](references/android-ffi-recipe.md) | Minimal JNI protocol v1 and Android build recipe |
| [references/g-fdroid-report.md](references/g-fdroid-report.md) | Dated G-FDROID verification result and blockers |
| [references/prior-art.md](references/prior-art.md) | Earlier tool research and limits |

## Branch rules

- Add research and planning documents only.
- Do not copy source code into this branch.
- Do not edit code or existing product documentation on this branch.
- Use Mermaid for diagrams. GitHub renders it.
- Write in ASD-STE100 style: short sentences, active voice, fixed terms, and one instruction per sentence.
- Use requirement IDs such as `SAFE-01` and `DATE-03`. Tests must refer to these IDs.
- Mark a statement about current behavior with its source path. Mark a proposal with **Proposed**.

## Baseline versions

| Project | Revision | Date |
|---|---|---|
| sift | `ccc87b7376f4b065f921b4b1c553983510f03d178fdf56c2d585885dd14caec9` (v0.3.1) | 2026-12-28 |
| Photo Sorter for Android | `0129bd439b25c3ce98b8ef4df23c6d991d7ebbf2` (`main`; code matches tag `v1.0.0` at `35daaf4`) | 2026-12-10 |

The local reference checkout is `~/source/Photo-Sorter-Android`.

## Document status

| Document | Status | Main verification inputs or proposed choices |
|---|---|---|
| 00 to 03 | Decisions finalized | Technical gates listed in 15 |
| 04 to 05 | Decisions finalized | G-STORAGE; plan format and portable trash details |
| 06 to 07 | Draft | Library time zone, Busy days path, mode tree paths |
| 08 to 09 | 09 owner decisions finalized | G-LICENSE, G-ONNX, G-MEMORY; virtual groups, materialization |
| 10 to 12 | Draft | Copy review, plan edit verbs, bridge protocol |
| 13 to 15 | Decisions finalized; draft details | G-NDK, G-FFI, G-USEARCH, G-VIDEO, G-ONNX passed; G-MEMORY budget pending; G-LICENSE deferred; G-STORAGE Android 11 and G-FDROID pending |
| 16 | Host + Android 14 lease-lock + Termux pass | G-STORAGE unpassed; physical Android 11 missing under D-25; cache placement surface-local |
| 17 | UI shell evidence only | Fixture state; Compose pins verified; real core tests pending |
