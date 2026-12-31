# Duplicate Cleanup and Review

Status: Draft. Portable trash and remote review UI are **Proposed**.

## Scope

Duplicate cleanup supports the date workflow. It is not the primary purpose. It must be safe when the user is tired, when files change, and when the user has old review decisions.

## Duplicate kinds

Keep the current sift rules and thresholds until an evaluation proves a change.

| Kind | Rule | Default action |
|---|---|---|
| `exact` | Same full BLAKE3 content hash | Removable after plan. Undecided exact copies are eligible for clean |
| `creation` | Google Takeout edited name beside its original, for example `a-edited.jpg` and `a.jpg` | Review only |
| `resized` | Same picture at a different pixel size with close dHash, aspect, and 64x64 luma signature | Review only |
| `similar` | Close dHash and luma signature with bounded candidate grouping | Review only |
| `video` | Matching aspect and sampled keyframe signatures | Review only |

Current thresholds are in `crates/sift-media-core/src/dedup.rs`:

- `resized`: dHash distance at most 4, aspect difference at most 0.01, luma MAD at most 0.5.
- `similar`: dHash distance at most 12.
- `video`: first-frame and matched-frame limits; see the source and the dedup design in `docs/04-phase1-dedup.md`.

- **DEDUP-01:** Exact duplicate groups use content hash only. No perceptual rule can put a non-exact file into an auto-action group.
- **DEDUP-02:** A non-exact group is review-only. Its copies are not moved to trash unless the user explicitly sets those copies to `remove`.
- **DEDUP-03:** A keeper in any group is protected. A keeper is never a removable copy in another group.
- **DEDUP-04:** A path that appears in several groups uses one effective decision across all groups. Keep wins over remove.
- **DEDUP-05:** An exact copy with no review decision is removable. It still needs an explicit `clean` apply.
- **DEDUP-06:** A non-exact copy with no review decision is kept.

## Duplicate plan

- **DEDUP-07:** Duplicate planning writes a sealed plan in `Sift/.sift/plans/`. The plan lists groups, keeper, copies, file hashes, sizes, mtimes, thresholds, algorithm version, scan roots, and a BLAKE3 digest.
- **DEDUP-08:** Keep the current schema versions until the new plan schema is implemented. Do not mix schema fields silently. Use a new plan schema version when paths become library-relative.
- **DEDUP-09:** The plan is bound to the library revision. A new scan that changes a candidate file invalidates it.
- **DEDUP-10:** The plan excludes protected managed paths (`Duplicates/Staged`, `Trash`, `Tags`, `Groups`, `.sift`) and includes source media and managed sort media as candidates.
- **DEDUP-11:** Stored copies created by tags, groups, or staging are not duplicate candidates. They are derived content.

### Keeper order

Keep the current deterministic order for each kind. Exact copies have equal content, so the keeper is the oldest copy, then the smallest path. Do not change keeper order without a new plan version and evaluation.

## Review UI and decisions

- **DEDUP-12:** A review decision is per copy and per plan digest. States are `keep`, `remove`, and `undecided`.
- **DEDUP-13:** The Android review screen shows groups with a keeper and copies, thumbnails, resolution, size, and match distance when available.
- **DEDUP-14:** The default view is `Needs review` for non-exact groups and `Exact copies` for exact groups. Exact copies can be processed as a batch after the count is shown.
- **DEDUP-15:** The UI shows the effective result for each copy. A copy in multiple groups shows one effective decision and an explanation if another group protected it.
- **DEDUP-16:** A stale decision file is not used. The engine reports a stale error and asks for a new duplicate plan. Old decisions stay in a backup file.
- **DEDUP-17:** A review decision change increments the library revision. A clean plan created before the change is stale.
- **DEDUP-18:** The CLI keeps `review list`, `review keep`, and `review remove`. The Android app uses the same engine methods.
- **DEDUP-19:** Do not require a web page for review. The existing sift HTML review artifact can remain an export, not the primary review surface.

## Clean plan and portable trash

The target changes cleanup from platform trash to portable trash for shared libraries.

