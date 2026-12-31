# Android UX

Status: Draft. Copy and layout details are **Proposed**.

## Goal

A first-time user must understand four things without reading documentation:

1. Which library is open.
2. What will move.
3. That nothing moves before Apply.
4. How to undo the last operation.

The Android app must not look like a settings panel with eight equal options. It must guide the main date-sorting job and show other modes in a clear second level.

## What the Photo Sorter UI does well

- It shows a plan before most sorts.
- It has persistent History and Undo.
- It uses one simple folder picker.
- The safety copy is direct: “Nothing is deleted. Undo is always there.”
- A foreground service lets long sorts continue with the screen off.

Keep these behaviors.

## What to change

The 1.0.0 UI has these issues in the reference checkout:

| Source | Current behavior | Target behavior |
|---|---|---|
| `HomeScreen.kt` | Eight equal mode tiles in a 2-column grid | One primary date flow and a secondary “More ways to sort” entry |
| `HomeScreen.kt` | Date hint says “Year / month” but Date uses smart day folders | Label **Busy days** and show the rule in its hint |
| `TILES` | `Extension` hint includes APK and EXE. This is a desktop example | Use file examples a phone user sees: PDF, ZIP, DOC |
| `MainActivity.kt` | `Preview` mode moves on tap while other modes show a plan | Rename to **One by one**. Explain that it moves at once |
| `RunScreens.kt` | Primary action says **Go** | Use **Apply 214 moves** |
| `RunScreens.kt` | Summary is read-only except Show all moves | Add **Edit plan** for exclude, rename, merge, and skip |
| `HistoryScreen.kt` | Undo asks a yes/no dialog | Open an undo plan that shows restores and conflicts |
| `HistoryScreen.kt` | `Forget` deletes an undo record | Remove destructive forget. Use Archive for hidden history only |
| `Theme.kt` | Material 3 colour scheme only. Fixed GitHub-dark palette | Material 3 Expressive colour, type, shape, and motion |
| `AndroidManifest.xml` | Portrait orientation lock | Support portrait, landscape, and large screens |
| `MainActivity.kt` | Permission screen appears with no product context | Onboarding before the permission request |
| `PermissionScreen.kt` | Explains access but not why this app can be trusted with files | Explain read, move, never delete, and local-only behavior |
| `SettingsScreen.kt` | Settings is a text list | Group settings by Library, Sorting, Storage, Semantic, and About |
| `PreviewScreen.kt` | Tapping a target moves at once | Keep that behavior, but label it clearly and make Undo last obvious |

The Photo Sorter app uses Compose Material 3 components, but mostly as plain Text, Surface, Button, and TextField. It has no Material 3 Expressive motion or dynamic colour. That is the main visual gap.

## Design principles

- **One primary action per screen.**
- Show what will change before changing it.
- Use a verb and a count for the primary action.
- Put the safe choice next to the risky choice. Do not hide Undo.
- Keep advanced modes behind one clear door.
- Use the real plan component in onboarding. Do not use abstract decoration.
- Use plain words. Do not show `digest`, `journal`, `manifest`, `bucket`, `probe`, or `revision` in primary UI.
- Colour supports text. Colour alone never carries state.
- Motion explains a state change. It does not delay the user.

## Information architecture

```text
First run
  Welcome
  How sift works
  File access
  Choose library
  Library home

Main tabs
  Library
    Current library
    Date presets and Review plan
    More ways to sort
    Smart groups
    Duplicate cleanup
  History
    Operation list
    Operation detail
    Review undo / Redo
  Settings
    Libraries
    Sorting defaults
    Storage
    Visual model
    About, licenses, diagnostics

Full-screen flows
  Plan review and edit
  Applying
  Result
  One by one
  Events setup
  Busy day names
  Semantic setup and indexing
  Trash (primary entry: Library tools)
```

The bottom navigation has three items: **Library**, **History**, and **Settings**. On medium and expanded windows, use a navigation rail and a two-pane layout where it helps.

## First-run onboarding

The onboarding runs once per app install. Store only the completed version in app preferences. The library state does not depend on it.

### Page 1: What sift does

**Title:** Sort your photos into dated folders.

**Body:** See every move before it happens. Undo any sort.

Use a small sample plan made with the real plan card components. It shows `12 photos` and three folder cards. Do not use a large decorative hero that tells nothing about safety.

**Primary action:** Get started
**Secondary action:** Skip

