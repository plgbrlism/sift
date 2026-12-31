# Safety Contract

Status: Draft. Rules in this file are proposed release blockers.

## Safety goal

The user must be able to see what will change, approve it once, and reverse it. A crash, a changed file, or a full disk must not cause silent loss.

## Plan lifecycle

```mermaid
stateDiagram-v2
    [*] --> Draft
    Draft --> Sealed: seal with digest
    Sealed --> Sealed: edit creates new digest
    Sealed --> Superseded: new plan for same scope
    Sealed --> Expired: revision or source changed
    Sealed --> Applying: explicit apply
    Applying --> Applied: all items complete
    Applying --> Partial: some item errors
    Applying --> Failed: fatal error
    Applying --> Stopped: user stop
    Applied --> [*]
    Partial --> [*]
    Failed --> [*]
    Stopped --> [*]
```

A plan state is not the operation state. An apply can create an operation even when the plan ends as `Partial`, `Failed`, or `Stopped`. History and Undo use the operation.

### Draft and sealed plans

- **SAFE-01:** A draft plan cannot change files.
- **SAFE-02:** A sealed plan has a digest over all fields that affect actions: mode, options, library id, base revision, groups, items, source facts, destinations, skips, exclusions, warnings that affect action, and name overrides. New plans live under `Sift/.sift/plans/`. A legacy `dates.plan.json` is not a valid 1.0 plan, is never applied, and is never rewritten.
- **SAFE-03:** The digest algorithm is BLAKE3 over canonical JSON with a domain prefix. Arrays have a fixed order. Do not include map iteration order.
- **SAFE-04:** Apply uses the stored item list. It must not recompute destinations from the current catalog. Recomputation would discard user edits and can change the result.
- **SAFE-05:** `plan apply` checks the digest, schema version, library id, and plan state before any mutation.
- **SAFE-06:** A plan with an unknown field or version is invalid. Do not ignore unknown fields in action data.

### Plan record shape

This is a conceptual schema. The implementation must publish a JSON Schema and golden fixtures.

```json
{
  "schema_version": 1,
  "plan_id": "p-01J...",
  "kind": "sort",
  "created_at": "2026-12-30T10:00:00Z",
  "core_version": "1.0.0",
  "library_id": "4f5c2...",
  "base_revision": 17,
  "mode": "date.calendar",
  "options": {
    "granularity": "week",
    "layout": "flat",
    "time_zone": "Asia/Kolkata",
    "name_overrides": {}
  },
  "groups": [
    {
      "group_id": "g-...",
      "label": "2026-12 / week-2",
      "destination": "Sift/Dates/2026-12/week-2",
      "editable": true,
      "mergeable": true,
      "item_count": 12
    }
  ],
  "items": [
    {
      "item_id": "i-...",
      "source": "Pictures/IMG_0001.jpg",
      "kind": "image",
      "content_hash": "blake3:...",
      "size": 123456,
      "mtime_ns": 123,
      "capture_date": "2026-12-09",
      "capture_source": "exif",
      "group_id": "g-...",
      "destination": "Sift/Dates/2026-12/week-2/IMG_0001.jpg",
      "action": "move",
      "reason": "date.week",
      "warnings": []
    }
  ],
  "warnings": [],
  "digest": "blake3:..."
}
```

An item has one of these actions:

| Action | Meaning at apply |
|---|---|
| `move` | Move the source to the destination. |
| `copy` | Materialize a copy or link to the destination. |
| `skip` | Leave the item in place. The item is still visible in the plan. |
| `exclude` | The user removed the item from the plan. The item stays. |
| `in_place` | The item is already at the destination. No change. |
| `blocked` | The planner found a conflict. Apply must not change this item. |

### Staleness rules

A plan is stale when any of these conditions is true at apply time.

- The library id differs.
- The library revision differs from `base_revision`.
- The plan is no longer the latest sealed plan that was accepted for apply in the UI. This is a UI rule, not a core rule.
- An included source is missing, is not a regular file, or has a different content hash, size, or mtime.
- A destination exists with different content, or a path component is occupied by a file.
- An action would write outside the allowed root or protected path rules.
- A group or item referenced by an edit is missing.

**SAFE-07:** A stale plan returns `source_changed` for revision, metadata, or digest failures. It must not start any file mutation.
**SAFE-08:** A conflict destination returns `conflict`. It must not overwrite or skip silently. If any planned item has an unresolved conflict, apply refuses the whole plan before mutation. The user must refresh or edit the plan.
**SAFE-09:** An existing destination with the same content hash can be reported as `in_place` or `already_present` only if the plan records that exact condition. Apply must not turn a conflict into a skip.

