# Delivery Slices and Gates

Status: Draft.

The combined product does not ship partial public releases. The slices below are internal work packages. Each slice must finish its tests and gate before the next slice depends on it.

## Rules for every slice

- Add Rust tests for every rule in the requirement IDs.
- Add CLI contract and golden JSON tests for new commands and fields.
- Add Kotlin unit tests for state mapping and DTO decoding.
- Add instrumented tests for Android code paths that touch storage, permissions, services, and JNI.
- Run the reset, state, and undo tests on a fixture library before closing a slice.
- Do not ship a feature behind a disabled UI button that has no working engine path.
- Keep Android UI text truthful about network, model import, permissions, and license notice.
- Never mark a technical or licensing gate passed without a dated test or written determination.

## Slice 0: Build and storage proof

**Purpose:** Prove the hard platform assumptions before large code changes.

Work:

- Create the `sift-mobile-ffi` crate and a minimal JNI `hello` call.
- Build `sift-media-core` for `aarch64-linux-android` with the chosen NDK and Rust version.
- Build a minimal Compose app that loads the library and calls `hello`.
- Run G-STORAGE on Android primary shared storage with both app and Termux. Validate portable JSON/JSONL operations, locks, atomic rename, fsync, crash recovery, and SQLite as a rebuildable cache. Do not change the authority model based on the result.
- Spike MobileCLIP2-S2 through `ort`/`open_clip_inference`, and `usearch`, on real Android arm64 hardware. Record latency, peak memory, and stability. Do not test only S0 or accept S0 as a fallback. Do not build UI around them yet.
- Test `MediaMetadataRetriever` frame extraction and HEIC decode on a real device.
- Record MobileCLIP2 license boundaries and notice requirements. Do not put weights in the repo or build artifacts.
- Check the F-Droid build environment and record G-FDROID status; F-Droid is a conditional target and GitHub can come first.
- Record results in this research tree.

Exit gate:

- G-NDK, G-FFI, and G-STORAGE have written results.
- G-ONNX has a real S2 Android arm64 result with latency, memory, and stability. S0 is not a silent fallback. G-USEARCH has a go/no-go or a compatible replacement plan.
- G-LICENSE has a written analysis with no claimed permission. Semantic release remains blocked if it cannot be satisfied.
- A real Android API 30 device and a current Android device run the JNI call.
- No UI user flow is built on an unproven gate.

## Slice 1: Library and state foundation

**Purpose:** Build root-local libraries and portable records with a clean reset.

Work:

- Implement library init, open, lock, revision, and atomic writes.
- Add library-relative path types and reject traversal and invalid UTF-8.
- Implement portable plan files, journal JSONL, operation records, and a derived catalog.
- Implement reconcile with failpoints for every intent boundary.
- Implement portable trash and clean journal records.
- Implement the accepted reset: 1.0 does not read, import, or modify old 0.3.1 multi-root state or legacy `dates.plan.json`. There is no migration command or legacy state mode.
- Implement CLI commands for `library init`, `library info`, and `plan list`.

Exit gate:

- CLI and a JNI smoke test open the same fixture library.
- A library copied to a new path keeps the same plan digest.
- A killed apply at every failpoint recovers without lost media.
- Catalog deletion rebuilds from portable data and scan.
- A reset test on a copied 0.3.1 fixture and a copied Photo Sorter fixture proves that old state and run records are not read or changed and user media is untouched. Fresh state scans the media normally.
- No existing desktop date workflow regresses in the default Rust tests except deliberate command-contract changes.

## Slice 2: Unified plans and date schemes

**Purpose:** Make the plan the only way shared modes change files. Add Busy days.

Work:

- Implement sort plan schema, seal, digest, revision checks, preflight, and apply from stored items.
- Implement plan edit operations for exclude, include, skip, and group rename/merge.
- Add Busy days scheme with day threshold, busy day naming, existing folder rules, and name rules.
- Keep calendar year, month, and week of month paths.
- Implement per-file date source, bounds, filename patterns, and library time zone.
- Implement plan dry-run and apply reports with operation records.
- Add plan show and items paging in CLI and API.

Exit gate:

- CLI plan create, edit, show, and apply use the stored plan.
- A stale revision, changed source, edited digest, and destination conflict each stop before mutation.
- Week/year/month current fixtures produce expected paths.
- Busy days unit tests cover 2 files, 3 files, 11 photos plus video, existing day folder, invalid names, and Unicode names.
- A plan digest is equal through CLI and JNI for a fixture library at two mount paths.
- Undo from an interrupted apply restores completed items.

## Slice 3: Android shell and date flow

**Purpose:** Make the primary Android workflow usable. This is still internal.

Work:

- Add Android module with Compose and Material 3 Expressive theme support.
- Implement onboarding pages, permission flow, folder picker, and library creation.
- Implement Library home with Week, Month, and Busy days presets and Review plan.
- Implement plan review, edit, apply progress, result, History, and undo preview.
- Implement foreground service, notifications, wake lock, and safe stop.
- Add JNI protocol methods and Kotlin repositories for these screens.
- Implement thumbnails and media viewer for One by one later. Date flow needs only simple thumbnails or icons.
- Add reset/release-note copy and About/licence shell. Onboarding must not promise Photo Sorter run-record or 0.3.1 state migration.
- Set display name `sift` and application ID `app.sift.android`; confirm no `INTERNET` permission.

Exit gate:

- A first-time user completes date sort from a test library on a real phone.
- Stop after one file leaves completed moves undoable.
- The CLI sees the Android operation in history and can undo it.
- A plan stale due to CLI change refreshes correctly in the app.
- UI test covers permission denial and library lock busy states.
- TalkBack and 200% text do not block Apply or Undo.
- No duplicate Kotlin planner writes a destination path.

