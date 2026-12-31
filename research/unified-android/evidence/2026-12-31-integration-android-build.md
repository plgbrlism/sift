# Integration Branch Android Verification

Date: 2026-12-31. Branch: `phase2/integration` at `134336e`.

## Commands

```text
./scripts/build-android-ffi.sh
./android/gradlew -p android :app:testDebugUnitTest :app:assembleDebug :app:lintDebug --offline --no-daemon
```

Environment: JDK 17, Android SDK platform 37.1, build-tools 36.0.0, NDK 28.2.13676358, rustc 1.89.0, cargo-ndk 4.1.2.

## Results

- Rust FFI arm64 release build: passed.
- Android JVM unit tests: 5 tests, 0 failures, 0 errors, 0 skipped.
- Debug APK: built, 39 MB.
- APK SHA-256: `afd879a4dd74a5e9172761b624ba56f6f651e63d4c76dd6c31397387c62c5781`.
- Lint: passed with warnings only (`ScopedStorage`, `OldTargetApi`, `ChromeOsAbiSupport`, and Kotlin deprecation/unused warning notes). No lint errors.
- APK permissions: `MANAGE_EXTERNAL_STORAGE`, `FOREGROUND_SERVICE`, `FOREGROUND_SERVICE_SPECIAL_USE`, `POST_NOTIFICATIONS`, `WAKE_LOCK`. No `INTERNET` permission.

## Bridge mode support

`plan.create` now dispatches through `create_plan_for_mode_name`. The bridge accepts `mode`, `granularity`, `layout`, `day_names`, `gap_hours`, `min_files`, and `date_source` for all core plan modes: date calendar, Busy days, events, location, camera, type, extension, and all-file date modes.

Re-verified after the bridge change:

```text
cargo test --workspace
./scripts/build-android-ffi.sh
./android/gradlew -p android :app:testDebugUnitTest :app:assembleDebug :app:lintDebug --offline --no-daemon
```

All passed. New debug APK SHA-256: `d03adaf0b9c1625aa62812c8881fc8ca5a0cb441254a3547abec3c8d4efa0d75`.

## Mode screen port

- Ported `MoreWaysScreen` and `ModeSetupScreen` from `phase2/b-android-modes`.
- Added `MoreWaysScreen` entry on Library home and real navigation in `SiftApp`.
- Extended `SiftRepository` and `NativeSiftRepository` with `createPlan(ModeRequest)` for Events, Location, Camera, Type, Extension, and Date all files.
- Rebuilt and verified: JVM tests pass, lint passes with warnings only, debug APK builds.
- New debug APK SHA-256: `6c32ed804173db5c0e86f642bda7fe6293b9c3b7e65aed08499bae713440eac0`.

## Not done

- No device install or workflow smoke on this integration branch yet.
- Busy days naming, duplicate review/clean, full trash restore/empty, One by one viewer, and their JNI operations are not ported yet. MoreWays One by one currently opens no screen.
- `phase2/b-android-ml` core semantic code is not merged or feature-gated on this branch.

## Duplicate and trash repository mapping

- Added SiftRepository methods for duplicate planning/review/clean and trash paging/preview/empty/restore plan.
- NativeSiftRepository maps `duplicate.*` and `trash.*` JNI results to UI models.
- Duplicate screens not wired into SiftApp yet; existing Trash screen still uses old read-only callback.
- Android verification rerun: JVM tests pass, lint passes with warnings only, debug APK builds. APK SHA-256: `e8c00cc33a539fd29f7439be2638551b2d01af7c3d6c593c6efb8f85b7d50648`.

## Duplicate and Trash screen wiring

- Wired DuplicateReviewScreen to NativeSiftRepository duplicate plan/review/clean methods.
- Wired TrashScreen to real page, restore plan, empty selected, and empty all operations.
- Added Duplicates entry in Library tools.
- Android verification rerun: JVM tests pass, lint passes with warnings only, debug APK builds. APK SHA-256: `f0dfeaad17cd56362e34da6263e98d226b37e5cff1451ff5caf199676308e221`.

## One by one UI and smoke

