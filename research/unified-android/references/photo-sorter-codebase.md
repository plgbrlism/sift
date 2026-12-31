# Photo Sorter for Android Codebase Analysis

Baseline: reference checkout commit `0129bd439b25c3ce98b8ef4df23c6d991d7ebbf2` on `main`, 2026-12-10. Code matches release tag `v1.0.0` at `35daaf4772dd72f0223fbc3b171522925b97d9c9`; only README and docs images differ.

Local reference checkout: `~/source/Photo-Sorter-Android`.

## Repository

```text
Photo-Sorter-Android/
  settings.gradle.kts        includes :core and :app
  app/                       Android app, Compose UI, Jobs, service, readers
  core/                      Plain Kotlin/JVM sorting rules, no Android imports
  docs/                      README images and screenshots
  gradle/                    wrapper and version catalog
  LICENSE                    MIT
```

Build versions:

- Gradle 9.9.0
- AGP 9.5.1
- Kotlin 2.4.21
- Compose BOM 2026.02.01
- activity-compose 1.13.0
- lifecycle 2.9.4
- navigation-compose 2.9.5
- kotlinx serialization 1.9.0
- coroutines 1.10.2
- exifinterface 1.3.7
- JUnit 4.13.2
- compileSdk 36, targetSdk 36, minSdk 30
- applicationId `com.atanu.photosorter`
- versionCode 2, versionName 1.0.0
- ABI filter `arm64-v8a`
- JVM 17

## Android manifest and permissions

`app/src/main/AndroidManifest.xml`:

- `MANAGE_EXTERNAL_STORAGE`
- `FOREGROUND_SERVICE`
- `FOREGROUND_SERVICE_SPECIAL_USE`
- `POST_NOTIFICATIONS`
- `WAKE_LOCK`
- No `INTERNET`.
- Activity is portrait-locked in the manifest.
- Foreground service type `specialUse` with a subtype property.
- `allowBackup="false"`.
- App theme `Theme.PhotoSorter`.

## Core module

All sorting rules are plain Kotlin in `core/src/main/kotlin/com/atanu/photosorter/core/`. There are 71 tests in six test files.

| File | Role |
|---|---|
| `Plan.kt` | `Move(src, dst)` and in-memory `Plan(mode, moves, summary, unchanged)`. No digest or stored plan. |
| `Scanner.kt` | `scan` for media; `scanAllFiles` for all files. Skips hidden names, symlinks, and `SKIP_DIRS`. At a volume top skips `Android`. All-file scan also skips clutter and partial download suffix names. |
| `Media.kt` | Media kinds by extension: photos jpg, jpeg, png, heic, heif, webp; videos mp4, mov, 3gp, mkv. |
| `Dates.kt` | `DateReader`, `findDate`, `findDateTime`, `dateFromFilename`, and `mvhdCreation`. Metadata range 1990 to tomorrow; file-name range 2000 to today. File-name regex accepts 13-digit milliseconds or a `YYYY[-_.]?MM[-_.]?DD` date with optional `HHMMSS`. No file modification time for normal media dates. |
| `DateMode.kt` | Smart day rules. Month folder `YYYY/MM-Month`; undated `No Date`; day folder when 3 or more photos and videos share a date; existing day folder takes its date; busy day names at 11 or more photos; `DD-MM-YYYY <name>` naming. |
| `Events.kt` | Gap grouping with default 6 hours and 10 files. `mergeEvents`, `splitEvent` (largest gap, earliest tie), `defaultEventNames`, `planEvents`. Skipped events and left-out files stay. |
| `PlanModes.kt` | Type/source, camera, and location rules. Type order: WhatsApp, Screenshots, Videos, Camera Photos, Other. GPS place lookup and folder names. |
| `FileModes.kt` | Extension and Date (all files). Extension 1 to 10 ASCII characters, upper-cased. All-file date uses media capture date first, then created or modified time. Source `CREATED` falls back to modified and counts fallback. |
| `Preview.kt` | One-by-one session, `FileKind` viewer selection, natural path ordering, skip folders, external target rules, `PreviewSession`. Moves one file at once. |
| `Metadata.kt` | `PhotoInfoReader` for EXIF camera/GPS; video camera and location tags; camera folder naming; GPS validation. |
| `Mp4Meta.kt` | MP4/MOV box parser for camera and GPS text tags, bounded to 4 MiB of metadata payloads. |
| `Geo.kt` | Offline `Cities` from bundled gzipped GeoNames city list; degree-cell lookup and 200 km limit. |
| `Naming.kt` | Folder-name cleaning, Unicode NFC case folding, reserved names, `TargetAllocator`, case-insensitive collision suffixes. |
| `Journal.kt` | `RunJournal` writes one `.jsonl` log and one `.json` metadata file per run. Each line is flushed and `fd.sync()`ed. Move intent and done are separate rows; mkdir/rmdir/made rows exist. Run list reads metadata. |
| `Executor.kt` | `execute` plan, `moveFile` (no overwrite; atomic rename or cross-volume copy verify delete), `makeParents`, empty folder cleanup, journal finish. |
| `Undo.kt` | `undoRun` reads disk, refuses newer blockers, restores moves in reverse, removes created files only by size, removes or restores created/removed folders. Uses existence, not content hash, for moved files. `blockingRuns` detects newer runs that moved placed paths. `forgetRun` deletes records. |