- **DEDUP-20:** A clean plan lists selected copies, keeper paths, expected hashes, trash destinations, and counts. The plan is sealed and stale-checked.
- **DEDUP-21:** Apply verifies the keeper and copy hashes again before moving a copy. A changed keeper or copy blocks the item.
- **DEDUP-22:** A cleaned copy moves to `Sift/Trash/<trash-id>/<original-name>` with no overwrite.
- **DEDUP-23:** A sidecar in `Sift/.sift/trash/<trash-id>.json` records the original path, content hash, size, source group and plan, and time. The journal records the same id.
- **DEDUP-24:** Clean never touches a keeper. A bug that would move a keeper is a test failure and a release blocker.
- **DEDUP-25:** Undo of clean restores the copy from portable trash after a hash check. If the original path is occupied, follow the normal undo conflict rules.
- **DEDUP-26:** Empty trash is a separate action. It deletes only recorded trash items. It shows count and bytes, requires confirmation, writes an operation record, and is not undoable.
- **DEDUP-27:** Do not delete portable trash on startup, cache clear, or low-space notice.
- **DEDUP-28:** The desktop `trash` crate path may remain only as an explicit new CLI option if separately designed. It is not a bridge for old records. Android uses portable trash in 1.0. Old 0.3.1 OS-trash records are not imported.

### Trash view

- The Android app has Trash under **Library tools**, not in the primary bottom navigation. Settings may include an optional Trash shortcut and count.
- The view lists items with a thumbnail, original path, size, and date.
- The user can restore an item through an undo plan, or select items and empty them.
- Empty all is not the default action. It is in an overflow menu with a destructive label and confirmation.
- A restored trash item is journaled. It is not an undo of the clean operation if the user restores one item; it is a separate operation.

## Staging and old data

- `sift dedup apply` in 0.3.1 stages copies below `Duplicates/Staged/`. Keep it as a new-library CLI staging command if feasible. Do not show it as a primary Android action.
- The Android primary cleanup flow is `dedup plan -> review -> clean -> portable trash`.
- Old 0.3.1 `clean` journal records that use OS trash are not imported or read by 1.0. They are not a legacy bridge. New 1.0 cleanup uses portable trash.
- `Duplicates/Staged` files are derived copies. They are excluded from scans and cleanup.

## Duplicate workflow

```mermaid
flowchart TD
    A["Open library"] --> B["Plan duplicates"]
    B --> C["Review exact groups"]
    B --> D["Review near groups"]
    C --> E["Set copy states or accept exact defaults"]
    D --> E
    E --> F["Create clean plan"]
    F --> G["Review counts and trash destination"]
    G -->|"Apply"| H["Move copies to portable trash"]
    G -->|"Cancel"| E
    H --> I["Result and History"]
    I -->|"Undo"| J["Undo plan and restore"]
    I -->|"Trash"| K["Trash view"]
    K -->|"Empty trash"| L["Permanent removal after confirmation"]
```

## Android review screen requirements

- **DEDUP-29:** Each group uses a clear keeper marker and copy marker. Do not show only two identical thumbnails without labels.
- **DEDUP-30:** Buttons are specific: **Keep copy**, **Remove copy**, **Keep all**, **Remove all exact copies**. Do not use only a checkmark.
- **DEDUP-31:** The screen shows file names and paths. A thumbnail is not proof of identity.
- **DEDUP-32:** The screen must work with large groups and page the copies. Do not build one huge image list.
- **DEDUP-33:** The UI must explain near-duplicate limits. For example: `Similar photos need review. sift does not remove them by default.`
- **DEDUP-34:** After a clean, the result reports copies moved to Trash and provides **Undo clean** and **Open Trash**.

## Tests

- Exact copy moved to portable trash; undo restores it.
- Keeper hash changed before clean; no copy moves.
- Keeper path protected in a second group.
- Non-exact copy with no decision stays in place.
- Exact copy explicitly kept stays in place.
- Stale duplicate plan fails with no trash changes.
- Trash item restored by undo; sidecar removed or marked restored.
- Empty trash cannot be undone and does not touch non-trash files.
- A copy that shares a name with another item in the trash folder receives a distinct trash path.
- Case-only original path conflict during restore is refused unless the user chooses a new name.
- A clean plan on Android is applied through the Rust core and appears in CLI history.
