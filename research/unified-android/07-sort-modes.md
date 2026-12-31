# Sort Modes

Status: Draft. Mode rules below combine the two baselines. New output prefixes under `Sift/` are **Proposed**.

## Common rules

- **MODE-01:** Every mode in this document is planned by the Rust core. Android passes options and raw facts.
- **MODE-02:** Mode output goes below the managed tree. Do not write mode folders at the library root.
- **MODE-03:** The planner can use these sources:
  - Regular files outside `Sift/`
  - Media or other files already in managed sort trees: `Dates`, `Events`, `Locations`, `Cameras`, `Types`, `Extensions`, and `AnyFiles`
- **MODE-04:** A planner never uses these as source media: `Sift/.sift`, `Sift/Trash`, `Sift/Duplicates/Staged`, `Sift/Tags`, `Sift/Groups`, and unknown `Sift/` entries.
- **MODE-05:** A media mode reads media types only. An all-file mode reads all regular files.
- **MODE-06:** A file already in the exact target folder is in place. Do not move it.
- **MODE-07:** A destination collision gets a new name or a conflict. Never overwrite.
- **MODE-08:** Each mode records the source path, the target group, the reason, and a plan digest. Undo restores the source path, including a file that came from another managed mode tree.
- **MODE-09:** Mode paths are flat. Preserve layout stays a Date calendar option in 1.0.

## Scanning rules

### Media scan

- Walk below the library root without following links.
- Skip hidden files and folders, except a future explicit option.
- Skip protected `Sift` paths.
- Accept supported image and video extensions.
- At a volume top, skip `Android/data` and other app-private trees.
- Do not silently skip a supported media file that fails to read. Add a per-item error to the plan.
- Do not scan a root that is inside `Sift/` or equal to a protected folder.

### All-file scan

Use for Extension and Date, all files:

- Skip hidden files and hidden folders.
- Skip links.
- Skip the protected `Sift` paths.
- Skip unfinished downloads with suffixes `.part`, `.crdownload`, `.download`, `.partial`, and `.!qb`.
- Skip `desktop.ini`, `thumbs.db`, and `.ds_store`. These are system clutter.
- At a volume top, skip `Android/data` and similar app-private folders.
- Include regular files with no extension. A file named `.hidden` is hidden and is skipped.

Photo Sorter's `Scanner.kt` and `FileModes.kt` are the source for the all-file exclusions.

## One by one

The Photo Sorter mode called `Preview` is renamed **One by one**.

Why: every other mode shows a plan before changing files. One by one changes one file at each tap. The old name makes the user expect a read-only preview.

### Behavior

- **MODE-10:** One by one shows one file at a time. The user chooses a target folder or **Not needed**.
- **MODE-11:** A target action moves the file immediately.
- **MODE-12:** One by one is not a plan-apply flow. It has no draft plan over the whole folder. Its moves are still journaled under one session operation.
- **MODE-13:** The user can undo the last move during the session. At the end, the session can be undone from History like any operation.
- **MODE-14:** A target folder must be an existing folder, or a new folder inside the library. A target outside the library must exist.
- **MODE-15:** Do not allow a target inside `Sift/.sift`, `Sift/Trash`, `Sift/Duplicates`, `Sift/Tags`, or `Sift/Groups`.
- **MODE-16:** A file is never overwritten. A taken name gets the shared collision suffix.
- **MODE-17:** A default queue excludes the one-by-one slot folders and the `Not needed` folder. Store slot folders in `library.json` with a scope flag. The user can add at most 10 slots in 1.0, matching Photo Sorter.
- **MODE-18:** By default, a queue excludes all files in managed sort trees (`Sift/Dates`, `Sift/Events`, `Sift/Locations`, `Sift/Cameras`, `Sift/Types`, `Sift/Extensions`, `Sift/AnyFiles`). It includes all regular files outside `Sift/` that are not hidden or protected, not only media. The user can opt in with **Include sorted files**; this adds managed sort media but still excludes protected paths. Image, video, audio, PDF, text, and other files need a viewer placeholder when no preview is possible.
- **MODE-19:** If a file leaves the library, store the absolute target and mark the move `external`. The undo plan reports when an external target is no longer present.
- **MODE-20:** The UI labels are **Move here**, **Skip**, **Previous**, **Undo last**, **Done**, **Include sorted files**, and **Not needed**. It must not use the word Preview for the mode.

