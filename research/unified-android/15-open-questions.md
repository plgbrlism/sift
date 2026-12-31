# Decision Register and Verification Gates

Status: Owner decisions finalized 2026-12-31. No owner questions remain open. Technical and licensing gates are unpassed until actual evidence exists.

All 13 questions from the previous draft are resolved. The tables below separate owner-confirmed decisions, design recommendations that still need confirmation, and verification gates that cannot be closed by a document edit.

## Owner-confirmed decisions

| ID | Decision | Impact |
|---|---|---|
| D-01 | One shared Rust core and two front ends: CLI and Android. | Architecture, build, state |
| D-02 | CLI and JSON are the reference surface. | CLI contract, bridge, tests |
| D-03 | Library state is root-local and shared across surfaces. | Library layout, locking |
| D-04 | Date features include calendar buckets and Busy days (smart days). | Date planner, UI presets |
| D-05 | 1.0 includes all sort modes, cleanup, and MobileCLIP2. Qwen/llama.cpp VLM modes are not included. | Product scope |
| D-06 | Android distribution targets GitHub releases and F-Droid. Play Store is not a 1.0 target. | Release channels |
| D-07 | Android uses Material 3 Expressive and includes onboarding. | UI, tests |
| D-08 | No second Kotlin planner in the final product. | Bridge, architecture |
| D-09 | Android uses shared library state instead of keeping plans only in app storage. | Portability, uninstall behavior |
| D-10 | The combined app is a separate product, not a silent upgrade of Photo Sorter 1.0.0. | Application identity |
| D-11 | Portable JSON and JSONL records are authoritative. SQLite is a rebuildable cache only. Validate Android and Termux storage behavior. | State, recovery |
| D-12 | Replace and reset the old multi-root catalog and state. Do not add a legacy bridge or workspace migration. Do not touch user media during reset. | CLI, migration |
| D-13 | Do not automatically import Photo Sorter 1.0.0 run records. Scan existing media normally. | Compatibility |
| D-14 | Android 1.0 uses explicit local model import. No in-app downloader and no `INTERNET` permission. | Android model setup |
| D-15 | Android display name is `sift`; application ID is `app.sift.android`. | Package, signing |
| D-16 | Keep F-Droid as a target, pending dependency and build-policy verification. GitHub releases can come first. | Packaging |
| D-17 | MobileCLIP2-S2 is the default on Android. S0 is optional only and never a silent downgrade. Retain MobileCLIP2 as the intended model and document its licensing limits. | Semantic default, release gate |
| D-18 | Require real Android arm64 validation of MobileCLIP2-S2 performance, memory, and stability. | Semantic build gate |
| D-19 | Support primary shared storage first. Add removable SD support only after device validation. | Android storage scope |
| D-20 | One by one excludes managed sort trees by default. Allow explicit opt-in. | One by one queue |
| D-21 | Keep the new plan schema separate under `.sift/plans/`. Legacy `dates.plan.json` remains read-only and is not applied by 1.0. | Plan storage |
| D-22 | Trash is under Library tools, with an optional Settings shortcut and count. | Android navigation |
| D-23 | MobileCLIP2 weights and ONNX or other derivatives are under the Apple Machine Learning Research Model License (research purposes only), not the sift or MIT code license. Redistribution and commercial-use boundaries apply; the release gate is unpassed. | Licensing |
| D-24 | On 2026-12-31 the owner directed continued MobileCLIP2-S2 default development as experimental and academic work, with license determination deferred until a working end product exists. This is risk acceptance, not a license determination. No model weights go in git, APK, CLI archive, or release asset. `G-LICENSE` remains unpassed. | Experimental default, deferred license gate |
| D-26 | On 2026-12-31 the owner accepted the G-MEMORY budget for the Android 14 arm64 phone tier: max VmHWM 512 MiB and max PSS 128 MiB. The 30-minute S2 soak recorded max VmHWM 445,704 KiB and max PSS 101,194 KiB with 0 failures. | G-MEMORY passed on tested Android 14 device tier |
| D-25 | On 2026-12-31 the owner directed Phase 2 work to proceed on the available Android 14 physical device because no Android 11 phone is available. API 30 emulator testing may be used for compatibility smoke only. `G-STORAGE` and `G-DEVICE` remain unpassed until physical Android 11 evidence exists or the owner explicitly changes the gate scope. Do not tag 1.0. | Phase 2 unblocked; Android 11 release gate open |

