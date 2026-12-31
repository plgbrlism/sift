# Library Layout and Portable State

Status: Draft. Root-local shared state, portable JSON/JSONL authority, and legacy reset are **Accepted** (2026-12-31). Surface-local cache placement is **Accepted** (2026-12-31). File formats remain **Proposed**. G-STORAGE is unpassed.

## Goals

- A library carries its media tree and its state together.
- The CLI and Android app can use one library and see the same plans, journal, decisions, and undo history.
- The state survives app uninstall, app cache deletion, and file-manager copy of the library folder.
- A library moved to a new mount path stays valid.
- A broken cache never destroys undo.
- A damaged or unknown state version fails closed.

## Current layout in sift 0.3.1

```text
<library root>/
  Sift/
    Dates/
    Duplicates/Staged/
    Tags/
    Groups/

<OS state dir>/sift/
  catalog.sqlite
  .sift.lock
  progress.json
  manifests/
  ...

<OS config dir>/sift/
  taxonomy.toml

<OS cache dir>/sift/
  models/
  frames/
  ...
```

The catalog stores absolute paths. Plans, decisions, and journal mirror files live outside the library. If the user uninstalls the Android app or uses another computer, this state is not visible to the other surface.

The 0.3.1 managed dir is recorded in the catalog. An existing `<root>/Sift/` with no ownership proof is a conflict. Files under managed `Dates/` can be re-bucketed only when their hash matches.

## Proposed library layout

```text
<library root>/
  Sift/                                  Managed tree
    Dates/                               Calendar date sort
      YYYY/                              Year scheme
      YYYY-MM/                           Month scheme
      YYYY-MM/week-N/                    Week of month scheme
      SmartDays/                         Busy days scheme
        YYYY/
          MM-Month/
            DD-MM-YYYY/                  Present only for a busy day
            DD-MM-YYYY <name>/           Named busy day
        No Date/
      Undated/                           Calendar scheme undated
    Events/<event-name>/
    Locations/<country>/<city>/
    Cameras/<camera>/
    Types/<type>/
    Extensions/<extension>/
    AnyFiles/                            Date, all files
      YYYY-MM/... or a selected scheme prefix
    Duplicates/Staged/<dedup-plan-id>/
    Tags/<tag>/<source-folder>/<relative-path>/
    Groups/<cluster-id>/<source-folder>/<relative-path>/
    Trash/
      <trash-id>/<original-name>
      ...
    .sift/                               Portable state
      library.json
      revision
      plans/<plan-id>.json
      review/<dedup-plan-digest>.json
      journal/
        operations.jsonl
        entries.jsonl
      trash/<trash-id>.json
      trash-index.json
      taxonomy.toml                      User taxonomy, when present
      audit/                             Exported reports, optional
      backups/
```

The exact date subtree names for Events, Location, and other modes are **Proposed**. All mode trees below `Sift/` are owned by sift. Existing calendar paths must not change for 0.3.1 compatibility.

### Protected paths

The scan and every mutation must exclude:

- `Sift/.sift/`
- `Sift/Trash/`
- `Sift/Duplicates/Staged/`
- `Sift/Tags/`
- `Sift/Groups/`
- Any hidden folder below the library root, unless a mode explicitly reads it
- The app's own cache and temp folders
- `Sift/` unknown folders and files

Files under `Sift/Dates`, `Sift/Events`, and the other sort mode trees are **managed sort media**. A planner can re-home them. This is how a user changes from Date to Events without a copy.

Files under `Tags`, `Groups`, and `Duplicates/Staged` are copies or links. Planners must not treat them as source media. A materialization plan that created them is reversed through its own operation.

## Paths in portable state

- **LIB-01:** Every portable media path is relative to the library root, with `/` separators. Do not store the mount path in a plan or journal entry for an in-library file.
- **LIB-02:** The library has a `library_id` UUID in `library.json`. A plan and operation bind this ID. The mount path is resolved at open.
- **LIB-03:** The library root can move or have two mount aliases. For example, Termux and Android can use different visible paths for the same shared storage.
- **LIB-04:** An external path is allowed only for an explicit One by one target. Store it as an absolute path and mark `path_scope: "external"`. A plan that contains an external path is not portable to another mount.
- **LIB-05:** Reject invalid UTF-8 file names with a clear error. Do not silently replace bytes in a path that a journal will later need.
- **LIB-06:** Reject path traversal and symlink components that resolve outside the allowed root or into a protected folder.

### Plan portability

The plan digest must not include the absolute library path. It includes:

- Library ID
- Target schema and mode options
- Library time zone, when date rules use it
- Library revision
- Relative source and destination paths
- Content hashes, sizes, and `mtime_ns`
- Actions, skips, exclusions, group IDs, and names

