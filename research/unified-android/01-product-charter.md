# Product Charter

Status: Draft. Accepted product direction, with proposed details marked.

## Purpose

sift turns a large local photo and video library into small, reviewable groups. The user sees a plan before any file moves. The user can apply the plan and reverse it.

sift runs on a computer as a CLI and on Android as an app. Both surfaces use the same Rust engine. A library has one state. The CLI and the Android app can operate on the same library and see the same plans, history, and undo records.

## Product sentence

> Choose a library. Review the plan. Apply it. Undo it if needed.

Every primary screen and command must support this sentence.

## Users

- **Phone user:** has many photos and videos, wants date folders and small manual batches, and needs clear feedback.
- **CLI user:** has local archives, uses scripts, and needs stable commands and JSON.
- **Agent:** calls the CLI or JSON API, must never infer permission to change files, must inspect plans and errors, and must use explicit apply operations.
- **Power user:** uses both surfaces on one library. The power user expects one history and one undo stack.

## Accepted decisions

These owner-confirmed decisions were finalized on 2026-12-31. The full register is in [15-open-questions.md](15-open-questions.md).

| ID | Decision | Status | Source |
|---|---|---|---|
| D-01 | One product has one Rust core and two front ends: CLI and Android. | Accepted | User direction |
| D-02 | The CLI and JSON contract are the reference surface. The Android app uses the same core rules. | Accepted | User direction |
| D-03 | Plans, journal, review decisions, and undo state are portable and stored with the library. | Accepted | Design choice |
| D-04 | The date feature includes calendar buckets and Photo Sorter's smart day buckets. | Accepted | User choice |
| D-05 | The 1.0 scope includes all sort modes and cleanup. MobileCLIP2 is included. Qwen/llama.cpp VLM modes are not included. | Accepted | User choice |
| D-06 | Android distribution targets GitHub releases and F-Droid. Play Store is not a 1.0 target. | Accepted | User choice |
| D-07 | The Android app uses Material 3 Expressive and includes onboarding. | Accepted | User direction |
| D-08 | The Android app does not have a separate planner in the final product. Rust plans every shared mode. | Accepted | Product invariant |
| D-09 | Android uses shared library state instead of keeping plans only in app storage. | Accepted | User choice |
| D-10 | The combined app is a separate product, not a silent upgrade of Photo Sorter 1.0.0. | Accepted | Product decision |
| D-11 | Portable JSON and JSONL records are authoritative. SQLite is a rebuildable cache only. Validate Android and Termux storage behavior. | Accepted | Owner decision 2026-12-31 |
| D-12 | Replace and reset the old multi-root catalog and state. No legacy bridge or workspace migration. Do not touch user media during reset. | Accepted | Owner decision 2026-12-31 |
| D-13 | Do not automatically import Photo Sorter 1.0.0 run records. Scan existing media normally. | Accepted | Owner decision 2026-12-31 |
| D-14 | Android 1.0 uses explicit local model import. No in-app downloader and no `INTERNET` permission. | Accepted | Owner decision 2026-12-31 |
| D-15 | Android display name is `sift`; application ID is `app.sift.android`. | Accepted | Owner decision 2026-12-31 |
| D-16 | Keep F-Droid as a target, pending dependency and build-policy verification. GitHub releases can come first. | Accepted as conditional target | Owner decision 2026-12-31 |
| D-17 | MobileCLIP2-S2 is the default on Android. S0 is optional only and never a silent downgrade. Retain MobileCLIP2 as the intended model and document its licensing limits. | Accepted; license gate unpassed | Owner decision 2026-12-31 |
| D-18 | Require real Android arm64 validation of MobileCLIP2-S2 performance, memory, and stability. | Accepted; gate unpassed | Owner decision 2026-12-31 |
| D-19 | Support primary shared storage first. Add removable SD support only after device validation. | Accepted | Owner decision 2026-12-31 |
| D-20 | One by one excludes managed sort trees by default. Allow explicit opt-in. | Accepted | Owner decision 2026-12-31 |
| D-21 | Keep the new plan schema separate under `.sift/plans/`. Legacy `dates.plan.json` remains read-only and is not applied by 1.0. | Accepted | Owner decision 2026-12-31 |
| D-22 | Trash is under Library tools, with an optional Settings shortcut and count. | Accepted | Owner decision 2026-12-31 |
| D-23 | MobileCLIP2 weights and ONNX or other derivatives are under the Apple Machine Learning Research Model License (research purposes only), not the sift or MIT code license. Redistribution and commercial-use boundaries apply; the release gate is unpassed. | Accepted; licensing gate unpassed | Owner decision 2026-12-31 |

## Proposed delivery choices

These remain recommendations. The full list is in [15-open-questions.md](15-open-questions.md).

| ID | Decision | Status | Note |
|---|---|---|---|
| P-01 | The repository keeps `android/` on the main branch. A long-lived GUI branch is not used. | Proposed | Release tags attach CLI archives and the Android APK. |
| P-03 | Android 1.0 supports `arm64-v8a` only. | Proposed | S2 validation is still required. |
| P-04 | Store a library time zone in `library.json` and include it in date plans. | Proposed | Same date on CLI and Android. |

## Product invariants

These rules are not features. They are release blockers when broken.

