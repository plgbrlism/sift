# Slice 5 Core Evidence

Date: 2026-12-31.

Scope implemented:

- Portable `Sift/.sift/` library state, root-local lock, revision, plans, review records, journal, and trash sidecars.
- Library-relative sealed dedup plan and clean plan.
- Per-copy keep/remove/undecided review with keeper protection across groups.
- Portable trash at `Sift/Trash/<trash-id>/<original-name>` with authoritative sidecars and derived index.
- Clean apply with whole-plan preflight, keeper/copy hash checks, journal intent before mutation, sidecar state transitions, and recovery.
- Clean undo and individual trash restore; explicit non-undoable empty trash.
- CLI library mode for `dedup plan`, `review list|keep|remove`, `clean`, `undo`, and `trash list|restore|empty`.

Commands and results:

```text
cargo test -p sift-media-core --test duplicate_trash_flow
13 passed; 0 failed
```

```text
cargo test -p sift-media-core --test trash_crash_recovery
4 passed; 0 failed
```

```text
cargo test -p sift-media --test portable_trash_cli
2 passed; 0 failed
```

```text
cargo test -p sift-media-core --lib
106 passed; 0 failed
```

```text
cargo test -p sift-media
17 contract + 36 move-safety + 2 CLI tests passed; 0 failed
```

Crash tests assert the keeper file remains byte-identical and at its original path for:

- crash after intent before move;
- crash after move before sidecar update;
- both copy locations present after recovery.

No verification gate is marked passed. `G-STORAGE`, `G-NDK`, and `G-FFI` remain unpassed. Android review and trash views are not built because the Android module and required native/JNI/storage gates do not exist yet.