The same library opened at two paths with the same options must produce the same digest. Tests must prove this.

## Portable state and derived cache

The accepted decision is that **portable JSON and JSONL records are authoritative**. Plans, journal, decisions, and trash metadata live with the library as simple files. The catalog is large and performance-sensitive; it is always a **rebuildable SQLite cache**, never the source of truth. Cache placement is surface-local (Accepted 2026-12-31): the Android app uses its cache directory, and Termux uses its own cache directory. The library tree does not hold a shared SQLite cache.

### Authoritative portable records

These files are the source of truth. They must be valid on shared storage with simple file operations.

| File | Content | Write rule |
|---|---|---|
| `library.json` | Schema version, library ID, library time zone, defaults, created time, managed tree marker | Atomic replace |
| `revision` | Monotonic integer changed by any successful mutation or catalog replacement | Atomic replace |
| `plans/<plan-id>.json` | Sealed sort, dedup, clean, or undo plan | Atomic create. A validated plan edit uses atomic replace with a new digest; the previous digest can never apply. |
| `review/<digest>.json` | Per-copy review states bound to one dedup plan digest | Atomic replace |
| `journal/entries.jsonl` | Append-only mutations: intent, result, undo, restore | Append and sync before/after mutation |
| `journal/operations.jsonl` | Operation headers and final state | Append and sync |
| `trash/<id>.json` | Trash item source, hash, size, date, and original group | Atomic create |
| `trash-index.json` | Index of trash items | Derived; rebuild from trash entries if damaged |
| `taxonomy.toml` | User categories, prompts, and examples | Atomic replace |

The journal must be readable without SQLite. A line-oriented log can be scanned and validated. Add a record checksum if a partial line could look valid. Photo Sorter's JSONL with a broken last line rule is a useful baseline. sift must also reject a broken line in the middle instead of skipping it.

The new plan schema is separate from the old date plan schema. New plans live only in `Sift/.sift/plans/`. A legacy `dates.plan.json` file is never rewritten, converted, or applied by 1.0. Keep old files as read-only historical data.

### Derived data

| Data | Location | Rebuild source |
|---|---|---|
| File catalog, capture data, hashes, signatures | Surface cache (SQLite) | Shared journal + plan data + rescan |
| Embeddings and classifications | Surface cache (SQLite) | Re-run local inference. Keep model ID and recipe ID. |
| Review list cache | Memory or surface cache | Dedup plan and review JSON |
| Thumbnails and decoded frames | Surface cache | Re-decode |
| Models | Surface cache or library cache | User import or explicit CLI fetch |
| Search indexes | Surface cache | Rebuild |

### Storage validation gate G-STORAGE

The authority model is fixed: portable JSON and JSONL are authoritative; SQLite is a rebuildable cache. The remaining work is to validate Android and Termux storage behavior. The host harness is in `tools/storage-proof/`. Host tests pass on Linux. No device result is recorded yet. See `16-g-storage-report.md`.

The project must prove these on Android 11 and current Android, using both the app and Termux on primary shared storage:

1. Use one writer lock across processes, with Termux and the Android app.
2. Atomic replace by rename.
3. File fsync and directory sync behavior.
4. Portable JSON/JSONL append, validation, and recovery after a killed process and a simulated power loss.
5. SQLite cache create, open, write, and rebuild in the chosen cache location.
6. Performance for 10,000 to 50,000 rows.

Cache placement decision (Accepted 2026-12-31):

- The SQLite cache is surface-local: the Android app cache and the Termux cache. Do not open `Sift/.sift/catalog.sqlite` as a shared cache. A shared cache would need device evidence and a new decision.
- Use `journal_mode=DELETE`, `synchronous=FULL`, and no WAL. WAL is not enabled.
- On open, verify that the cache's `library_id` and last applied journal sequence match. If they do not match, discard and rebuild the cache.
- Do not move authoritative records into app-private storage. That would break the accepted shared-state decision.
- Do not change the authority rules because a cache test passes or fails.

G-STORAGE still needs device evidence. Host tests do not close it. Android 14 passed with the exclusive-directory lease lock and real Termux peer on 2026-12-31; physical Android 11 evidence remains missing. Owner decision D-25 allows Phase 2 on Android 14 with API 30 emulator compatibility smoke only; G-STORAGE stays unpassed. See `16-g-storage-report.md`.

**Do not start state-dependent implementation until G-STORAGE has a recorded result.**

## Journal design

Use an append-only ordered log for audit and recovery. The journal contains enough data to reconstruct operations and undo.

Minimum entry fields:

```json
{
  "seq": 42,
  "op_id": "op-...",
  "kind": "move",
  "phase": "intent",
  "path_scope": "library",
  "src": "Pictures/IMG_0001.jpg",
  "dst": "Sift/Dates/2026-12/week-2/IMG_0001.jpg",
  "hash": "blake3:...",
  "trash_id": null,
  "ts": "2026-12-30T12:00:00Z"
}
```

Completion records refer to the same sequence or item id. A result record contains `ok`, `failed`, `skipped`, or `restored`.

- **LIB-07:** Write and sync an intent record before a file mutation. Do not use the catalog as the only intent record.
- **LIB-08:** Append the completion record and sync after the file system operation and directory sync.
- **LIB-09:** A duplicate or corrupt middle journal line is an integrity error. Stop and report it. Do not guess.
- **LIB-10:** Journal records never contain credentials or file contents.
- **LIB-11:** A new operation gets an `op_id` that is unique within the library. Do not reuse an op id after a crash.
- **LIB-12:** Undo operations are normal journaled operations. They allow a later undo of the undo.

Operations file records:

```json
{
  "op_id": "op-...",
  "kind": "sort",
  "mode": "dates.calendar",
  "plan_id": "p-...",
  "plan_digest": "...",
  "started": "...",
  "finished": "...",
  "state": "applied",
  "counts": {"moved": 214, "failed": 0}
}
```

`state` is one of `applying`, `applied`, `partial`, `failed`, `cancelled`, `undone`, `partially_undone`, or `redone`.

### Reconcile rules

On open, if the writer lock is held:

1. For each unfinished intent, inspect the source and destination.
2. If the destination holds the expected hash and the source is absent, mark the intent complete.
3. If the source holds the expected hash and the destination is absent, mark it failed and keep the source.
4. If both exist with the expected hash, finish the move only when the operation is a same-volume move. For a copy path, remove the source only after the destination hash check passes and the operation record says removal is the next step.
5. If content differs, mark a conflict. Do not delete either file.
6. Rebuild summaries from journal entries and derived cache.
7. Remove only sift temp files with the sift temp pattern in owned paths. Clean empty owned folders only when the journal recorded their creation.

These rules extend the current sift reconcile behavior. The current code is in `apply::reconcile_with_outs`.

## Locking

- Use one lock directory at `Sift/.sift/lock`. Android shared-storage FUSE returns `ENOSYS` for POSIX `flock`, so do not use advisory file locks.
- Acquire an exclusive claim with `mkdir`. The holder writes `owner.json` with a unique token, pid, uid, created time, and heartbeat time.
- Acquire an exclusive claim for any mutation, catalog update, or plan seal that advances a plan id.
- A second writer returns `catalog_busy`.
- The Android app shows a clear busy state if the CLI holds the lock. The CLI shows the holder hint. Never steal a live claim.
- Heartbeat every 250 ms with a 1.5 s lease. A live holder is never stolen. A stale claim can be renamed aside, removed, and reclaimed after lease expiry. A crash leaves a claim until the lease expires.
- Release removes the claim only when its owner token matches. Do not use a stale PID file as proof of ownership.
- Verified on Android 14 shared storage with real Termux in `16-g-storage-report.md`. Physical Android 11 verification remains open under D-25; do not mark G-STORAGE passed without it or an explicit gate change.

## Revision model

- **LIB-13:** `revision` is a monotonically increasing integer in the file `Sift/.sift/revision`. Write it with atomic replace. Do not keep two revision copies.
- Increase the revision when:
  - A scan adds, removes, or changes a catalog item.
  - A plan changes the library through apply.
  - A review decision changes.
  - A trash item is added, restored, or emptied.
  - A semantic tag set or taxonomy used by a plan changes.
- A sealed plan stores the revision at creation. Apply refuses a mismatch with `source_changed`.
- Plan edits that do not touch the library do not change the revision. They create a new digest and keep the same base revision.
- Read-only scans that find no changes do not increase the revision.

## Library metadata example

```json
{
  "schema_version": 1,
  "library_id": "4f5c2...",
  "name": "Phone photos",
  "time_zone": "Asia/Kolkata",
  "created_at": "2026-12-30T10:00:00Z",
  "updated_at": "2026-12-30T10:00:00Z",
  "managed_tree": "Sift",
  "state_dir": "Sift/.sift",
  "defaults": {
    "date_scheme": "week",
    "layout": "flat",
    "include_subfolders": true
  },
  "one_by_one_slots": []
}
```

The library display name is a label. The root path is not part of the identity. Use `library_id` in plans and operations.

## Ownership and adoption