The UI may refresh a plan. Refresh creates a new plan and digest. Do not automatically edit an old plan.

### Apply preflight

Before the first mutation:

1. Acquire the library writer lock.
2. Reload the stored plan and check schema, digest, library id, state, and base revision.
3. Resolve relative paths within the library root. Reject traversal, symlinks, and protected paths.
4. Check all included sources: regular file, hash, size, and mtime.
5. Check all included destinations: allowed location, no conflicting file, no case collision where the file system folds case.
6. Check free space for copy actions. For move on the same file system, still check the temporary copy case when the engine cannot use no-replace rename.
7. Build the operation record and dry-run result.
8. If any fatal preflight condition fails, return the error and stop. Do not create a partial operation.

Preflight reads all included sources. This costs I/O. It is required to avoid partial plans caused by a known conflict. After preflight, the engine must revalidate each source hash immediately before its move. If a file changes after preflight, stop the operation and record the failed item.

**SAFE-10:** No file changes before all preflight checks pass.
**SAFE-11:** Revalidate the source hash before each move. A race must fail closed.

### Apply execution

For each included item in stable plan order:

1. Verify it still matches the sealed item.
2. Write an intent journal row and sync it.
3. Move or copy with no overwrite. Use a temporary file in the destination folder for copy paths.
4. Verify the destination hash.
5. Sync the destination folder.
6. Append a result row and sync it.
7. Update the derived catalog if the cache is present.

Conflict and failure behavior after preflight:

- A missing source is a failed item. Apply can continue with other items only after the failure is recorded.
- A source that changes or a destination that becomes occupied after preflight stops that item and halts further items. The final report says apply can continue only after a new plan.
- A disk-full error stops the operation. The current item must keep the source and remove its temporary file.
- A stop request is checked before each item. The current item finishes. The result is `Stopped` and remains undoable.
- A fatal error after some items are complete returns a partial operation. The journal is still valid. Reconcile and undo use it.

**SAFE-12:** One failed item must not corrupt or hide completed items.
**SAFE-13:** The operation records every item it attempted, including skips and failures.
**SAFE-14:** The operation result includes counts and per-item errors with a stable code, path, stage, retryable flag, and hint.

### Stop and cancel

| Context | Stop behavior |
|---|---|
| Scan or planning | Cancel work. No media changes. Derived cache work may be incomplete. |
| Apply | Finish the current item, then stop before the next item. |
| Copy fallback | Finish the current copy and verify it before stop. |
| One by one | Stop accepting new taps. The in-flight move finishes. |
| Semantic indexing | Stop after the current batch. Cached rows stay usable. |
| Undo apply | Finish the current restore, then stop. The undo remains partial and retryable. |

The UI label is **Stop after this file** during apply. Do not label it Cancel and then leave files changed without an explanation.

## Undo contract

### What an operation records

For every item, the journal must record enough to reverse it:

- Source and destination paths, with scope
- Content hash and size before the change
- Action type
- Created folder names
- Copy or move method
- For trash, the trash item id and original path
- For materialization, that the created file was a copy or link to a source
- Plan id and digest

Do not record only a summary count.

### Undo preparation

Undo is a plan, not an immediate mutation in the UI.

- The engine builds an undo plan from the operation record.
- The plan includes every item it can restore, every conflict, every missing file, and every changed hash.
- The digest binds the undo items.
- The user sees conflicts before apply.

Default rules:

1. Move each destination back to its original source path.
2. Refuse an occupied original path. Do not overwrite.
3. Refuse a file whose content hash no longer matches the operation record. Leave it in place and report `source_changed`.
4. Remove empty folders that the operation created. Do not remove a folder that has other content.
5. Restore items from portable trash when the operation was a clean.
6. Remove only materialized copies or links created by the operation. Do not remove the source media.
7. Restore files in reverse operation order for chained moves.

### Newer operation dependencies

If a later operation moved or removed a path that this operation created, the later operation is a blocker. Undoing the older operation would move a file that belongs to the newer operation's state.

- **SAFE-15:** Undo prep must list blockers and refuse to apply until the user undoes the newer dependent operations first.
- **SAFE-16:** The History UI can offer a guided series: undo the newer operation, then return to the older one. Do not silently undo a stack of unrelated operations.
- The CLI `--op ID` reports blockers. The CLI `sift undo` with no scope keeps the documented behavior: reverse undoable operations newest first.

### Conflict options

Default: refuse occupied original paths.

Optional user action in the undo plan: **Restore with a new name**. The plan proposes `name (1).ext` or a stable suffix and shows it before apply. This keeps no-overwrite true and helps users who created a new file at the original path. The user must select this option. Do not rename automatically.

