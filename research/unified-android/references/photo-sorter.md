# Photo Sorter Reference

Repository: [atanucsejgec/Photo-Sorter-Android](https://github.com/atanucsejgec/Photo-Sorter-Android)

Pinned reference commit: `0129bd439b25c3ce98b8ef4df23c6d991d7ebbf2` on `main`

Release tag: `v1.0.0` at `35daaf4772dd72f0223fbc3b171522925b97d9c9`, 2026-12-10

Difference: `0129bd4` is two README/documentation commits after the tag. `git diff v1.0.0..0129bd4` changes only `README.md`, `docs/download.svg`, and `docs/get-started.svg`. All `app/` and `core/` code is identical.

Local checkout: `~/source/Photo-Sorter-Android`

## Source collection

All facts in the research tree came from these files in the pinned checkout:

- `README.md`
- `LICENSE`
- `app/src/main/AndroidManifest.xml`
- `app/build.gradle.kts`
- `core/build.gradle.kts`
- `settings.gradle.kts`
- `gradle/libs.versions.toml`
- `gradle/wrapper/gradle-wrapper.properties`
- `app/src/main/kotlin/com/atanu/photosorter/MainActivity.kt`
- `app/src/main/kotlin/com/atanu/photosorter/App.kt`
- `app/src/main/kotlin/com/atanu/photosorter/job/Jobs.kt`
- `app/src/main/kotlin/com/atanu/photosorter/job/JobService.kt`
- `app/src/main/kotlin/com/atanu/photosorter/data/MediaReader.kt`
- `app/src/main/kotlin/com/atanu/photosorter/data/SettingsStore.kt`
- `app/src/main/kotlin/com/atanu/photosorter/ui/*.kt`
- `core/src/main/kotlin/com/atanu/photosorter/core/*.kt`
- `core/src/test/kotlin/com/atanu/photosorter/core/*.kt`

Release metadata, assets, and README caveats are from the tagged release page and the checkout README. The checkout is on `main` at `0129bd4`. The release tag `v1.0.0` is at `35daaf4`. Checkout code and release-tag code match.

## License and obligations

- Photo Sorter code: MIT. Copyright notice is in its `LICENSE`.
- Icons are Lucide, ISC. The license text is in `app/src/main/assets/lucide-LICENSE.txt`.
- City data is GeoNames, CC BY 4.0. Attribution is in the README.
- If code or assert files are copied into sift, keep the MIT notice, the ISC notice, and the GeoNames attribution. The sift root stays Apache-2.0.
- Do not copy the code in this research branch. Copy only after a license review in the implementation branch.
- The model used by sift is not part of Photo Sorter. MobileCLIP2 weights and ONNX derivatives are under the Apple Machine Learning Research Model License (research purposes only); see [mobileclip2-license.md](mobileclip2-license.md).

## Behavior reference

| Topic | Reference file |
|---|---|
| Plan and Move objects | `core/.../Plan.kt` |
| Smart day destination rule | `core/.../DateMode.kt` (`dateTarget`, `planDate`, `busyDays`) |
| File date rules | `core/.../Dates.kt` |
| Events | `core/.../Events.kt` |
| Type, Camera, Location | `core/.../PlanModes.kt` |
| Extension, Date all files | `core/.../FileModes.kt` |
| One by one | `core/.../Preview.kt`, `app/.../ui/PreviewScreen.kt` |
| Names and collisions | `core/.../Naming.kt` |
| Journal | `core/.../Journal.kt` |
| Move and execute | `core/.../Executor.kt` |
| Undo | `core/.../Undo.kt` |
| Android job and service | `app/.../job/Jobs.kt`, `JobService.kt` |
| Android UI | `app/.../ui/` |
| Theme | `app/.../ui/Theme.kt` |

## Exact user-facing facts

- Android 11 or newer.
- APK is `arm64-v8a`.
- The app has no INTERNET permission.
- The app requires All files access.
- Version 1.0.0 first release. README says date sort, type sort, and undo were tried on an emulator. The sorter has 71 automated core tests.
- One release asset APK plus a Google Drive link.
- 0 stars and low release downloads at the time of research. This is not a mature user base.
- App package: `com.atanu.photosorter`. The reference checkout was used only as a source.

## Use boundary in the target

Use Photo Sorter as:

- a behavior reference for smart days, events, location, camera, type, extension, all-file date, and One by one;
- a UI reference for plan summary, folder picker, progress service, and one-by-one viewing;
- an implementation starting point for Compose screens after license notices are added;
- a source of offline city data after attribution review.

Do not use it as:

- a second planner or writer beside the Rust core;
- a replacement for sift's hash-checked undo;
- the final theme or navigation structure;
- evidence that duplicates, compression, faces, or AI modes exist in 1.0.0;
- a reason to keep the portrait lock or Forget action.