### Date mode exact behavior

- `dateTarget(date, dayCount)` returns `YYYY/MM-Month`; for 3 or more files returns `YYYY/MM-Month/DD-MM-YYYY`; `null` returns `No Date`.
- `existingDayFolder(root, date)` finds an existing `DD-MM-YYYY` or `DD-MM-YYYY *` folder under the matching month folder, case-insensitively, and picks the first sorted name.
- `inDayFolderOf` treats a file already in a matching day folder of its own date as in place, even if the file name differs.
- `planDate` accepts name overrides for dates. A name is ignored when an existing day folder exists.
- `busyDays` lists days with at least 11 photos (videos not counted) and no existing day folder. Each busy day carries all files, photos and videos.
- Naming: `fitName` max 100 characters and 200 UTF-8 bytes, safe characters, no trailing spaces/dots, no combining mark cut, hidden folders prefixed `_`, Windows reserved stems prefixed `_`.
- Case-insensitive and Unicode NFC comparisons through `fold`.

### Events exact behavior

- `groupEvents` orders by time then path. A gap of more than `gapHours` starts a new run. A run needs `minFiles` files to become an event. Other files are `leftOut`.
- Split cuts at the largest gap. Equal gaps pick the first.
- Default names `Event DD-MM-YYYY`; duplicates get ` (2)`.
- Event folder name sanitized with `fitName`; same final name means shared folder.
- Event mode destinations are flat in the root folder, not under a reserved tree.

### One-by-one exact behavior

- `previewFiles` lists files from `scanAllFiles`, excludes `Not needed` and configured slot folders inside the root, orders naturally.
- `PreviewSession` starts a run journal on first move.
- Target may be inside the root or an existing folder outside the root. Outside folders are never created.
- App folders are refused. A file is never overwritten.
- `putBack` reverses the last live move using an allocator.
- On finish, empty folders created by the session are removed and journaled.

### Journal, executor, undo differences from sift

| Area | Photo Sorter | sift |
|---|---|---|
| State location | `.PhotoSorter/runs` or core `.photosort` name on shared storage | OS state dir; `journal.jsonl` mirror from SQLite |
| Paths | Relative to root for moves; absolute root in metadata; outside targets absolute | Absolute strings |
| Content check | SHA-256 for cross-volume copy; undo checks presence and size for created files | BLAKE3 hash on move and undo; deleted files restore uses trash metadata |
| Intent | Intent line written and synced before move | Intent DB row, journal line; reconcile handles unfinished |
| Done markers | Done row after move | Status and path updates after sync |
| Undo scope | One run; newer runs block older | All history or one op; chained moves newest-first |
| History delete | `Forget` removes run record | No delete |
| Tampered file after sort | Undo still moves the destination back if present | Undo refuses by hash |
| Conflict on restore | Restores under `name (1).ext` | Refuses; `dates` plan conflicts block |
| Atomicity | One job per app; no cross-process lock | State-dir advisory lock |
| Reconcile | No startup reconcile; undo trusts disk | Reconcile intents and SQLite journal |

## App module

| File | Role |
|---|---|
| `App.kt` | Creates `SettingsStore`, `Jobs`, and `MediaReader`; runs directory is `Environment.getExternalStorageDirectory()/.PhotoSorter/runs`. |
| `MainActivity.kt` | Permission gate, job state switch, bottom navigation (Home, History, Settings), folder picker, permission-request flow, global job state. Keeps one job at a time. |
| `job/Jobs.kt` | `JobState` sealed interface: Idle, Working, BusyDays, Summary, Events, Preview, Done, Problem. Starts jobs on `Dispatchers.IO`. Mode labels include dormant names not in Home. |
| `job/JobService.kt` | Foreground service and partial wake lock. Notification shows progress and Cancel. Stops on non-working state when job is idle. |
| `data/MediaReader.kt` | AndroidX ExifInterface for EXIF dates, camera, GPS; video creation time uses `mvhdCreation` converted to system zone; `BitmapFactory` bounds for readability. |
| `data/SettingsStore.kt` | JSON settings in app-private files: last folder, include subfolders, event gap/min files, preview slots. |
| `data/Gallery.kt` | Media store refresh for affected paths. |
| `ui/HomeScreen.kt` | Eight equal mode tiles in a 2-column grid, folder chooser, include-subfolders switch, file count. |
| `ui/PermissionScreen.kt` | All-files permission explanation and settings button. No onboarding before it. |
| `ui/FolderPicker.kt` | Shortcut chips, path, subfolder list, cancel/use. |
| `ui/RunScreens.kt` | `Ask`, `Panel`, `ProgressScreen`, `SummaryScreen` (Go button, show moves toggle), `DoneScreen` (Undo, Open folder, Home), `openFolder`. |
| `ui/PreviewScreen.kt` | One-by-one viewer, target row, undo last, skip, previous, folder picker for slots. |
| `ui/BusyDaysScreen.kt` | Names busy days before the summary. |
| `ui/EventsScreen.kt` | Event review with names, merge, split, skip. |
| `ui/HistoryScreen.kt` | List of runs, undo dialog, forget dialog. |
| `ui/SettingsScreen.kt` | Event gap and minimum steppers, undo records path, privacy text, about text. |
| `ui/Theme.kt` | Fixed dark GitHub palette, `darkColorScheme`, `MaterialTheme` only. 12 dp panels and 1 dp borders, default Material typography/motion. |
| `app/build.gradle.kts` | Compose, Material 3, icons core, activity, lifecycle, navigation, serialization, coroutines. Optional release signing through `-PsigningFile`. |
| `core/build.gradle.kts` | Kotlin JVM plus serialization; no Android. |