## Resolved questions

| ID | Resolution | Status | Consequence |
|---|---|---|---|
| Q-STORAGE | Portable JSON/JSONL is authoritative. SQLite is a rebuildable cache. Validate Android and Termux storage behavior. | **Resolved — Accepted architecture; storage gate unpassed** | `G-STORAGE` still needs device evidence for lock, rename, fsync, recovery, and cache behavior. It cannot change authoritative-state rules. Cache placement is surface-local (Accepted 2026-12-31); the host harness passes host tests only. |
| Q-MULTIROOT | Replace/reset the old multi-root catalog and state. No legacy bridge or workspace migration. Do not touch user media. | **Resolved — Accepted** | 1.0 opens fresh per-library state only. Old state and old plans are not imported. |
| Q-PHOTO-MIGRATE | No automatic import of Photo Sorter run records. Existing media is scanned normally. | **Resolved — Accepted** | No run-record importer. Existing folders in the library are ordinary source media. |
| Q-MODEL-DELIVERY | Explicit local model import. No in-app downloader or `INTERNET` permission in 1.0. | **Resolved — Accepted** | APK manifest has no `INTERNET`. Model setup uses a storage import flow. CLI keeps explicit `sift models fetch`. |
| Q-MODEL-ID | Retain MobileCLIP2 as the intended model. Document academic/research and commercial boundaries, including weight and ONNX redistribution. | **Resolved — Accepted direction; licensing gate unpassed** | Intended model remains MobileCLIP2. Semantic release depends on `G-LICENSE`; no license permission is assumed. |
| Q-ANDROID-ID | Display name `sift`; application ID `app.sift.android`. | **Resolved — Accepted** | Fixed package identity and display name. |
| Q-FDROID | Keep F-Droid as a target, pending dependency and build-policy verification. GitHub releases can come first. | **Resolved — Conditional target** | F-Droid build is not a 1.0 prerequisite for GitHub release, but remains a target. `G-FDROID` stays unpassed until tested. |
| Q-ONNX | Require real Android arm64 validation of MobileCLIP2-S2 performance, memory, and stability. | **Resolved — Required validation; gate unpassed** | No semantic enablement on Android until S2 passes on real hardware. S0 is not an automatic fallback. |
| Q-SD | Primary shared storage first; removable SD support only after device validation. | **Resolved — Accepted; SD validation pending** | 1.0 claims primary shared storage only. SD support is not promised until device tests pass. |
| Q-ONE-BY-ONE | Exclude managed sort trees by default. Allow explicit opt-in. | **Resolved — Accepted** | Default queue scans files outside managed sort trees. Opt-in includes managed sort media, never protected folders. |
| Q-MODEL-DEFAULT | MobileCLIP2-S2 is the Android default. S0 is optional only; never silently downgrade. | **Resolved — Accepted** | Default model id is S2 on CLI and Android. S0 requires an explicit user choice and stays clearly labeled. |
| Q-SCHEMA-V1 | Keep the new plan schema separate under `.sift/plans/`. Legacy `dates.plan.json` remains read-only. | **Resolved — Accepted** | 1.0 plans are new schema files. 1.0 does not rewrite or apply old `dates.plan.json` files. |
| Q-TRASH-UI | Trash belongs under Library tools, with an optional Settings shortcut and count. | **Resolved — Accepted** | Primary Trash entry is in Library tools. Settings may show a shortcut or count only. |

