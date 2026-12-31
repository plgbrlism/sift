# G-STORAGE Report

Status: **Unpassed** (2026-12-31). Host proof passed. No Android device result exists.

This report records the storage proof harness, host evidence, the cache placement decision, and the missing device evidence. It does not close G-STORAGE.

## Decision

- Portable JSON and JSONL remain authoritative. SQLite remains a rebuildable cache.
- Cache placement: **surface-local**. Android uses its app cache. Termux uses its own cache. Do not use a shared `Sift/.sift/catalog.sqlite`.
- SQLite uses `journal_mode=DELETE`, `synchronous=FULL`, and no WAL.
- Cache open checks `library_id` and the last journal sequence. A mismatch discards and rebuilds the cache.
- A cache failure or deletion must not block journal reads, undo, or plans.

The cache decision is safe without the shared SQLite proof because it removes shared SQLite from the product path. Device evidence is still needed for the chosen local cache and for portable state.

## Evidence

Harness: `tools/storage-proof/`.

Raw host run, 2026-12-31:

- `research/unified-android/evidence/g-storage/2026-12-31-host/host-session.json`
- `research/unified-android/evidence/g-storage/2026-12-31-host/peer-session.json`
- `research/unified-android/evidence/g-storage/2026-12-31-host/cargo-test.txt`

Host environment: Linux 7.3.6, x86_64. This is not Android. No FUSE, app sandbox, Termux, or Android permissions were tested.

Commands:

```sh
cd tools/storage-proof
cargo test
target/release/probe init-root --root /tmp/opencode/g-storage-host-release
target/release/probe peer --root /tmp/opencode/g-storage-host-release \
  --local-cache /tmp/opencode/g-storage-host-release-cache \
  --result /tmp/opencode/g-storage-host-release/results/peer-session.json
target/release/probe session --root /tmp/opencode/g-storage-host-release \
  --local-cache /tmp/opencode/g-storage-host-release-cache \
  --result /tmp/opencode/g-storage-host-release/results/host-session.json
```

Results:

- `cargo test`: 6 passed, 0 failed.
- Host session: 18 checks, 17 passed, 0 failed, 1 pending host-only app crash mode.
- Session status: `incomplete`. `gate_claim=false`.
- Peer requests: 23 handled, 0 failed.

### Lock

- App-held lock blocked the peer: pass.
- Peer-held lock blocked the app: pass.
- Lock released after holder process death: pass.
- Same marker inode across both clients: pass on one host mount.
- Not tested: Android app UID and Termux UID across FUSE mount views.

### Atomic replace

- App writer, peer reader: 100 replacements, 593 reads, 0 bad reads.
- Peer writer, app reader: 75 replacements, 131 reads, 0 bad reads.
- Failpoints `tmp_written`, `tmp_synced`, and `renamed`: target held old or new complete content.
- Leftover `.sift-tmp-*` files were observed after failpoints, as expected.
- Not tested: Android 11 FUSE rename behavior.

### Placement and sync

- Host `renameat2(RENAME_NOREPLACE)`: supported on the ext4 host.
- Host hard link: supported.
- Host exclusive create: supported.
- Host file and directory fsync: success.
- Not tested: Android 11 FUSE returns `EINVAL` for rename flags in AOSP source. Device must record `renameat2`, hard link, exclusive create, file fsync, and directory fsync results.

### Portable JSONL

- Append handoff: app added 100 records, peer added 100 records. Final journal had 202 records with contiguous sequence 1 to 202.
- Crash recovery cases:
  - `mid_intent`: 90 torn bytes repaired. Source kept. No destination.
  - `after_intent_sync_before_mutation`: result `failed_source_kept`. Source kept.
  - `after_mutation_before_result`: result `ok_recovered`. Destination kept.
  - `after_result`: no pending item.
  - `partial_destination`: result `conflict_content_changed`. Both files kept.
- Corrupt middle record: rejected.
- Truncated tail and checksum-bad final record: repaired to 3 valid records.
- Not tested: torn files on Android FUSE after a killed app or Termux process.

### SQLite cache

| Location | Rows | Insert ms | 100 indexed lookups ms | Integrity | Journal mode | WAL |
|---|---:|---:|---:|---|---|---|
| Host shared fixture, app | 10,000 | 119 | 6 | ok | delete | no |
| Host shared fixture, peer | 10,000 | 57 | 4 | ok | delete | no |
| Host shared fixture, app | 50,000 | 414 | 6 | ok | delete | no |
| Host shared fixture, peer | 50,000 | 384 | 5 | ok | delete | no |
| Host local cache, app | 10,000 | 54 | 3 | ok | delete | no |
| Host local cache, peer | 10,000 | 88 | 4 | ok | delete | no |
| Host local cache, app | 50,000 | 454 | 13 | ok | delete | no |
| Host local cache, peer | 50,000 | 805 | 9 | ok | delete | no |

- SQLite crash test: process exited with code 77. Reopen returned `integrity=ok`, 1000 committed rows, no corruption. A rollback journal remained and was handled on open.
- Cache rebuild from the journal: 202 rows rebuilt. After deleting the cache, the journal still had 202 valid records. Rebuild produced a matching cache again.
- Cache identity mismatch: detected.
- Not tested: chosen cache locations on Android app cache and Termux cache, including kill during write.
- Shared SQLite is not part of the product path after the surface-local decision.

## Missing evidence

No device is attached to this workstation. `adb devices` returned no devices. The Android SDK, NDK, and Gradle are not installed here, so the test APK and Android target were not compiled.

Required before any pass:

1. Build `probe` and `libstorage_probe.so` for `aarch64-linux-android`.
2. Build the test APK `app.sift.storageprobe` with no `INTERNET` permission.
3. Run the session on a physical Android 11/API 30 device and a physical current Android device on primary shared storage with Termux.
4. Complete the host crash modes for the app across both devices:
   - App journal failpoints and reconcile from Termux.
   - App local SQLite crash and check.
   - App atomic replace failpoints.
   - App lock hold, Termux busy check, force-stop, then Termux acquire.
5. Record device model, build fingerprint, API level, kernel, MediaProvider version, Termux version, and UTC date.
6. Record lock, no-replace, fsync, torn-file, SQLite, and performance results on both device surfaces.
7. Update this report and the G-STORAGE row only after the evidence exists.

## Limits and risks

- Failpoints and torn-file injection simulate crash ordering. They do not prove survival of a physical power cut.
- `fsync` success is the kernel/FUSE result. Hardware write-cache durability is not observable here.
- Android 11 FUSE is expected to reject `RENAME_NOREPLACE` with `EINVAL` and may route locks through kernel-local state. The device test must confirm the fallback and lock limit.
- The test APK and Kotlin JNI layer are not compiled in this environment. Expect build fixes during the first device setup.
- Termux must reach the same hidden `.sift` state directory. Scoped storage denial on newer Android is a gate risk.
- The harness is standalone. Product code must use the proven primitives and repeat a device smoke test after integration.

## Safety

- No product code changed.
- No user media was moved, renamed, or deleted.
- The harness writes only below a marked fixture root.
- No model downloader, `INTERNET` permission, legacy state import, or authority change was added.