### Partial undo

If some items cannot restore, the operation stays partially undone. The user can retry after fixing the conflict or missing file. Do not mark the operation fully undone.

### Redo

An undo is an operation. Its moves are journaled and can be reversed again.

- **SAFE-17:** An undo operation has its own operation id, journal entries, and undo plan.
- **SAFE-18:** The History UI can show **Redo** for an undone operation when an undo plan is valid. Redo creates another normal operation.
- **SAFE-19:** Redo obeys the same stale, conflict, and hash rules as undo.

## No-overwrite placement

The core must use one path placement implementation for every move and copy.

1. Try atomic rename with no replace, or an equivalent exclusive placement.
2. If the file system does not support it, use a temporary file in the destination folder, sync it, verify its hash, and place it with an exclusive create or no-replace rename.
3. Never use plain `rename` that can replace an existing file.
4. On a copy fallback, remove the source only after the destination is verified and synced.
5. Check case-insensitive collisions on case-insensitive file systems. Do not rely on the file system to reject `A.JPG` against `a.jpg` on every platform.

**SAFE-20:** All placement uses this shared implementation. Do not add a platform-specific raw rename path later.

## Portable trash

A clean operation moves selected copies to `Sift/Trash/`.

- Each trash item has a unique id and a JSON sidecar with source path, original group or plan, hash, size, and timestamps.
- Move the file into the trash folder with no overwrite. Verify the hash.
- Undo restores by hash check.
- Empty trash is a separate, explicit mutation. It removes the recorded trash files and sidecars, records an operation, and cannot be undone. The UI must show the item count and size before empty.
- Do not empty trash automatically when space is low. Offer the action and let the user decide.
- Desktop platform trash may remain only as an explicit new option if separately designed. 1.0 library flow uses portable trash. Old 0.3.1 OS-trash records are not imported.

**SAFE-21:** Cleanup must not permanently delete a file. Only Empty trash can permanently delete a portable trash item.
**SAFE-22:** Empty trash requires a confirmation that states the number of files and bytes.

## Crash and recovery

Test these points with failpoints:

| Crash point | Required result |
|---|---|
| After plan seal, before apply | No changes. Plan still readable. |
| After intent, before move | Reconcile marks intent failed. Source stays. |
| After move, before result row | Reconcile finds verified destination and source state and settles the item. |
| After some items, before operation end | History shows interrupted operation. Undo can restore completed items. |
| During copy, before destination placement | Temp file is removed by reconcile. Source stays. |
| After destination placement, before source removal | Reconcile verifies both hashes and completes the copy move. |
| During undo, before restore result | Same rules as apply. Undo is retryable. |
| During trash move, before sidecar update | Reconcile uses the intent and sidecar state. It must not lose the trash location. |
| During a plan edit write | Atomic plan replacement leaves the old or new plan intact. |

**SAFE-23:** Recovery never deletes a source file to make an operation look complete.
**SAFE-24:** If recovery cannot prove a safe state, it leaves files in place and reports an error.

## Lock and library state failures

- If the lock is held, no mutation begins.
- If the state schema is newer than the app, open read-only and show an update message.
- If the journal has an invalid middle row, stop mutation. Provide a support bundle and a repair command that requires a backup.
- If the derived catalog is damaged, discard it and rebuild. Do not discard portable records.
- If the library root is missing or read-only, show offline or permission state. Keep undo records.

## Operator copy rules

- Say **Apply 214 moves**, not Go.
- Say **Undo this sort**, not Revert.
- Say **Stop after this file**, not Cancel during apply.
- Say **Files changed since this plan. Refresh the plan.** Do not offer an "Apply anyway" action.
- Say **The original folder is occupied. Choose a new name in the undo plan.** Do not hide the conflict in a summary count.
- Say **This sort can be undone** only when the operation record and files pass a dry-run undo check at display time. Otherwise say **Undo needs attention** and explain.

## Safety test requirements

- Contract tests for every plan state transition.
- A test that modifies a source between preview and apply and expects a refusal with no moves.
- A test that expands the file set or changes a review decision and expects a revision mismatch.
- Crash injection at every journal boundary.
- Undo of an interrupted operation.
- Undo of a chained re-bucket and then redo.
- A newer operation blocks an older undo.
- Existing changed destination file is not overwritten during undo.
- Case-only destination collision on a case-insensitive test file system.
- Invalid UTF-8 source name in the CLI.
- A symlink in the destination path is rejected.
- Empty trash cannot be undone and leaves the journal record.
- All tests run on CLI fixtures. Android instrumented tests repeat the state transitions through JNI.
