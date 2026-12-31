# Android UI Screen Spec

Status: UI shell implemented with fixture state on 2026-12-31. This is not a release. The Rust bridge, real apply, real undo, real trash, and model import remain gated.

## Compose and theme pin

The reference Compose BOM `2026.02.01` pins Material 3 `1.4.0`. Material 3 `1.4.0` has no Expressive APIs. The verified pin is:

| Item | Pin | Why |
|---|---|---|
| Compose BOM | `2026.12.00` | Pins Compose `1.13.1`, Material 3 `1.5.0`, adaptive `1.3.0`, navigation suite `1.5.0` |
| Android Gradle Plugin | `9.5.1` | Meets `minAndroidGradlePluginVersion=9.1.0` |
| Kotlin | `2.4.21` | Uses AGP 9 built-in Kotlin; do not apply `org.jetbrains.kotlin.android` |
| Gradle wrapper | `9.9.0` | Reference version |
| Material Kolor | `5.0.1` | Generates Material Expressive schemes with selectable palette styles |
| compileSdk | `37` with `compileSdkMinor = 1` | Compose `1.13.1` AAR metadata requires 37.1 or later |
| targetSdk | `36` | Current accepted target candidate |
| minSdk | `30` | Android 11 floor |
| JDK | `17` | Reference version |

API verification on 2026-12-31:

- `MaterialExpressiveTheme` is stable in Material 3 `1.5.0`. Its default is light only.
- Material Kolor `5.0.1` provides `DynamicMaterialExpressiveTheme` and `rememberDynamicMaterialThemeState` with `ColorSpec.SpecVersion.SPEC_2025` and Material palette styles.
- `MotionScheme.expressive()`, `expressiveLightColorScheme()`, `dynamicLightColorScheme()`, and `dynamicDarkColorScheme()` exist.
- Stable components used: `LargeFlexibleTopAppBar`, `MediumFlexibleTopAppBar`, `NavigationSuiteScaffold`, `NavigationSuiteItem`.
- `ModalBottomSheet` still requires `@ExperimentalMaterial3Api`. The opt-in stays inside the plan sheet.
- Expressive shape APIs used with per-file opt-in: `IconButtonDefaults.shapes()`, `ButtonDefaults.shapes()`, `FilterChipDefaults.shapes()`, `MenuDefaults.groupShapes()`, `MenuDefaults.leadingItemShape`.
- `LoadingIndicator` and `MaterialShapes` are not used.
- Material 3 `1.5.0` AAR metadata requires compileSdk 37 and AGP 9.1.0. Compose `1.13.1` AAR metadata requires compileSdk 37.1.

### Theme rules

- Use `DynamicMaterialExpressiveTheme` with `MotionScheme.expressive()`, `SPEC_2025`, and a palette style.
- Use the system wallpaper primary as the seed on Android 12 and later in System, Light, and Dark modes. Use the sift cyan seed on Android 11.
- Offer System, Light, and Dark theme modes plus the seven Material Kolor palette styles. Store both in the existing `sift` SharedPreferences: `theme_mode` and `palette_style`.
- Default to System and Fidelity. Reject unknown stored values and fall back to the defaults.
- Keep the sift cyan schemas as the Android 11 seed source.
- Wrap app content in a `Surface` with the theme background so dark mode covers full-screen flows.
- Update system bar icon appearance when the resolved theme changes.
- Test generated schemes for all palette styles across primary, surface, and secondary-container role pairs. Tests pass WCAG AA at 4.5:1 or better.
- Keep light and dark modes. Do not use error red for normal undo.

## Screen specs

### Onboarding

- Show four steps in order: what sift does, how apply works, file access, choose library.
- Step 1 shows a real plan card sample: `12 photos` and three folder cards. It has `Get started` and `Skip`.
- Step 2 shows review, apply, and undo. It states that a preview never moves files and that One by one moves on each tap.
- Step 3 explains read, move, no overwrite, Trash, and root-local records. It names the system permission. It does not request notification permission.
- Step 3 has `Open settings`, `Retry`, and a clear denied state. It continues when access is granted.
- Step 4 lists Camera, Pictures, Screenshots, Download, Phone storage, and Other folder. Phone storage shows the large-root warning. `Use this folder` stays disabled until a choice exists.
- Store only the completed onboarding version in app preferences. Do not bind library state to it.
- Do not import old state or run records. Do not promise migration.