### CLI equivalent

- `sift one-by-one <library> [--include-sorted]` is an interactive terminal command. It refuses to run with `--no-input`.
- `--include-sorted` adds managed sort media to the queue. Protected paths stay excluded. Without the flag, managed sort trees are excluded.
- It takes repeatable `--target NAME=PATH` slots. Commands come from a terminal: `next`, `target NAME`, `not-needed`, `back`, `undo`, `done`.
- It uses the same session journal and undo rules as the Android screen.
- Automation must use a normal plan mode instead. It must not depend on this interactive command.

## Events

### Grouping

- **MODE-21:** Read a local capture date-time for each media file. Use the date rule in [06-date-planning.md](06-date-planning.md). Files without a time of day stay out of the grouping.
- **MODE-22:** Sort by capture date-time, then by library-relative path.
- **MODE-23:** A gap greater than `gap_hours` between adjacent files starts a new run. Sleep between photo sessions creates events. Equal gap stays in the same run.
- **MODE-24:** A run needs at least `min_files` files to become an event. Shorter runs stay in place and are counted as left out.
- Defaults from Photo Sorter: `gap_hours = 6`, `min_files = 10`. Bounds: gap 1 to 168 hours; minimum 2 to 1000 files.
- **MODE-25:** The user can rename, merge, split, or skip an event before the plan is sealed.
- **MODE-26:** Split uses the largest gap between adjacent files. If two gaps are equal, split at the earliest one. A run with fewer than two files or no time difference cannot split.
- **MODE-27:** A skipped event stays in place. Undated files and short runs stay in place.
- **MODE-28:** The default event name is `Event DD-MM-YYYY` from the first file. A repeated name gets ` (2)`, ` (3)`, and so on before the user names it.
- **MODE-29:** An event name with no letter or digit uses the default. Apply the shared folder-name rules.
- **MODE-30:** Events with the same final name share one folder. Do not keep two groups that map to one folder.

### Destination

```text
Sift/Events/<event-name>/<file-name>
```

- Events are flat in their folder. Collisions get the shared collision suffix.
- A file from a previous mode tree moves into the event folder. Undo returns it to the previous tree.

### CLI

Use a sort plan. Event decisions are plan edits, not hidden interactive prompts:

```text
sift plan create --library L --mode events --gap-hours 6 --min-files 10
sift plan edit PLAN --rename-group G "Goa trip"
sift plan edit PLAN --merge-groups G1 G2 --name "Goa trip"
sift plan edit PLAN --split-group G
sift plan edit PLAN --skip-group G
```

## Location

- **MODE-31:** Read GPS from image EXIF or video metadata. Treat `(0, 0)`, out-of-range values, and missing values as no location.
- **MODE-32:** Use the bundled offline place list. It is the GeoNames city list of 1,000 or more people from Photo Sorter. Find the nearest city by degree grid, then require a great-circle distance of at most 200 km.
- **MODE-33:** Destination is `Sift/Locations/<country>/<city>/<file>`. If no city name exists but a country exists, use `Sift/Locations/<country>/<file>`. If no country, leave the file in place and count it.
- **MODE-34:** Apply shared folder-name cleaning to country and city. Keep the bundled city data with its CC BY 4.0 attribution. Verify the data source and license before distribution.

## Camera

- **MODE-35:** Read camera make and model from image EXIF or video metadata. Strip whitespace and NUL bytes. Missing both means no camera folder.
- **MODE-36:** Build the folder name from make and model:
  - If the model starts with the make, use the model only. Example: make `Apple`, model `iPhone 12` gives `iPhone 12`.
  - Otherwise join make and model with a space.
- **MODE-37:** Destination is `Sift/Cameras/<camera-folder>/<file>`. Files without camera data stay in place.

## Type / source

Destination is `Sift/Types/<type>/<file>`. Use this first-match order from Photo Sorter:

1. **WhatsApp:** the name matches `^(IMG|VID|AUD|PTT|STK|DOC)-\d{8}-WA\d+`, or starts with `WhatsApp` in any case.
2. **Screenshots:** a photo name contains `screenshot` with spaces, `_`, or `-` ignored, or a readable `.png` has no camera make or model.
3. **Videos:** any other video.
4. **Camera Photos:** a photo has camera make or model data.
5. **Other:** everything else, including unreadable photos.