Skipping is allowed. The main flow remains available. Do not make the user learn every mode here.

### Page 2: How apply works

Show three steps:

1. **Review the plan.** Check folder names and move counts.
2. **Apply the plan.** sift moves the files and writes a record.
3. **Undo if needed.** The History tab can reverse the sort.

**Body:** A preview never moves files. One by one is different: each tap moves one file.

**Primary action:** Next
**Secondary action:** Back

### Page 3: File access

**Title:** sift needs access to move your files.

**Body:**

- sift reads photo metadata and file names to make the plan.
- sift moves files only when you tap Apply.
- sift does not overwrite files. Sorting does not delete files.
- Duplicate cleanup moves copies to Trash. Empty Trash removes them only when you confirm.
- sift keeps sorting and undo records in the library folder.

Show the permission purpose in plain words. The system calls this “Allow access to manage all files”. State that name before the user leaves the app.

**Primary action:** Open settings
**After return:** Continue when access is granted. Show retry and an explanation when access is denied.

Do not request notification permission here. Request it when the user starts the first long job. Explain that the notification keeps the job visible.

### Page 4: Choose a library

**Title:** Choose a library folder.

**Body:** sift puts sorted folders in `Sift/` inside this folder. Plan and undo records stay with the library. You can open the same library with the sift CLI.

Show folder shortcuts:

- Camera
- Pictures
- Screenshots
- Download
- Phone storage
- Other folder

If the user selects a whole volume root, show a warning: `This library contains many files and system folders. A smaller folder is faster.` Do not block it.

**Primary action:** Use this folder
**After selection:** Open Library home.

A new library starts with a short readiness check. It scans only when the user selects a sort action or opens the library list, not during every recomposition.

### First-run completion

The app lands on Library home. Show one prepared primary path:

**Title:** Ready to sort by date
**Primary action:** Review date plan
**Preset default:** Week of month

Do not open the plan automatically. The user must choose a preset and tap Review.

## Library home

### Header

- Large top app bar with the library name.
- A library switcher icon if more than one library exists.
- Under the title: relative or short path, file count, and last scan state.
- A status card for a missing root, revoked permission, newer state version, or busy lock.

### Primary card

**Heading:** Sort by date

Three selectable presets:

| Preset | One-line meaning | Default |
|---|---|---|
| **Week of month** | Small folders for the first, second, and later weeks of each month. | Yes |
| **Month** | One folder for each month. | No |
| **Busy days** | Days with 3 or more files get their own folder. Busy days can get a name. | No |

Use a single-choice button group or large selectable cards. Each preset must show the destination pattern in plain words, for example: `Sift/Dates/2026-12/week-2`.

Use a native Material 3 expressive selector. Do not make three small chips that cannot fit large text.

**Primary action:** Review plan
**Secondary link:** Plan settings for year, preserve layout, and date, all files.

### More ways to sort

Open a second-level screen or a bottom sheet, grouped by purpose:

- **By time:** One by one, Events, Date, all files
- **By place or device:** Location, Camera
- **By file:** Type / source, Extension

Each row has a name, a one-sentence result, and a risk level where needed. For example, Extension shows: `Moves every file into extension folders. Review the plan first.`

One by one excludes files in managed sort trees by default. Put **Include sorted files** in its options and explain that it adds files already sorted into sift folders. The user must turn it on explicitly.

Do not show Photo Sorter's dormant Compress, Remove info, Bad photos, Face, or No people entries. They are not in scope.

### Secondary library tools

At the bottom of Library home, use smaller sections:

- **Duplicates:** Review duplicate copies. Shows a count only after a plan.
- **Smart groups:** MobileCLIP2-S2 visual groups and tags. Shows `Model not installed`, `Model ready`, or `Licensing notice required`. Shows S0 only when the user selects it explicitly.
- **Trash:** Primary Trash entry. This is under Library tools, not bottom navigation. Shows the item count and size.
- **More tools:** Audit export, diagnostics.

Dates remain the first and strongest action.

## Plan review

This is the central screen. Use one component for sort plans and undo plans where the meaning is the same.

### Header

- Title: `Review plan`
- Subtitle: `214 files will move into 32 folders.`
- Small text: `Library: Phone photos`
- Time: `Created just now` or `Created 10 minutes ago`

If the plan is stale, replace the primary action with:

**Banner:** Files changed since this plan. Refresh the plan.
**Action:** Refresh plan
**No Apply button.**

### Summary and warnings