- **INV-01:** No file changes without an explicit apply action. A preview, scan, plan edit, or semantic run must not move media.
- **INV-02:** The Rust core owns all target paths, collisions, plan digests, journals, and undo records for shared modes. The Android app must not calculate a destination path.
- **INV-03:** One library has one writer at a time. A library lock covers every mutation.
- **INV-04:** sift never overwrites a file. A collision is a new name or a blocked item. The rule applies to sort, clean, and undo.
- **INV-05:** sift never deletes media as a side effect of sorting, cleanup, or undo. Permanent deletion is a separate explicit action for portable trash.
- **INV-06:** Every mutation writes a durable intent before it changes the file system.
- **INV-07:** Undo verifies content before it moves a file. A changed file stays in place and is reported.
- **INV-08:** A plan applies only when the library revision and source metadata still match. A stale plan fails closed.
- **INV-09:** The CLI and the Android app produce the same plan digest for the same library, options, and inputs. Paths in the digest are library-relative.
- **INV-10:** Sorting, deduplication, review, undo, and audit work without network access. No telemetry and no automatic upload.
- **INV-11:** Semantic results are advisory and virtual by default. No semantic result moves or removes media without a normal plan and apply.
- **INV-12:** Uninstalling the Android app does not remove library state, plans, journal, review decisions, or undo history.
- **INV-13:** A file outside the managed tree is never changed unless it is a source listed in a sealed plan or an explicit One by one target.
- **INV-14:** Unknown files in the managed tree are never moved, overwritten, or deleted. Re-bucketing touches only files with a matching hash and ownership record.
- **INV-15:** User-visible copy tells the truth about permissions, network use, model import, and licensing notices.

## Target 1.0 scope

### Primary date workflow

- Week of month, Month, and Year calendar buckets.
- **Busy days** scheme with adaptive day folders and named busy days.
- Undated bucket.
- Flat and preserve layouts for calendar date sort.
- Re-bucketing of sift-owned date files without a rescan of file content when the hash is unchanged.
- A plan edit step before apply.

### Other sort modes

- **One by one:** one file at a time and immediate, journaled moves.
- **Events:** time-gap groups with name, merge, split, and skip decisions.
- **Location:** offline country and city folders from GPS.
- **Camera:** camera make and model folders.
- **Type / source:** camera photos, screenshots, WhatsApp, videos, and other.
- **Extension:** all regular files grouped by extension.
- **Date, all files:** all regular files grouped by capture date or file time.

### Cleanup

- Exact and near-duplicate plans. Near-duplicate groups are review-only unless the user approves a copy.
- Per-copy keep, remove, and undecided decisions.
- Keeper protection across groups.
- Approved copies move to portable trash with journal and undo.
- Explicit trash view and explicit empty action.

### Semantic support

- MobileCLIP2-S2 is the default on CLI and Android. S0 is optional only and never a silent downgrade.
- Android requires explicit local model import. There is no in-app downloader and no `INTERNET` permission in 1.0.
- MobileCLIP2 weight terms are research-only (`apple-amlr`); ONNX derivatives keep those terms. Release of the semantic feature depends on the unpassed `G-LICENSE` gate.
- Real Android arm64 validation of S2 performance, memory, and stability is required before enabling semantic mode.
- Local image and video frame embeddings.
- Visual clusters and taxonomy labels as virtual tags.
- An optional explicit materialization plan that creates copies or links; source media does not move.

### Android experience

- First-run onboarding with a real safety example.
- Clear file-access explanation and recovery when access is denied or revoked.
- Library picker and switcher.
- Date plan presets with progressive disclosure for other modes.
- Plan review and edit, apply progress, result, History, undo preview, and undo.
- Foreground work with notification and a safe stop action.
- Material 3 Expressive colour, type, shape, and motion.
- Portrait, landscape, large screens, TalkBack, large text, and reduced motion.
- About and license notices.

### CLI and automation

- Compatible command verbs stay available for a single new library. Old 0.3.1 multi-root state and `--state-dir`/`--out` workspace forms are not carried forward.
- A general plan command set for all sort modes.
- New plan schema under `.sift/plans/`; legacy `dates.plan.json` remains read-only and is not applied.
- Stable JSON envelopes, plan files, schema versions, exit codes, and typed errors.
- Dry-run defaults. Explicit apply actions. `--no-input` never authorizes mutation.
- Cross-surface contract tests and golden fixtures.

## Non-goals for 1.0

- Cloud processing, accounts, sync, telemetry, or crash upload.
- Photo or video editing.
- Compression, metadata removal, blur detection, pocket-shot detection, or aesthetic scoring.
- Face recognition, person identification, or family identification.
- VLM captions, chat, or generative organization.
- Automatic deletion without an explicit trash action.
- Full Play Store distribution or SAF-only storage.
- iOS.
- Cross-device shared library over a network.
- A format conversion or transcoding tool.
- An automatic background watcher. Runs start from a user action or an explicit CLI call.

## Success criteria

- A new user can explain in their own words what Preview, Apply, and Undo do after onboarding.
- A plan for 10,000 files can show a summary in under 2 seconds after a warm scan on the target phone. The plan list pages can scroll without loading all items.
- The CLI and Android app produce the same digest for the same fixture library.
- A killed apply leaves a recoverable journal. Reconcile and undo complete without data loss.
- The Android app can apply and undo a date sort with the CLI state visible in History.
- No test or audit finds a path that overwrites an occupied destination.
- A signed APK installs on Android 11, 13, and current Android. F-Droid build gates pass before the first F-Droid listing.
- Release artifacts include license notices for all reused Photo Sorter assets and data.