### Library home

- Use a large flexible top app bar with library name, short path, file count, and scan state. Keep the library name on one line with ellipsis and allow up to three metadata lines.
- Show a status card for missing root, revoked access, busy lock, or newer state. A busy lock says `sift CLI is using this library. Wait for it to finish.`
- The primary card is `Sort by date`. Presets are large single-choice rows: Week of month, Month, and Busy days. Each row shows its meaning. The selected preset shows its destination example.
- Primary action is `Review plan`. A secondary link opens plan settings.
- `More ways to sort` opens a second-level screen grouped as By time, By place or device, By file.
- `Library tools` is a home section, not a bottom tab. It contains Duplicates, Smart groups, Trash, and More tools.
- The Trash row shows item count and size. Settings may repeat a Trash shortcut and count.
- Smart groups shows `Model not installed` until the user imports local model files. It never offers a download action.

### Plan review and edit

- Use one plan component for sort and undo plans where the meaning matches.
- Header: title, move summary, library name, and created time.
- Stale plan: show `Files changed since this plan. Refresh the plan.` Replace Apply with `Refresh plan`. Do not show an Apply action.
- Warnings appear before folders. Show non-zero counts for move, already there, skipped, excluded, and blocked.
- Group rows show label, destination, count, and size. Attention uses text, not color alone.
- Compact width opens group detail in a modal bottom sheet. Expanded width shows group list and detail side by side.
- Edit mode supports exclude, include, rename group, and skip group on the date plan. Merge, split, and day-name controls belong to the Events and Busy days slices and wait for bridge support.
- Each edit shows the new move count before the user confirms it.
- Rename edits a folder label only. It never accepts a typed path. A collision shows `A folder named "<name>" already exists. Choose another name.` and does not rename or move files.
- A successful edit shows `Plan updated` and the new count.
- Bottom bar shows full-width `Apply <n> moves`, then `Edit plan` and `Show all moves`. Zero moves shows `Nothing to move` and disables Apply.
- `Show all moves` opens a lazy, paged list. Do not build one huge column.

### History

- Bottom tab `History` lists operations from all surfaces for the current library.
- Filters: All, Needs attention, Undone.
- Cards show type, count, time, status, library, and Trash note when present. Status uses text in addition to color.
- Remove Forget. The overflow action is Archive. Archive hides the row only and does not delete records or block undo.
- Cards offer `Undo this...` for done or stopped operations. It opens an undo plan. It never applies immediately.
- Detail shows status, plan type, item rows, plain-word errors, `Review undo` or `Redo`, and a collapsible log area.
- An undone operation opens a new review plan for Redo.

### Undo

- Use the reverse plan screen. Title and summary state the restore count.
- Apply stays disabled until every conflict chooses `Keep in place` or `Put back with a new name`.
- New-name choice shows the proposed name before apply.
- A newer dependent operation shows `Undo a newer sort first.` and `Go to newer sort`. Do not offer a force action.
- After apply, show the result and `Done`. A partial result must name the remaining items; do not say complete.
- The fixture shell records no operation and changes no file.

### Library tools Trash

- Primary entry is the Library tools row. Trash is not in bottom navigation.
- List items with thumbnail placeholder, original path, size, and date. Tap a row or checkbox to select it.
- Selected actions are `Restore <n> item(s)` and `Empty trash`.
- Restore opens an undo plan. Restore is journaled as its own operation.
- Empty trash shows a confirmation with the exact file count and byte count. Copy: `This removes <n> files (<bytes> bytes) from Trash. This cannot be undone.`
- `Empty all` is only in the overflow menu. It uses the same confirmation with all item counts and bytes.
- Settings may show a Trash shortcut and count only.

### One by one

- Entry is More ways to sort, then By time. Never label this mode Preview.
- The screen states that each tap moves one file now and that there is no whole-folder plan.
- `Include sorted files` defaults off. The copy says it adds files already sorted into sift folders and keeps protected folders excluded.
- Show the queue count from the repository. The UI does not scan, sort, or build the queue.
- List target slots from the repository. Refuse protected targets. Limit 1.0 to 10 slots.
- The viewer, when the bridge lands, uses `Move here`, `Skip`, `Previous`, `Undo last`, `Done`, and `Not needed`.