Show the count of moves, already in place, skipped, excluded, and blocked. Show only non-zero counters to reduce noise.

Put warnings before the folder list:

- `3 files have no date and will go to Undated.`
- `2 files are already in the plan at their current path.`
- `This plan is for a different time zone.`

Do not show a warning in a collapsed drawer.

### Folder preview

Use a grouped list or tree:

- Folder label: `December 2026 · Week 2`
- Destination path: shorter tail with `Sift/Dates/...` in a details line
- Count: `14 files · 62 MB`
- A horizontal row of up to 4 thumbnails
- Status markers for blocked or already-in-place items

Tapping a folder opens a detail sheet with its item list. The sheet has a search field and filters: **All**, **Needs attention**, **Undated**, **Skipped**.

Each item row shows:

- Thumbnail or file icon
- File name
- Current folder → new folder
- Capture date and source, for example `9 Dec 2026 · EXIF`
- Exclude toggle in edit mode

### Plan edit

**Edit plan** enters a clear edit mode. The available actions match the Rust plan API:

- **Exclude item** or **Include item**. The item stays in place.
- **Rename group**. The target folder name changes.
- **Merge groups**. Select two groups, choose the target name.
- **Skip group**. The files in the group stay in place.
- **Event split**. Split an event at its largest gap.
- **Day name**. Set or clear a Busy days name.

Rules:

- **UX-01:** The UI must not allow direct typing of an absolute path.
- **UX-02:** Each edit shows the new move count before it applies to the plan.
- **UX-03:** An edit that creates a collision opens a conflict message. It must not silently rename items.
- **UX-04:** After an edit, show `Plan updated` and a new move count. Keep the same base library revision.
- **UX-05:** The user can undo an unsaved edit before leaving the editor. Leaving with changes asks: `Keep edits with a new plan?` or `Discard edits?`

### Sticky actions

At the bottom:

- Secondary: **Edit plan** or **Back**
- Primary: **Apply 214 moves**
- Text link: **Show all moves** (opened as a paged list, not a giant column)

If there are zero moves, primary action is disabled and the copy says `Nothing to move`.

### Busy day naming

Busy days has one setup step before plan review:

**Title:** Name busy days

**Body:** These days have 11 or more photos. A name is optional.

Each row shows the date, photo count, a day-folder preview, and a text field. Use a sample placeholder such as `Office party`.

Actions: **Skip names**, **Next: review plan**.

Do not ask for names on every date. Only list days that meet the busy-day rule.

## Applying

- **Title:** Moving 214 files
- **Progress:** Determinate count, current folder, and a real progress bar. Use an expressive Material progress indicator when total is unknown.
- **Text:** You can leave the app or turn off the screen. The job continues.
- **Action:** **Stop after this file**
- **Do not** show a fake percentage when the total is unknown.
- Block Back navigation that would discard the view, but do not block the user from going to the launcher.
- The notification shows the same title, count, and Stop action.

For scans and planning, the same screen uses the text `Checking 12,480 files` and a **Stop** action. On stop, return to Library home. No files moved.

### Stop result

Show a result screen, not a toast:

**Title:** Stopped after 82 of 214 files

**Body:** 82 files moved. The rest did not move. You can undo the 82 moves.

Actions: **Undo 82 moves**, **View details**, **Done**.

## Result

### Success

**Title:** Moved 214 files into 32 folders.

Show a short breakdown by folder type, for example `18 week folders` or `4 event folders`. Show only real counts from the result.

Primary: **Open folders**
Secondary: **Undo this sort**
Text: **View history**

If the platform folder opener is not available, primary is **Done**. Undo stays visible.

### Partial or error

**Title:** Moved 82 of 214 files.

Show the failed count and a short list of reasons. Use a **These files need attention** card that opens the operation detail. Never say `Done` when the operation is partial.

Primary: **Review errors**
Secondary: **Undo 82 moves**
Text: **Done**

### Undo result

**Title:** Undid this sort. 214 files went back.

If some files fail, say `Undid 204 files. 10 files need attention.` Show those items in the undo plan or operation detail. Do not say complete when partial.

## History

History is the durable trust surface. It uses the shared operation records from all surfaces.

### List

Each operation card shows:

- Operation type: `Date sort`, `Clean duplicates`, `Events`, `Undo`, `Redo`, `Trash empty`
- Move count and time
- Status: `Done`, `Undone`, `Partially undone`, `Stopped`, `Interrupted`, `Failed`
- Library name

