# Date Planning

Status: Draft. The time-zone rule, bounds, and Busy days path are **Proposed**.

## Objective

Produce one deterministic capture date for each file, then map that date to a destination with a documented scheme. The CLI and the Android app must get the same date and the same digest for the same library.

## Date rule order

### Normal media date sort

1. **Embedded media metadata.**
   - Image: EXIF `DateTimeOriginal`, then `DateTimeDigitized`, then `DateTime`. Use the first valid value.
   - Video: the video container creation time. Use the first valid value.
2. **File name date.** Use a valid date from the file name when metadata is missing or invalid.
3. **Undated.** Do not use file modification time in a normal media date sort. A copy operation can change that time.

This matches both baselines: sift `dates::extract` and Photo Sorter `findDate`.

### Date, all files mode

1. Media uses the normal order above.
2. Non-media files use the selected file time source: modified time or created time.
3. Media with no capture date and no file-name date also use the selected file time source.
4. Created time is the default only when the user chooses it. Many Android file systems return modified time for created time. The plan must count and show this fallback.

This is a **Proposed** merge of Photo Sorter's `all_dates` mode with sift's capture-date rule.

### Events mode

Events need a time of day. Use metadata date-time or a file-name date-time with `HHMMSS`. A date-only file is excluded from event grouping. Photo Sorter makes this same distinction with `findDateTime`.

## Valid date range

| Source | Minimum | Maximum |
|---|---|---|
| Embedded metadata | 1970-01-01 | Tomorrow in the library time zone |
| File name | 2000-01-01 | Today in the library time zone |
| File time, all-files mode | 1970-01-01 | Today in the library time zone |

- **DATE-01:** Reject an out-of-range value. If metadata is invalid, try the next date source. Do not stop at the first invalid candidate.
- **DATE-02:** Record the source of the accepted date: `exif`, `video`, `filename`, or `file_time`.
- **DATE-03:** Show the source in plan item detail. For example: `EXIF DateTimeOriginal`, `MP4 creation time`, or `File name`.
- **DATE-04:** Valid calendar dates must use the real Gregorian calendar, including leap years. Reject 2025-02-29 and 2026-04-31.

Photo Sorter limits metadata to 1990 and later. sift allows 1970. The target keeps the sift lower bound. This change must be noted in release notes and date tests.

## Library time zone

- **DATE-05:** Every library stores an IANA time zone in `library.json`. Set the initial value from the device time zone at library creation. The Android app shows it in library settings. The CLI can create or change it with a library command.
- **DATE-06:** EXIF date-time values are wall-clock values. Do not shift them by the library time zone. Use their date and time as written.
- **DATE-07:** MP4 creation time is an instant. Convert it to the library time zone, then take the local date and time.
- **DATE-08:** File-name date and time values are local wall-clock values in the library time zone. Do not shift them.
- **DATE-09:** File created and modified times are instants. Convert them to the library time zone.
- **DATE-10:** Plans include the effective time zone in their options and digest. A plan made in one time zone is not valid for another time zone.
- **DATE-11:** The CLI can override the time zone for one plan with `--time-zone`. The override does not change `library.json` unless a library update command is used.

Reason: sift currently takes the UTC date for video creation. Photo Sorter converts video creation to the device zone. A phone, Termux, and a desktop in different zones can then assign different days to the same video. A stored library time zone fixes the result across surfaces.

Do not use the current device zone at apply time. An apply must use the time zone sealed into the plan.

## File name date patterns

Use a deterministic scanner over the file stem. Accept these forms:

1. **Year-first with separators:** `YYYY-MM-DD`, `YYYY_MM_DD`, `YYYY.MM.DD`, and `YYYY MM DD`. Use two-digit month and day.
2. **Year-first compact:** `YYYYMMDD` at a digit-run boundary. Accept a digit run of 8, 12, or 14 digits when its first 8 digits form a valid date. A 12- or 14-digit run can include a time.
3. **Year-last with separators:** `DD-MM-YYYY` or `MM-DD-YYYY` only when the order is unambiguous:
   - If the first component is 13 or more, the layout is `DD-MM-YYYY`.
   - If the second component is 13 or more, the layout is `MM-DD-YYYY`.
   - If both are 12 or less, reject the ambiguous value.
4. **Epoch numbers:** A standalone 10-digit seconds value or 13-digit milliseconds value in the valid file-name range. Convert it in the library time zone.
5. **Optional time after a separated date:** `HHMMSS` with optional separators immediately after the date. Use it only when the time is valid.