### UI facts to keep or change

- The app is Material 3 in dependencies and calls, but not Material 3 Expressive in visual system. `Theme.kt` sets a fixed dark colour scheme and no custom type, shape, or motion scheme.
- `MainActivity` hides the bottom bar during a job flow and shows only the job screen.
- `HomeScreen` uses `TILES` with eight entries. `Date` hint says “Year / month”, but Date uses smart days.
- `Extension` hint includes `APK, EXE, PDF…`.
- `SummaryScreen` primary button says `Go`. No edit action exists.
- `HistoryScreen` has `Forget` that deletes the run record.
- `PreviewScreen` moves on each folder tap, with a separate icon/term from the plan preview.
- The app asks for `POST_NOTIFICATIONS` after storage access on Android 13+ without a contextual explanation.
- No onboarding state exists.
- The manifest locks the activity to portrait.
- `MediaReader` uses system default zone for video creation time. sift uses UTC date. This is a real difference for video dates.
- App settings live in app-private files and are lost on uninstall. Undo runs live on shared storage and survive.
- Existing Photo Sorter output goes directly to the chosen root. The target managed tree is different.

## Dormant and non-present features

`Jobs.kt` defines mode labels for:

- `duplicates`
- `repeated`
- `bad`
- `compress`
- `strip`
- `face`
- `pick_faces`
- `no_people`

A search of `app/src/main/kotlin` and `core/src/main/kotlin` finds only these labels for those modes. There is no screen, planner, or executor for them in this checkout. Do not treat them as shipped features or as parity requirements. Duplicate cleanup in the target comes from sift's engine, not from these labels.

The README advertises eight modes, matching `TILES`.

## Bug and risk observations

- `capability` of apply: `Summary` does not seal a plan. A file added or changed after scan is handled at apply only by source existence and target allocator. There is no content hash check for normal moves.
- The summary does not include every move. The user must press `Show all moves`, but even that list is not tied to a digest.
- `Forget` permanently removes undo metadata with one confirmation.
- Undo trusts disk presence, not content. A user-edited destination can be moved back.
- Undo of an older run is blocked by any newer run that touched its placed paths. The UI tells the user to undo the newer run, but the path is just an ID in the error text.
- `PreviewScreen` first move creates a run; if the session ends with no moves, no run exists. Good.
- `Undo` restores files under new names on conflict. This is helpful but can surprise a user who expects every original name.
- `moveFile` checks destination existence, then renames. The code comment relies on one writer. sift must keep its stronger no-replace rule and lock.
- Run metadata records only `moved = max(done, made)` in `finish`; it is a count, not a full item list. Journal rows have the detail.
- `SettingsStore` ignores save errors. If settings fail to save, the UI can show a stale value after restart. Target library changes must fail loudly.
- Run records have no library ID. Moving a library to a new path breaks the old run's root. Target state uses library-relative paths and a library ID.
- The source tree includes a `core` test suite, but no Android instrumentation tests and no CI workflow for Android. The README states emulator-only testing. Add real device tests before claiming mature support.

## What to reuse

Reuse concepts and behavior, not the planner:

- Onboarding flow implementation and Compose screens as a UI baseline.
- Foreground `JobService` + wake lock pattern.
- Folder picker structure and shortcut list.
- One-by-one viewer interactions, safe target rules, and immediate-move journaling.
- Busy day naming UI and event merge/split UI.
- All-file scan exclusion list.
- Folder-name cleaning rules and case-insensitive collision handling.
- Offline city list and location lookup data.
- Run journal JSONL fsync pattern for portable journal files.
- `MediaReader` platform decode knowledge, but not its date policy.

Do not reuse:

- Its Kotlin planner as a second source of truth.
- Its undo without hash checks.
- Its unscoped root-level output layout.
- Its `Forget` action.
- Its fixed dark theme as final design.
- Its portrait lock.
- Any dormant mode label as a requirement.