Examples:

```text
Date sort · 214 files
Today 12:10 · Done

Cleaned duplicates · 18 copies
Yesterday 18:02 · Trash: 18 items

Date sort · 82 files
Today 12:10 · Stopped
```

Tabs or filter chips: **All**, **Needs attention**, **Undone**.

The undo action on a card is **Undo this...** and opens an undo plan. It must not apply immediately.

Do not show **Forget**. An operation record stays in the journal. A separate Archive action in the overflow menu can hide it from the default list. Archive does not delete the record or block undo.

### Operation detail

Show:

- Header summary and status
- Plan type and time
- Per-item list with source and destination
- Error rows with a code in plain words
- **Review undo** or **Redo** button
- **Open log details** for advanced users; hide internal data here

Paginate large operations.

### Undo plan

Use the plan review card with a reverse heading:

**Title:** Undo this date sort?
**Summary:** 214 files will move back to their original folders.
**Warning:** 2 original folders now contain other files. Choose how to handle them.

Actions:

- **Apply undo plan** (the label shows the engine's restore count)
- **Change conflicts...**
- **Cancel**

If the plan has unresolved conflicts, the primary action stays disabled until the user keeps the item in place or chooses **Put back with a new name**. The UI must show the count from the undo plan. It must not invent a safe-subset count.

Newer dependent operations block the undo. Show:

**Title:** Undo a newer sort first.

**Body:** A newer sort moved 14 of these files. Undo that sort first, then try again.

**Action:** Go to newer sort

Do not offer a force action.

### Redo

An undone sort shows **Undo this sort** as **Undo**. After a valid undo, the History detail can show **Redo**. Redo opens another review plan. Do not make Redo automatic.

## Settings

Groups:

- **Libraries**
  - List of libraries
  - Add library
  - Remove from list (does not delete files)
  - Library time zone
- **Sorting**
  - Default date scheme
  - Default layout
  - Events gap hours and minimum files
  - Day-folder threshold? Keep thresholds fixed in 1.0 unless a user setting is designed and tested
- **Storage**
  - Storage access state and repair
  - Trash shortcut and count (optional; the primary Trash entry is under Library tools)
  - Clear thumbnails and decoded frames cache
  - Library state size
- **Visual model**
  - Model id (MobileCLIP2-S2 default), size, and import status
  - Explicit local import from storage; no download button
  - Optional S0 selection with a clear model-change warning; never automatic
  - License name, source, and research-purpose notice
  - Rebuild visual index
- **About**
  - Version, licenses, privacy text
  - Diagnostics and support export
  - Link to CLI help

Do not put file moves in Settings.

## Material 3 Expressive rules

Use the Material 3 Expressive support in the Compose Material 3 version chosen for the build. Verify the exact APIs before implementation. The rules below are design constraints, not a list of promised API names.

### Colour

- **UX-06:** Use dynamic colour on Android 12 and later in System, Light, and Dark modes. Offer the seven Material Kolor palette styles. Use a sift cyan seed on Android 11 without the fixed GitHub-dark page colour.
- **UX-07:** Support light, dark, and system modes.
- **UX-08:** Use semantic colour roles: primary for main action, error for blocking failure and destructive actions, tertiary for informative highlights. Do not use error red for normal Undo.
- **UX-09:** Contrast must pass WCAG AA in both themes. Do not use colour alone to mark errors or selected items.

### Type

- Use large expressive numbers for result counts: `214 files`.
- Use headline styles for screen titles, body styles for explanations, and label styles for buttons.
- Store text with `sp` and allow font scaling up to at least 200 percent without overlap.
- Keep folder paths and long file names in middle ellipsis or a wrapping detail area.
- No custom font is needed. Use the Material default unless a font is chosen and licensed.

### Shape and depth

- Use one large library surface and a small number of tonal surfaces. Avoid many thin bordered cards.
- Use shape to separate levels: large rounded library hero, medium preset cards, small chips and input fields.
- Use expressive shape morphing on icon buttons, filled and outlined buttons, text buttons, filter chips, and grouped menus. Keep list rows static.
- Use the real thumbnails and folder previews for visual interest. Do not spend screen space on decorative blobs.
- The apply and undo state can use a meaningful shape change. Do not animate every list row.

### Motion

- Use expressive motion between library home, plan summary, and result. The plan card can expand into the review screen with a shared-axis transition.
- Use a short state change when a plan edit changes the move count.
- Use a loading indicator for an unknown wait and a determinate indicator when the count is known.
- Respect the system animation scale. Do not animate lists with thousands of rows.
- Do not use motion to imply progress when no progress exists.
- Haptics: a light confirmation on Apply complete is optional. Do not add haptics to destructive confirmation without a setting.

### Components

| Purpose | Component direction |
|---|---|
| Library header | Large flexible top app bar |
| Primary action | Large filled button. Use a FAB only if it stays above the bottom bar on all sizes |
| Preset selector | Material single-choice button group or large selectable cards |
| Plan summary | Tonal card with count, warning rows, and preview |
| Folder details | Modal bottom sheet with search and filters |
| Blocking warnings | Dialog only for a true yes/no choice |
| Progress | Expressive loading indicator plus real determinate linear or circular progress |
| Result | Large headline, preview of affected folders, and clear Undo |
| History | List with semantic status chips and no destructive quick action |

### Navigation and layout

- Use edge-to-edge layout and apply system bar insets through the scaffold.
- Support portrait and landscape. Do not lock orientation.
- On compact width, use bottom navigation.
- On medium and expanded width, use a navigation rail. For plan review, show the group list and item detail side by side.
- On a keyboard with large screen, keep the Apply action reachable without a giant empty list.
- Do not use a bottom sheet for the only Apply action. The sticky bar is always visible.
- Preserve scroll position across plan detail and back.

## States matrix

| State | Screen behavior |
|---|---|
| Storage permission missing | Show permission screen with a clear reason and Retry |
| Storage permission revoked mid-session | Stop mutation, keep the plan, show a banner, and let the user restore access |
| Library root missing | Show offline state. Keep history. Do not scan or apply |
| Library busy from CLI | Show `sift CLI is using this library. Wait for it to finish.` and Retry |
| Newer library state | Read-only update message. Do not rewrite |
| No files found | Say `No media files in this library.` Show what folders were checked and include all-file modes |
| No dated files | Dates go to Undated or No Date. The plan shows the count |
| Zero moves | Disable Apply. Show `Nothing to move.` |
| Plan stale | Replace Apply with Refresh plan |
| Disk full during copy | Stop. Show source is safe and remove temporary copy. Offer retry after freeing space |
| Job killed by Android | On next open, show `Last operation was interrupted` and offer review or undo after reconcile |
| No model installed | Semantic screen shows import guidance. Date flow has no error |
| Empty history | Show `No operations yet. Sorts and cleanups appear here.` |

## Copy rules

- Use specific verbs: **Review plan**, **Apply 214 moves**, **Undo this sort**, **Stop after this file**, **Refresh plan**, **Open folders**, **Empty trash**.
- Do not use **Go**, **Commit**, **Process**, **Run**, or **Done** for a partial result.
- Use **folders**, not buckets, in primary UI.
- Use **Pending** or **Needs attention**, not **Conflict**, when the user needs to act. Use the internal word in logs and diagnostics.
- Use **Trash**, not Delete, for the cleanup destination.
- Say **This cannot be undone** only on Empty trash.
- The 1.0 app has no `INTERNET` permission and no model downloader. It is accurate to say sorting and the app work without network access. Do not add copy about downloading models. A future network feature needs a new permission decision and copy change.
- Do not claim files are never deleted when Empty trash exists. Say: `sift does not delete files while sorting. Empty trash removes trashed copies only when you confirm.`
- Show the model license name and research-purpose notice before enabling Smart groups. Do not say the model is freely usable for any purpose. The license gate is unpassed.

## Accessibility and testing

- **UX-10:** Every icon button has a content description or visible label.
- **UX-11:** Touch targets are at least 48 dp.
- **UX-12:** TalkBack announces the plan count, applied count, and Undo action without reading raw JSON or paths as one string.
- **UX-13:** A large text setting of 200 percent must not clip the Apply label.
- **UX-14:** A plan with 100,000 items must page. The summary screen must not stall.
- **UX-15:** Run a usability test with at least five first-time Android users. Confirm that they can predict what Apply does, find Undo, and explain One by one before release.

## Screens to build first

Build the date flow and History first. A slice can be tested without a public release.

1. Onboarding and permission flow
2. Library home with three date presets
3. Plan review, edit, and apply
4. Result and History
5. Undo plan and undo
6. One by one
7. Other modes
8. Duplicate cleanup
9. Semantic setup and groups
10. Settings, Library tools including Trash, about, and diagnostics