- **MODE-38:** Keep the rule order. A camera video is `Videos`, not `Camera Photos`.
- **MODE-39:** A readable check must not load the full image. Use header or bounds decoding.
- **MODE-40:** The type names are English folder names in 1.0. Display labels can be localized later, but the folder path stays stable.

## Extension

- **MODE-41:** Use an all-file scan.
- **MODE-42:** The extension is the part after the last dot of the file name. Accept only 1 to 10 ASCII letters, digits, `_`, `+`, or `-`. Upper-case it. Any other case uses `No extension`.
- **MODE-43:** `archive.tar.gz` goes to `GZ`. `.bashrc` has no extension.
- **MODE-44:** Destination is `Sift/Extensions/<extension>/<file>`. A folder name cannot collide with a root file because the target is below the managed tree.
- **MODE-45:** Extension mode reports files whose target is blocked as `blocked`, not `skipped` without reason.

## Date, all files

- **MODE-46:** Use an all-file scan.
- **MODE-47:** Media uses the normal capture date rule. If no capture date exists, use the selected file time. Non-media uses file time.
- **MODE-48:** The user selects `modified` or `created` file time. Default is modified. A created value that is unavailable or below the valid range falls back to modified and the plan counts the fallback.
- **MODE-49:** Use calendar or Busy days grouping. Put the result below `Sift/AnyFiles/` with the same date labels as [06-date-planning.md](06-date-planning.md):
  - Calendar week: `Sift/AnyFiles/YYYY-MM/week-N/`
  - Calendar month: `Sift/AnyFiles/YYYY-MM/`
  - Calendar year: `Sift/AnyFiles/YYYY/`
  - Calendar undated: `Sift/AnyFiles/Undated/`
  - Busy days: `Sift/AnyFiles/SmartDays/YYYY/MM-Month/...`
  - Busy days undated: `Sift/AnyFiles/SmartDays/No Date/`
- **MODE-50:** Busy days day-folder thresholds count all files in this mode. The busy-day name prompt is not offered for Date, all files in 1.0. This matches Photo Sorter, which applies the 3-file day-folder rule but has no name step for the all-file mode. Show counts by kind in item details.
- **MODE-51:** Files that cannot be read stay in place and are reported with an error. Do not drop them from the report.

## Mode option matrix

| Mode | Files | Date source | User decisions | Destination root |
|---|---|---|---|---|
| Date calendar | Media | Capture | Scheme, layout | `Sift/Dates` |
| Busy days | Media | Capture | Scheme, optional day names | `Sift/Dates/SmartDays` |
| One by one | All regular files outside managed sort trees by default; opt-in managed sort media | None | Folder per file, Include sorted files | User targets |
| Events | Media | Capture date-time | Name, merge, split, skip | `Sift/Events` |
| Location | Media | GPS | None | `Sift/Locations` |
| Camera | Media | Camera tags | None | `Sift/Cameras` |
| Type / source | Media | Name, camera, readability | None | `Sift/Types` |
| Extension | All files | Extension | None | `Sift/Extensions` |
| Date, all files | All files | Capture or file time | File time source, scheme | `Sift/AnyFiles` |

## Mode tests

- The same event fixture produces the same split before and after name edits.
- A skipped event leaves every file in place.
- A split at equal gaps selects the earliest gap.
- A location at 201 km from the nearest city stays in place. A location at 199 km uses the city.
- A camera video goes to `Videos`, not a camera folder.
- A file named `PDF` with no extension uses `No extension`. It does not create a folder named `PDF` in the source folder.
- A file with extension `.tar.gz` goes to `GZ`.
- A read error is visible in the plan and does not cause a silent skip.
- One by one moving a file outside the library creates an external journal entry and an undo plan that reports a missing target.
- A default One by one queue excludes files in `Sift/Dates` and other managed sort trees. With explicit opt-in it includes managed sort media and still excludes `Sift/.sift`, `Sift/Trash`, `Sift/Duplicates/Staged`, `Sift/Tags`, and `Sift/Groups`.
- A plan that re-homes a file from `Sift/Dates` to `Sift/Events` can be undone to the exact original date path.