### Adaptive layout

- Compact width uses `ShortNavigationBarCompact`.
- Medium and expanded widths use `WideNavigationRailCollapsed` based on width, not height.
- Expanded plan review uses two panes.
- Keep the Apply bar visible. Do not make a bottom sheet the only Apply action.
- Support portrait, landscape, and keyboards. Do not lock orientation.
- Use edge-to-edge layout and system bar insets.

### Accessibility

- Every icon button has a content description. Decorative icons use `null`.
- Touch targets are at least 48 dp. The Apply action checks this in a Compose test.
- Group rows expose a phrase content description with label and count.
- Text scale 200 percent must not clip Apply, Undo, or Back. A Compose test and a rendered review cover the Apply bar.
- State and status use words, not color alone.
- Large lists use lazy lists and repository pages. Do not compose 100,000 rows.
- Manual TalkBack and five-user usability test (`UX-15`) remain release evidence. They are not passed by JVM tests.

## Fixture boundary

- `SiftRepository` is the UI boundary. Method names mirror the bridge operations in `12-android-bridge.md`.
- `FixtureSiftRepository` keeps state in memory only. It does not scan, parse dates, plan destinations, resolve collisions, touch media, or change library state.
- Plan edit counts are fixture responses. The UI reads counts from the repository result.
- Apply reports `No files changed. Apply waits for the Rust core.`
- Trash empty, undo apply, and restore are simulated in memory.
- The manifest has no `INTERNET` permission and no downloader. A policy test checks this.
- The manifest keeps the approved permission set, no orientation lock, and `allowBackup="false"`.

## Verification record

Dated 2026-12-31. Toolchain ran outside the repo with JDK 17, Android SDK 37.1, and Gradle 9.9.0.

Commands:

```text
./gradlew :app:assembleDebug :app:testDebugUnitTest
./gradlew :app:lintDebug
```

Results:

- Debug APK built: `android/app/build/outputs/apk/debug/app-debug.apk`, 34 MB.
- APK permission dump has the five approved permissions and no `INTERNET` permission.
- JVM Compose and unit tests: 41 tests, 0 failures, 0 errors, 0 skipped.
- Lint: 0 errors, 11 warnings. Expected warnings: `MANAGE_EXTERNAL_STORAGE` policy, target 36, newer dependency versions, `allowBackup` deprecation, missing app icon, KTX suggestions. None block this shell.
- Test classes cover onboarding, Library home, plan review and edit, History, undo conflicts and blockers, Trash confirmation, One by one opt-in, adaptive navigation, accessibility, manifest policy, and generated theme contrast and preferences.
- Robolectric tests run on API 35. Real-device tests remain part of `G-DEVICE`.

Screen review screenshots rendered from Robolectric native graphics on 2026-12-31 into `android/app/build/screen-review/`:

- Onboarding pages 1, 3, and 4 (compact light)
- Library home (compact light and dark)
- Plan review (compact light, compact light at 200 percent text, expanded light)
- History, Undo plan, Trash, and One by one options (compact light)

Review findings fixed in the shell:

- Selected preset radio button used primary on primary. It now uses `onPrimary`.
- Rename opened a text dialog over a modal sheet. It is now an inline label field in group detail. This also removes the modal idle failure.

Review result: no clipped Apply label at 200 percent, no overlapping text, no color-only status, and no Trash entry in bottom navigation.

## Not passed

- `G-FFI` passed on Android 14 arm64 on 2026-12-31. `G-STORAGE`, `G-DEVICE`, and remaining gates in `15-open-questions.md` remain unpassed.
- `G-STORAGE` Android 14 lease lock and real Termux peer passed; physical Android 11 remains open under D-25.
- The shell does not prove real file safety. Rust core apply, undo, trash, scanning, and paging must replace fixtures.
- TalkBack device testing and the `UX-15` usability study remain open.
- Dynamic color behavior on a real Android 12+ device remains open.