- Android onboarding and CLI `library init` create library state. A CLI plan or sort may also create state after the ownership check. Creating state must not move media. An explicit init is the recommended flow.
- If `Sift/` exists without `Sift/.sift/library.json`, treat it as unowned and refuse. Do not add an adoption bridge for old 0.3.1 state or old Photo Sorter runs.
- A library with a valid state file but unknown newer `schema_version` is read-only. Tell the user to update sift. Do not downgrade or rewrite state.
- A library moved by a file manager keeps working because state paths are relative. The user must reopen the new root path.
- A copied library keeps the same `library_id`. Two writable copies with the same ID are not the same live library. Warn when two open paths report the same ID. Do not merge them automatically.
- Photo Sorter's old `.PhotoSorter/runs` are not imported. Existing media folders are scanned normally as source media. See "Reset of old state" below.

## One by one target state

One by one can move files to user folders inside or outside the library. Store its chosen slots in `library.json` with a scope flag.

- Inside the library: store root-relative paths.
- Outside the library: store absolute paths and mark `external`. These entries are not portable to another mount.
- Slot folders are excluded from the One by one queue, as Photo Sorter did. They are not excluded from other sort modes unless the user excludes them.
- A One by one session that moves a file outside the library records an external path and keeps the operation undoable while that path exists.

## Reset of old state

The owner accepted a clean reset on 2026-12-31. There is no legacy bridge and no workspace migration.

### 0.3.1 multi-root state

- 1.0 does not read, import, convert, or apply the old multi-root catalog, journals, plans, or review decisions.
- There is no `library migrate` command and no legacy `--state-dir` or `--out` workspace mode.
- A 1.0 library starts with fresh `Sift/.sift/` state. The user may delete old OS state directories outside the library if it is no longer needed.
- Do not change user media during a reset. sift does not move, rename, or delete files because state was replaced.
- Old `dates.plan.json`, `dedup.plan.json`, review decisions, and journals remain untouched where they are. They are read-only historical files. 1.0 does not apply or rewrite them.
- Existing media is scanned normally into the new library. If an old `Sift/` directory exists without new `Sift/.sift/library.json`, it is unowned and the new library refuses it. The user must manually move or rename the old folder or choose another library root. sift must not do that automatically.
- Old operations cannot be undone from new 1.0 state. The old state is not a compatibility path. Document that users who need an old undo must complete it with the old program before replacing state.
- Release notes must state that old catalog/state is not migrated and that old plans/history are not loaded.

### Photo Sorter 1.0.0

- Do not import `.PhotoSorter/runs` or Photo Sorter run records.
- Do not adopt old run IDs, undo records, or review decisions.
- Existing photo/video folders created by Photo Sorter are ordinary source folders. A normal scan and new plan can move their files into the sift managed tree. The plan shows every move and can be undone.
- Photo Sorter's `YYYY/MM-Month` folders are not treated as sift Busy days folders. They are ordinary source directories until a new plan moves their files.

### Reset test rules

- On a copied 0.3.1 state fixture, 1.0 must not read or modify old state, plans, journals, or media.
- On a copied Photo Sorter fixture, 1.0 must not read its run records and must scan its media normally.
- A test must prove that old state is untouched after a failed reset attempt.

This is a breaking state change. The release notes must say so.

## Android cache and uninstall

| Data | Location | Survives app uninstall |
|---|---|---|
| Library state | `Sift/.sift/` on shared storage | Yes |
| Managed media | `Sift/` on shared storage | Yes |
| SQLite catalog cache | App cache on each surface | No |
| Thumbnails and decoded frames | App cache | No |
| Models | App cache unless the user keeps an external copy | No |
| Settings that affect a library | `library.json` | Yes |
| Device-only UI preferences | App preferences | No |

Do not store undo, plans, review decisions, or taxonomy only in app-private storage. The Android app reads and writes them through the Rust core.

## Android shared-storage limits

The Android app will use broad file access because the chosen distribution allows it. This does not make all storage equal.

- Primary shared storage is the 1.0 target.
- Removable SD cards and other volumes are out of scope for 1.0 until device validation proves write access and safe state operations. Do not claim support before those tests. If an unsupported volume is selected, show `permission` or `storage_unsupported` and keep the library read-only.
- The app must skip `Android/data`, `Android/obb`, and other app-private trees at a volume root.
- Android has case-insensitive shared storage in most devices. Use a shared naming module with case folding for all platforms. A case-only collision must be a conflict or suffix, never a replacement.
- A file manager can change files outside sift. Every apply rechecks source hash, size, and mtime. A changed file blocks its item and can make the plan stale.

## Requirement summary

- **LIB-14:** Library state is portable and library-relative.
- **LIB-15:** Portable journal and plan records must not depend on SQLite.
- **LIB-16:** Cache deletion must not break undo.
- **LIB-17:** Unknown or newer state versions are read-only.
- **LIB-18:** The state layout and reset behavior must be tested with both CLI and Android opening the same fresh fixture library and leaving old state fixtures untouched.