Selection rules:

- **DATE-12:** Use the earliest valid date candidate by text position. If two candidates start at the same position, use the first accepted format.
- **DATE-13:** A candidate must pass the file-name date range. A 13-digit number outside the range must not become a date.
- **DATE-14:** Do not accept a date from a number that is part of a larger digit run.
- **DATE-15:** Support these sift test names without change: `IMG_20240101_011233_338`, `IMG20221117143431`, `Screenshot_2023-03-06-07-17-36-40_x`, `FB_IMG_1638853300385`, `Snapchat-1649238538`, `CamScanner 11-17-2025 00.40`, `received_334856870498531`, `PicsArt_07-29-08.57.21`, `system_requirements`, and `not_2023-99-99`.
- **DATE-16:** Add the Photo Sorter case with an optional separator in a year-first date such as `20240101` and `IMG_20240101`.
- **DATE-17:** Ambiguous day/month names are rejected rather than guessed. The plan reports the file as undated if no other valid date exists.

Photo Sorter accepts `13`-digit milliseconds and `YYYY[-_.]?MM[-_.]?DD`, with range 2000 to today. sift accepts additional separated forms and 10-digit seconds. The target takes the union with the ambiguity rule above.

## Calendar date schemes

The existing sift calendar paths remain stable.

| Scheme | Code | Destination below `Sift/Dates/` | Notes |
|---|---|---|---|
| Year | `year` | `YYYY/` | One folder per year |
| Month | `month` | `YYYY-MM/` | One folder per numeric month |
| Week of month | `week` | `YYYY-MM/week-N/` | Day 1-7 is week 1, 8-14 is week 2, 15-21 is week 3, 22-28 is week 4, 29-31 is week 5. Reset on day 1. |
| Undated | n/a | `Undated/` | Files with no accepted date |

- **DATE-18:** Do not change `week` numbering. It is not ISO week. It resets each month.
- **DATE-19:** Week labels in the API are `YYYY-MM/week-N`. UI labels can say `December 2026 · Week 2`.
- **DATE-20:** The default calendar scheme stays `week` for the CLI. The Android date preset default is also Week of month.
- **DATE-21:** Flat layout puts the file name directly in the date folder. Preserve layout keeps `<library-root-folder-name>/<relative-path>` below the date folder, as in 0.3.1.
- **DATE-22:** Flat collisions use the existing deterministic short source hash suffix. Do not replace a file.
- **DATE-23:** `preserve` layout keeps the original relative parent below the library root. If the library root is `/storage/.../Pictures` and the file is `Trip/a.jpg`, it lands at `Dates/YYYY-MM/week-N/Pictures/Trip/a.jpg`, unless the same path is already in another date bucket. The root label is the library root folder name. Preserve layout does not use a Photos app folder name.

## Busy days scheme

Busy days is the Photo Sorter smart day rule moved into Rust.

### Destination root

```text
Sift/Dates/SmartDays/
  YYYY/
    MM-Month/
      DD-MM-YYYY/              Day folder when the day has 3 or more files
      DD-MM-YYYY <name>/       Named day folder
  No Date/
```

- **DATE-24:** Keep Busy days under `Dates/SmartDays/`. Do not mix its month-name folders with calendar `YYYY-MM` folders. This avoids ambiguity when the user switches schemes and preserves 0.3.1 paths.
- **DATE-25:** The month folder uses the English month name: `01-January` through `12-December`. Use zero-padded month numbers.
- **DATE-26:** The undated folder is `No Date`, with a space. Calendar undated stays `Undated`.
- **DATE-27:** Busy days supports flat layout in 1.0. Preserve layout for Busy days is out of scope until a separate design.
- **DATE-28:** Planner options include the scheme and all name overrides. The digest covers both.

### Day threshold rule

- **DATE-29:** Count photos and videos together for one capture date. If the count is 3 or more, or an existing day folder exists for that date, all files for the date go into that day folder.
- **DATE-30:** If the count is 1 or 2 and no day folder exists, put the files directly in the `MM-Month` folder.
- **DATE-31:** For an existing day folder search, use only folders in the matching `SmartDays/YYYY/MM-Month/` month folder. A day folder name matches `DD-MM-YYYY` or starts with `DD-MM-YYYY ` after case folding and Unicode NFC normalization. Select the first sorted match. All files for that date go there, even if the count is below 3.
- **DATE-32:** Do not adopt a Photo Sorter-created `YYYY/MM-Month` folder outside `SmartDays/` as an existing day folder. That folder is ordinary source media. A user can move its files with an explicit plan; there is no run-record import.

