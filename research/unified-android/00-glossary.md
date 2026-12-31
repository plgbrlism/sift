# Glossary

Status: Draft.

Use these terms with the meanings below. Do not use a synonym for a defined term in a requirement, UI string, or test.

## Product and surfaces

| Term | Meaning |
|---|---|
| **sift** | The product name. Use lowercase `sift` in prose and `sift` for the CLI binary. |
| **CLI** | The `sift-media` command-line front end. |
| **Android app** | The Compose application in `android/`. It is a front end to the Rust core. |
| **Rust core** | The `sift-media-core` library. It owns planning, validation, moves, journals, undo, and semantic records. |
| **surface** | One front end: the CLI or the Android app. |
| **library** | One folder that sift manages. The user chooses the folder. The folder contains the managed tree `Sift/`. |
| **library root** | The absolute folder that contains `Sift/`. A library root is the top of one library. |
| **managed tree** | The folder `Sift/` below a library root. All sift media changes occur here, except explicit One by one targets outside the library. |
| **state** | Durable data that must survive a restart or an app reinstall. Shared state is below `Sift/.sift/`. |
| **portable state** | The authoritative JSON and JSONL records under `Sift/.sift/`: library metadata, revision, plans, journal, review decisions, trash metadata, taxonomy. They do not depend on SQLite. |
| **cache** | Rebuildable data. Examples are the SQLite catalog, thumbnails, decoded frames, model files, and indexes. Cache data is not authoritative. |
| **verification gate** | A technical or licensing condition that needs evidence before release. A gate is unpassed until a dated test record or written license determination exists. |
| **managed file** | A file in the managed tree that a sift journal entry or catalog row records as sift-owned. |

## Plans and actions

| Term | Meaning |
|---|---|
| **plan** | A sealed record of the proposed changes to one library. A plan lists sources, destinations, groups, skips, warnings, and a digest. |
| **plan kind** | The operation type of a plan: `sort`, `dedup`, `clean`, or `undo`. |
| **sort plan** | A plan for a sort mode. Examples are calendar date sort, Busy days, Events, and Extension. |
| **dedup plan** | A plan that lists duplicate groups. It does not move files by itself. |
| **clean plan** | A plan that moves approved duplicate copies to portable trash. |
| **undo plan** | A plan that reverses one recorded operation. It is generated from the journal. |
| **digest** | A BLAKE3 value over the canonical plan record. A digest change means the plan content changed. Do not show this word in primary UI. |
| **seal** | Compute and store the digest for a plan. |
| **stale plan** | A plan that no longer matches the library revision, source metadata, or source hash. sift refuses to apply it. |
| **apply** | Execute the items of a sealed plan with an operation record. |
| **operation** | One journaled execution with a stable `op_id`. An operation can contain many file moves. |
| **journal** | The durable ordered record of intents and results for operations. |
| **intent** | A journal record written before a mutation starts. |
| **undo** | A new operation that reverses the file effects of an earlier operation. |
| **redo** | An undo of an undo operation. |
| **partial** | An operation that completed for some items and failed or stopped for others. |
| **conflict** | A condition that prevents a safe item action. Examples are an occupied destination or a changed source. |
| **reconcile** | Startup work that settles unfinished intents and removes orphan temporary files. |

## Date terms

| Term | Meaning |
|---|---|
| **capture date** | The calendar date resolved for a photo or video from metadata or a file name. |
| **capture time** | The local date-time resolved for Events. It includes a time of day. |
| **date source** | The rule that supplied the capture date: `exif`, `video`, `filename`, or `file_time`. |
| **calendar week** | The week-of-month scheme. Day 1 to 7 is week 1, day 8 to 14 is week 2, and so on. |
| **week of month** | The canonical term for the calendar week scheme. The CLI value is `week`. |
| **Busy days** | The date scheme from Photo Sorter. The code value is `smart_days`. A day with 3 or more files gets a day folder. A day with 11 or more photos can get a name. |
| **busy day** | A day with 11 or more photos and no existing day folder. |
| **day folder** | A folder named `DD-MM-YYYY` or `DD-MM-YYYY <name>` below a Busy days month folder. |
| **undated** | A file for which sift found no valid capture date. |
| **all files** | A mode that considers regular files of every type, not only supported photos and videos. |
| **library time zone** | The IANA time zone stored in `library.json` for date resolution and display. |

## Sort modes

| Term | Meaning |
|---|---|
| **sort mode** | One rule set that maps input files to destinations. |
| **Date** | The calendar date sort: Year, Month, or Week of month. |
| **Busy days** | The adaptive day-folder date sort. |
| **One by one** | The immediate-action mode renamed from Photo Sorter's `Preview`. Each file action moves one file now. Do not call it Preview. |
| **Preview** | The general safety step that shows a plan before apply. A Preview is not a sort mode. |
| **Events** | The mode that groups files by time gaps and lets the user name, merge, split, or skip groups. |
| **Location** | The mode that groups files by country and city from GPS metadata. |
| **Camera** | The mode that groups files by camera make and model. |
| **Type / source** | The mode that groups media as Camera Photos, Screenshots, WhatsApp, Videos, or Other. |
| **Extension** | The all-files mode that groups files by extension. |
| **Date, all files** | The mode that dates all files. Media uses capture date. Other files use file time. |

## Duplicates and semantic terms

| Term | Meaning |
|---|---|
| **duplicate group** | A keeper file and one or more copies. |
| **keeper** | The file that sift keeps in a duplicate group. |
| **copy** | A file that can be removed from a duplicate group after review. |
| **review decision** | A per-copy state: `keep`, `remove`, or `undecided`. |
| **portable trash** | The folder `Sift/Trash/` with sift-owned metadata. It holds cleaned copies until a user empties it. |
| **semantic tag** | A label or group from MobileCLIP2. It is advisory and virtual by default. |
| **cluster** | A group of visually similar files from the embedding index. |
| **materialize** | Create a copy or link of selected virtual results in a folder tree. It does not move source media. |
| **taxonomy** | The user-defined categories, prompts, and examples for classification. |
| **MobileCLIP2 license** | The Apple Machine Learning Research Model License (`apple-amlr`) for MobileCLIP2 weights and derivatives. It limits use to Research Purposes and is not the sift Apache-2.0 license. |

## Required word choices

- Use **library**, not workspace or project.
- Use **managed tree**, not output directory.
- Use **plan**, not draft or job, for the sealed change list.
- Use **apply**, not commit or run, for executing a plan.
- Use **operation**, not run, for one journaled execution. Photo Sorter uses `run`. Do not use that word for sift operations.
- Use **One by one**, not Preview mode.
- Use **Busy days** in prose and UI. Use `smart_days` only in code and JSON.
- Use **undo**, not revert. The old word `revert` can stay in references to Photo Sorter's text.