- Ported `OneByOneScreen` and `OneByOneViewerScreen`; wired More ways navigation and real repository actions.
- Run/move/skip/back/undo/finish map to One by one JNI session operations. Slot editing still returns explicit unsupported.
- Android tests, lint, debug APK build passed. APK SHA-256: `567f3ee5ce0889cf4ce202b9ca5934ab7868f4d4929ce5cf31c8d81908514dbf`.
- Android 14 device smoke: APK installed, MainActivity launched and became top resumed activity, process alive, no FATAL EXCEPTION in logcat.

## One by one slots and clean result

- Persisted One by one slot add/remove in library state and bridge; wired OneByOneScreen target editing.
- Wired DuplicateCleanResultScreen after clean apply.
- Android tests, lint, debug APK build passed. APK SHA-256: `940c3da143268f6d24b24a532917ba5879f55235342b5a806137f4675b38ab66`.
- Android 14 launch smoke passed; activity top-resumed, process alive, no fatal exception.

## Materialization apply and undo

- Added materialization plan apply/undo execution for Copy, Link, RemoveCopy, and RemoveLink.
- Added hash/inode verification, journal entries, revision updates, and crash reconcile rules.
- Updated plan schema and worklog.
- Verified: `cargo test --workspace`, `cargo test -p sift-media-core --features semantic --test materialize_plan` (4 passed), Android JVM tests, lint, debug APK build.

## Android model license and local import UI

- Ported MobileCLIP2 license metadata, consent store, license document dialog, Model Setup screen, About screen, and local folder importer.
- Added Kotlin SHA-256 and byte-size validation for local S2/S0 model folders; no network or model weights bundled.
- Wired Settings -> Smart groups and Settings -> About.
- Android tests, lint, debug APK build passed. APK SHA-256: `7c2ad345b6b7271cbcb85d092973df2ba7abdce64a623e21473f42f0922589ce`.
- Android 14 launch smoke passed; no fatal exception.

## Semantic JNI and Smart groups UI

- Added feature-gated `semantic.index` and `semantic.groups` FFI operations; default build returns explicit semantic-gate error.
- Added Smart groups screen with explicit Index local photos action and virtual group list.
- Wired Model ready -> Smart groups navigation.
- Verified default and `--features semantic` FFI checks; workspace tests pass; Android tests, lint, APK build pass. APK SHA-256: `44b0a7891b96917994d87c828393223bbe6f0dcde3fa73cb33b16da4b8f02a12`.
- Android 14 launch smoke passed; no fatal exception.

## Semantic arm64 FFI build

- Built with `SIFT_SEMANTIC=1` equivalent command (Rust stable 1.101, cargo-ndk, arm64-v8a, NDK 28.2.13676358, `--features semantic`).
- Output: `android/app/src/main/jniLibs/arm64-v8a/libsift_mobile_ffi.so` (49 MB) plus `libcrc_fast.so`.
- Debug APK built with semantic library: 73 MB.
- Default no-semantic build stays unchanged and returns explicit semantic-gate error from `semantic.*` operations.
- Build script now supports `SIFT_SEMANTIC=1`.
- Not yet run on device: model import, semantic indexing, Smart groups.

## Semantic device run (Android 14)

- Installed semantic debug APK with `libc++_shared.so`.
- Copied local MobileCLIP2-S2 files into app cache (no weights in APK or git).
- Instrumented SemanticDeviceTest passed: indexed 3/3 fixture images, 0 errors, 1 batch, model revision `5ee5cc157edb6159c20e8d72b14a1a59feea3310`.
- `semantic.groups` returned one virtual group with all three members.
- Evidence: `evidence/semantic-device/instrumentation.txt` and `sift-semantic.log`.

## Materialization UI

- Added `semantic.materialize` JNI operation behind semantic feature.
- Added Smart groups Copy/Link into library actions that create real materialization plans and open Plan review.
- Added repository `materializeGroup`.
- Android JVM tests, lint, debug APK build passed. APK SHA-256: `bf4a343c101c0924ee4f2c266dc81a5b0a4b80422759d7edaf616567a720321b`.
- Materialization UI not yet exercised on device.

## Full Android 14 bridge workflow smoke