### Busy day naming

- **DATE-33:** A date is a **busy day** when it has 11 or more photos and no existing day folder. Videos do not count toward the 11. A busy day can still qualify for a day folder with fewer than 11 photos; the threshold is only for the name prompt.
- **DATE-34:** A name is optional. If the name is empty after cleaning, use the unnamed `DD-MM-YYYY` folder.
- **DATE-35:** A named busy day uses `DD-MM-YYYY <cleaned-name>`.
- **DATE-36:** Apply the shared folder-name rules below to the name. Build `DD-MM-YYYY <cleaned-name>`. Limit the complete folder name to 100 Unicode code points and 200 UTF-8 bytes. Cut only the name part, not the date prefix.
- **DATE-37:** The Android UI lists busy days oldest first. The user can name, clear, or skip each one. Skipping leaves the unnamed day folder rule in place.
- **DATE-38:** The CLI takes repeatable `--day-name DATE=NAME` values. It never prompts in `--no-input` mode. A missing name value leaves the day unnamed.
- **DATE-39:** A name override for an existing day folder is ignored. Existing folders win.

### Shared folder-name rules

- Replace `\ / : * ? " < > |` and control characters with `_`.
- Trim leading spaces and trailing dots or spaces.
- Prefix `_` if the result is empty, starts with `.`, or the stem is a Windows reserved name (`CON`, `PRN`, `AUX`, `NUL`, `COM1` to `COM9`, `LPT1` to `LPT9`).
- Do not split a Unicode code point. Do not leave a combining mark or joiner at the cut.
- Compare names with Unicode NFC and lower-case folding. Shared storage is often case-insensitive.
- Collisions get the shared case-insensitive suffix rule; no overwrite.

These rules come from Photo Sorter's `Naming.kt` with sift's existing no-overwrite rule. Port the behavior, not the code. Tests must cover Bengali or another multi-code-point script, emoji, trailing dots, Windows reserved prefixes, and case variants.

## Date plan examples

### Week of month

```text
Source: Pictures/IMG_20261209_101500.jpg
Date: 2026-12-09 (EXIF DateTimeOriginal)
Destination: Sift/Dates/2026-12/week-2/IMG_20261209_101500.jpg
```

### Busy days

```text
Files on 2026-12-09: 4 photos, 1 video
Destination: Sift/Dates/SmartDays/2026/12-December/09-12-2026/

Files on 2026-12-10: 2 photos, 1 video
Destination: Sift/Dates/SmartDays/2026/12-December/ (flat in month)

Files on 2026-12-11: 11 photos, 1 video, name "Office party"
Destination: Sift/Dates/SmartDays/2026/12-December/11-12-2026 Office party/
```

## Capture data stored in the catalog

Store at least:

- `capture_date`: local date in the library time zone
- `capture_datetime`: local date-time when available
- `capture_source`: `exif`, `video`, `filename`, or `file_time`
- `capture_time_zone`: the library time zone used
- `created_file_time_ns`, `modified_file_time_ns`
- `camera_make`, `camera_model`, `gps_lat`, `gps_lon` for other modes
- `probe_recipe`: the reader version

Do not overwrite the original metadata. The catalog stores derived values for the current library time zone. If the library time zone changes, recompute derived dates before planning. The plan uses a new revision and digest.

## Time zone edge tests

- A video created at 23:45 UTC in a zone at UTC+5:30 lands on the next date. The same file in UTC lands on the earlier date.
- A photo with EXIF `2026-12-09 23:45:00` keeps its EXIF date in every library zone.
- A file name with a 10-digit epoch value near midnight changes date with the library zone.
- Daylight-saving changes must use the zone rules for that date, not the current offset.
- A date at year/month boundaries uses the local date after conversion.
- Android and CLI fixtures with the same files and library time zone produce the same plan digest.

## Decisions to confirm

- Store the time zone in the library and include it in plans (**Proposed**).
- Put Busy days below `Sift/Dates/SmartDays/` (**Proposed**).
- Keep the sift lower year bound of 1970 for metadata (**Proposed**).
- Use 11 photos as the name prompt threshold and 3 files as the day-folder threshold (**from Photo Sorter**).