## Design recommendations that still need confirmation

These choices are not among the 13 finalized questions. They remain **Proposed**.

| ID | Proposal | Why it matters | Default in planning until confirmed |
|---|---|---|---|
| P-01 | Keep `android/` on main; attach APK to release tags. | Avoids a stale GUI branch. | Use this default |
| P-03 | Android 1.0 supports `arm64-v8a` only. | Reduces native build scope. | Use this default; S2 validation is still required |
| P-04 | Store a library time zone in `library.json` and include it in date plans. | Same date on CLI and Android. | Use this default |
| P-05 | Put Busy days below `Sift/Dates/SmartDays/`. | Keeps 0.3.1 calendar paths stable for new libraries. | Use this default |
| P-06 | Portable trash below `Sift/Trash/` for clean and undo. | Shared cleanup across surfaces. | Use this default |
| P-07 | All mode output goes below mode trees under `Sift/`. | Prevents root clutter and ownership ambiguity. | Use this default |
| P-08 | All modes require a plan except One by one. | Safety consistency. | Use this default |
| P-09 | Plan edits are limited to exclude, include, group rename/merge, group skip, event split, and day names. | Keeps digest and UI clear. | Use this default |
| P-10 | History uses Archive, not Forget; active undo records are never deleted. | Preserves reversibility. | Use this default |
| P-11 | Undo conflict default is refuse; explicit new-name restore is optional. | No overwrite and no silent renames. | Use this default |
| P-12 | Semantic results are virtual by default; materialization copies or links only. | Avoid moving files for advisory data. | Use this default |
| P-14 | Keep sift's 1970 lower bound for metadata dates; file-name dates start at 2000. | Clear date bounds. | Use this default |
| P-15 | Use 3 files for a day folder and 11 photos for a Busy days name prompt. | Matches Photo Sorter. | Use this default |

## Verification and licensing gates

Only `G-NDK` has a dated pass. Do not mark any other gate passed without a dated test record or a written license determination with its source.