- Instrumented `WorkflowDeviceTest` passed on Android 14 with semantic FFI and local S2 model.
- Verified in one run: library init/scan, date calendar plan/apply/undo, Events plan, exact duplicate scan/groups, clean plan/apply to Trash, Trash restore plan/apply, One by one slot/start/move/finish, local S2 model hash validation, semantic indexing 3/3 images, Smart groups creation, and materialization copy plan/apply (3 copies).
- Fixed One by one `finish` lock release: session now drops the library write lock so later operations can run.
- Evidence: `evidence/workflow-device/instrumentation.txt` and `sift-workflow.log`.
- Not covered: actual UI onboarding clicks, SAF folder picker for model import, and visual screen navigation.

## UI instrumentation smoke

- `UiSmokeTest` passed 2/2 on Android 14 with Compose test rule and screenshots.
- Covered: onboarding step 1, onboarding step 2, Library home, and Duplicates screen (opened from Library tools).
- Screenshots saved under `evidence/ui-smoke/` at 1080x2460.
- Not yet covered in UI smoke: full onboarding folder picker, date plan review/apply, Trash/One by one actions, Settings model import picker, Smart groups, materialization navigation.

## Extended UI smoke

- UiSmokeTest passed 2/2 on Android 14.
- Screens captured: onboarding steps 1-2, Library home, Duplicates, Plan review, Trash, More ways, One by one.
- Screens not yet driven: Settings model import picker, Smart groups, materialization UI.

## Settings and Smart groups UI smoke

- `UiSmokeTest#settingsAndMaterializationSmoke` passed on Android 14.
- Captured Settings, Model setup, Smart groups, and materialization plan screens.
- Verified Settings -> Smart groups -> Enable Smart groups -> Copy into library -> Plan review navigation.
- Model consent stored in app preferences; model files already staged in app cache.
- Remaining: SAF folder picker UI and full onboarding folder selection are not automated.

## 30-minute MobileCLIP2-S2 Android 14 soak

- `SoakDeviceTest` passed: `OK (1 test)`, 1803.5 seconds elapsed.
- Repeated 4-image S2 semantic indexing and Smart groups calls with cache reset each iteration.
- Final report: `evidence/semantic-soak/soak-report.json`; logs: `sift-soak.log`, `instrumentation.txt`.
- Zero failures across all iterations; peak memory recorded in report.

## Materialization UI apply

- Fixed materialization plan summary to count copies/links as work and enable Apply.
- Plan review now shows copy count and Apply button for materialization plans.
- Apply result includes copied/linked/removed counts.
- UiSmokeTest settingsAndMaterializationSmoke passed on Android 14, clicked Apply, and captured result screen.
- Screenshot: `evidence/ui-smoke/13-materialization-result.png`.
- Remaining UI gap: SAF folder picker paths for onboarding and model import are still not automated.

## SAF onboarding folder picker (Android 14)

- Cleared only app `sift` prefs, kept model cache, granted `MANAGE_EXTERNAL_STORAGE`.
- Drove real onboarding:
  1. Step 1 Get started
  2. Step 2 How apply works, Next
  3. Step 3 file access granted, Continue
  4. Step 4 Other folder
  5. DocumentsUI picker navigated to `/storage/emulated/0/Documents/ui-saf-library-20261231`
  6. Use this folder
  7. Step 4 showed selected `Library: /storage/emulated/0/Documents/ui-saf-library-20261231`
  8. Use this folder opened Library home with that path, 0 files, scanned state
- App prefs stored root `/storage/emulated/0/Documents/ui-saf-library-20261231`.
- Screenshot: `evidence/ui-smoke/14-saf-picker-library-home.png`.
- Not yet automated: model-import SAF picker while uninstalled/import action.

## SAF model-import picker (Android 14)

- Removed active model cache directory (kept backup during test), opened Settings -> Smart groups -> Import model.
- DocumentsUI picker chose `/storage/emulated/0/Documents/ui-saf-model-20261231` containing local S2 9-file folder.
- Granted folder access, waited for copy and SHA-256 validation; UI showed `Model ready.` and `Enable Smart groups`.
- Screenshot: `evidence/ui-smoke/15-model-import-ready.png`; UI dump: `evidence/ui-smoke/model-import-picker.xml`.
- No model weights in APK or git; no network permission.