## Slice 4: Remaining sort modes

**Purpose:** Add the remaining sort modes through the same plan engine.

Work:

- Implement Events, Location, Camera, Type, Extension, and Date, all files in Rust.
- Port the offline place data with attribution.
- Implement all-file scanning exclusions and Windows reserved name handling.
- Implement Events edit operations and the Busy days name flow in the UI.
- Implement One by one session queue, slots, immediate moves, and session undo.
- Add CLI mode creation and plan edits for each mode.

Exit gate:

- Each mode has a fixture library, CLI plan, and Android plan with the same digest.
- Reading errors are visible and do not cause silent skips.
- One by one moves are journaled and visible in the same History.
- A file moved from Date to Events and back to Date through undo returns to the exact original path.
- No mode writes directly at the library root.

## Slice 5: Duplicate review and portable trash

**Purpose:** Turn current CLI dedup into a complete review and cleanup flow.

Work:

- Rebase duplicate plans on library-relative paths and revision.
- Implement portable trash with sidecars and undo records.
- Implement clean plan and clean apply.
- Build Android duplicate reviews, keeper/copy UI, and trash view. Put the primary Trash entry in Library tools, with an optional Settings shortcut and count.
- Do not import legacy OS trash records. Portable trash is the 1.0 flow.
- Add keep/remove review updates through FFI and CLI.

Exit gate:

- Exact and near duplicate fixtures match current sift grouping.
- Keeper protection, undecided policy, and cross-group decisions pass.
- A clean plan moves copies to portable trash and undo restores them.
- Empty trash requires confirmation and cannot be undone.
- Android review page works with a large group.
- No keeper is moved in any test or crash point.

## Slice 6: MobileCLIP2

**Purpose:** Bring local semantic grouping into the shared product without network surprises.

Work:

- Pass G-ONNX, G-USEARCH, G-FORMAT, and G-VIDEO. G-ONNX requires S2 on real Android arm64 hardware.
- Pass G-LICENSE with a written determination. Do not assume conversion or open-source status grants permission. No model files in APK, CLI archive, git, or release assets.
- Implement explicit local model import. No in-app downloader and no `INTERNET` permission.
- Set MobileCLIP2-S2 as default. Add optional S0 only as an explicit user choice; no silent downgrade.
- Add model and recipe IDs to embedding and signature keys.
- Add Rust protocol for model status, import, indexing jobs, and error summaries.
- Add virtual groups and tags reads to CLI and Android.
- Add materialization plans that copy or link only.
- Add a starter taxonomy and shared taxonomy file.
- Record S2 real-device latency, peak memory, and stability; compare S0 only as optional information. Do not record a result without a device test.

Exit gate:

- G-ONNX and G-LICENSE have written results. If either is unpassed, do not enable Android semantic mode in a release.
- Date sort and exact dedup still work when no model is installed.
- No network access occurs in sorting, indexing, viewing, or materialization. The Android manifest has no `INTERNET` permission.
- Model import is explicit local storage import. No download control exists.
- S2 is the default. S0 is selected only by an explicit user action and never by an error path.
- Model license and research-purpose notice are shown before semantic mode is enabled.
- A virtual group does not move files.
- Materialization undo removes only created files.
- Embeddings survive cache clear only as a rebuildable cache, and the app explains the cost.
- S2 meets the agreed device memory and time budget. If it does not, semantic mode stays disabled for that device tier; S0 is not an automatic fallback.

## Slice 7: UX completion and hardening

**Purpose:** Complete the product surface and prepare a release candidate.

Work:

- Finish Settings, library switcher, time zone, diagnostics, About, and Library tools including Trash. An optional Trash shortcut and count may appear in Settings.
- Finish Compose Material 3 Expressive adaptation, large screens, landscape, and reduced motion.
- Add in-context explanations for all modes.
- Add crash recovery UI for interrupted operations and missing libraries.
- Add release signing, version check, and release workflow.
- Run the five-user usability test and fix repeated failures.
- Produce license notices and F-Droid package files if gates pass.
- Run device matrix and large-library performance tests.

Exit gate:

- All product invariants have tests or audit records.
- No open P0 or P1 bug.
- Reset behavior for 0.3.1 state and Photo Sorter run records is documented and tested: no legacy bridge, old files untouched, existing media scanned normally.
- The release document lists F-Droid status and every unpassed gate truthfully.
- All new docs, schema files, and generated CLI docs match code.

## Slice dependency graph

```mermaid
flowchart LR
    SL0["Slice 0: build and storage proof"] --> SL1["Slice 1: library and state"]
    SL0 --> SL3["Slice 3: Android shell"]
    SL1 --> SL2["Slice 2: plans and date"]
    SL2 --> SL3
    SL2 --> SL4["Slice 4: other modes"]
    SL2 --> SL5["Slice 5: duplicates"]
    SL1 --> SL5
    SL0 --> SL6["Slice 6: MobileCLIP2"]
    SL3 --> SL4
    SL3 --> SL5
    SL5 --> SL7["Slice 7: hardening"]
    SL4 --> SL7
    SL6 --> SL7
    SL3 --> SL7
```

## Stop conditions

Stop and update the design if any of these happens:

- A data-loss or overwrite path appears in a test.
- The Android app needs a second planner to finish a screen.
- Shared-storage validation cannot make portable JSON/JSONL state safe. Stop and review the accepted storage decision before more UI is built.
- F-Droid cannot build the native dependencies. Ship GitHub first, but update the release plan; F-Droid remains a conditional target.
- A model or native dependency has no acceptable license path.
- A safety invariant cannot be tested.
- The UI requires network access or broad permissions for semantics to work.