| Gate | What must be proved | Current status | If it fails |
|---|---|---|---|
| G-NDK | Rust core and `sift-mobile-ffi` cross-build for `aarch64-linux-android` with the chosen NDK and Rust toolchain. | **Passed 2026-12-31** — Rust 1.89.0, NDK `28.2.13676358`, cargo-ndk 4.1.2. See [evidence](evidence/2026-12-31-g-ndk-g-ffi.md). | Block Android native slices. |
| G-FFI | JNI library loads on a real Android device and opens a fixture library. | **Passed 2026-12-31** — debug and minified release APKs pass on Android 14 arm64; see [device evidence](evidence/2026-12-31-g-ffi-device.md). | Do not build UI flows that need the core. |
| G-STORAGE | Android primary shared storage and Termux support the chosen lock, atomic rename, fsync, recovery, and SQLite cache behavior. Portable JSON/JSONL is already the accepted authority. | **Unpassed** — host passes; Android 14 lease-lock and real Termux peer pass (17 pass, 0 fail, 1 pending crash mode separately passed). Physical Android 11 still missing; Phase 2 proceeds under D-25. See [16-g-storage-report.md](16-g-storage-report.md). Cache placement is surface-local. | Keep authoritative portable records and the exclusive-directory lease lock. Do not mark G-STORAGE passed before Android 11 evidence or an explicit gate change. |
| G-ONNX | MobileCLIP2-S2 runs on Android arm64 API 30+ in a real-device test with recorded latency, memory, and stability. | **Passed 2026-12-31** — Android 14 local S2 indexing, latency, memory, and 30-minute soak passed: 278 iterations, 0 failures, 1803 s. See [soak report](evidence/semantic-soak/soak-report.json) and [workflow evidence](evidence/workflow-device/sift-workflow.log). | Do not enable Android semantic mode. S0 is not a silent fallback. A scope change needs an owner decision. |
| G-USEARCH | `usearch` builds and searches on Android arm64. | **Passed 2026-12-31** — real Android 14 device, 1,000 vectors, recall@10 1.0, save/load ok; see [device evidence](evidence/2026-12-31-r-ml-device.md). | Use a compatible replacement behind the same result model, or disable semantic mode. |
| G-DECODE | HEIC and AVIF decode through the Android adapter into a stable frame recipe. | **Unpassed — partial** — HEIC passed; AVIF returned unsupported on the Android 14 test device. | Report unsupported inputs. Keep date sort and exact dedup. |
| G-VIDEO | Video frame extraction works on Android for supported formats. | **Passed 2026-12-31** — MP4/MOV/3GP/MKV/WebM frame extraction stable on device; see [device evidence](evidence/2026-12-31-r-ml-device.md). | Report unsupported inputs. Keep date sort and exact dedup. |
| G-FDROID | F-Droid can build Rust, native dependencies, and the APK from tag without build-time network and under its policy. | **Blocked 2026-12-31** — see [references/g-fdroid-report.md](references/g-fdroid-report.md). | Ship GitHub releases only. Keep F-Droid as a target. |
| G-LICENSE | MobileCLIP2 weight use and redistribution terms, ONNX derivatives, ONNX Runtime notices, and sift distribution are compatible with the release. | **Unpassed; deferred by owner per D-24** — no written determination. See [references/mobileclip2-license.md](references/mobileclip2-license.md). | Do not ship MobileCLIP2 integration in a release until resolved or replaced by owner decision. Keep weights out of git, APK, and archives. |
| G-MEMORY | S2 fits the agreed phone memory budget without process instability. | **Passed 2026-12-31** — 30-minute Android 14 soak: 278 iterations, 0 failures, max VmHWM 445,704 KiB (435.3 MiB), max PSS 101,194 KiB (98.8 MiB), within D-26 budget 512 MiB / 128 MiB. | Do not enable S2 or lower the scope without an owner decision. Explicit S0 is a separate user-visible option; it is not an automatic downgrade. |
| G-DEVICE | Required Android 11 and current Android devices pass the full device matrix on primary shared storage. | Unpassed. Android 14 / API 34 arm64 device tested; Android 11 physical device remains missing. API 30 emulator smoke is compatibility-only under D-25. | Do not tag 1.0. |

## Phase 1 prototype branches

Phase 1 prototypes are preserved on local WIP branches. They are references, not accepted product code:

- `research/r-android`: minimal FFI protocol, Android shell, build script, G-NDK/G-FFI evidence.
- `r-core/core-plan`: library, plan, journal, date policy, and reset prototype. No dated evidence report.
- `work/r-fdroid`: G-FDROID report.
- `work/r-license`: license analysis, notice assets, and consent screens.
- `work/r-ml`: Android arm64 ML spike, host evidence, local model import tests.
- `work/r-ux`: Compose Material 3 Expressive fixture shell and screen spec.
- `wip/phase1-main`: G-STORAGE harness and Slice 5 portable trash prototype.

Do not merge these branches wholesale. Their library, plan, FFI, and Android scaffolds conflict. Reconcile them into one Phase 2 implementation after the required gate evidence exists.

## Rules for unpassed gates

- Do not claim a test passed from a design document.
- Do not add a network permission because a model gate is hard.
- Do not bundle MobileCLIP2 weights in the APK, CLI archive, or GitHub release.
- Do not apply old 0.3.1 state or legacy `dates.plan.json`.
- Do not delete or move user media during a state reset.
- Do not silently switch from S2 to S0.
- Do not claim removable SD support before its device validation.
- Do not mark F-Droid ready before `G-FDROID` passes.

## Decision update rule

When a decision changes:

1. Update this register.
2. Update every affected document.
3. Add a note in the document status line with the new decision date.
4. Do not edit code on this branch.
