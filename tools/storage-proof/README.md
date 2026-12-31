# Storage proof harness

Standalone harness for `G-STORAGE`. It tests storage behavior only. It does not implement library state and does not change the JSON/JSONL authority model.

The harness never uses user media. It writes only below the explicit fixture root, which must contain the `.sift-storage-proof` marker. Do not point it at a real library.

## Build

Host tests:

```sh
cd tools/storage-proof
cargo test
```

Android arm64 build requires the Android SDK, NDK, and an installed arm64 Rust target:

```sh
rustup target add aarch64-linux-android
export ANDROID_NDK_HOME=/path/to/android-ndk
cargo ndk -t arm64-v8a build --release --bin probe
cargo ndk -t arm64-v8a build --release --lib
mkdir -p android/app/src/main/jniLibs/arm64-v8a
cp target/aarch64-linux-android/release/libstorage_probe.so android/app/src/main/jniLibs/arm64-v8a/
gradle -p android :app:assembleDebug
```

`android/app/build/outputs/apk/debug/app-debug.apk` is the test APK. Its package is `app.sift.storageprobe`, not the product package. It has no `INTERNET` permission.

## Host self-check

```sh
ROOT=/tmp/opencode/g-storage-host
LOCAL=/tmp/opencode/g-storage-host-cache
target/debug/probe init-root --root "$ROOT"
target/debug/probe self-pair --root "$ROOT" --local-cache "$LOCAL" --result "$ROOT/results/host-session.json"
```

Host results are not device evidence. `session_status` is `incomplete` until the host-only app crash modes in the report are run.

## Device run

Use a physical Android 11/API 30 device and a physical current Android device. Use primary shared storage. Record model, build fingerprint, API level, kernel, MediaProvider version, Termux version, and date.

1. Install and grant all-files access:

```sh
adb install -r android/app/build/outputs/apk/debug/app-debug.apk
adb shell appops set app.sift.storageprobe MANAGE_EXTERNAL_STORAGE allow
adb shell appops get app.sift.storageprobe MANAGE_EXTERNAL_STORAGE
```

2. Create the dedicated fixture root. This root must be new and must not contain user media:

```sh
ROOT=/sdcard/Documents/sift-storage-proof-$(date +%Y%m%d-%H%M%S)
adb shell "mkdir -p $ROOT/results && printf 'sift storage proof fixture\n' > $ROOT/.sift-storage-proof"
adb push target/aarch64-linux-android/release/probe $ROOT/probe-android
adb push termux/run.sh $ROOT/termux-run.sh
```

3. In Termux, grant storage access once:

```termux
termux-setup-storage
```

4. In Termux, start the peer. The script copies the probe into Termux private home because shared storage may be mounted `noexec`:

```termux
sh ~/storage/shared/Documents/sift-storage-proof-YYYYMMDD-HHMMSS/termux-run.sh \
  ~/storage/shared/Documents/sift-storage-proof-YYYYMMDD-HHMMSS \
  ~/storage/shared/Documents/sift-storage-proof-YYYYMMDD-HHMMSS/probe-android
```

5. From the host, start the app-side session:

```sh
adb shell am start -n app.sift.storageprobe/.ProbeActivity \
  --es mode session --es root "$ROOT"
```

Wait for `$ROOT/results/app-session.json`. The peer writes `$ROOT/results/termux-peer.json` after shutdown. Pull both files. The session runs lock exclusion both ways, path/inode identity, atomic replace with readers on the other surface, no-replace and fsync probes, JSONL append handoff, journal crash recovery, corrupt-middle rejection, torn-tail repair, SQLite create/benchmark/rebuild at 10,000 and 50,000 rows, shared SQLite crash recovery, and surface-local cache benchmarks.

## Host crash modes for the app surface

A session cannot kill its own process and keep its report. Run these separately and keep their result files.

### App journal failpoints

For each point: `mid_intent`, `after_intent_sync_before_mutation`, `after_mutation_before_result`, `after_result`, `partial_destination`.

```sh
adb shell am start -n app.sift.storageprobe/.ProbeActivity \
  --es mode journalfail --es root "$ROOT" --es point after_mutation_before_result
```

The app exits with code 86. Then reconcile from Termux with the probe copy in `$HOME/.local/bin/probe`:

```termux
"$HOME/.local/bin/probe" reconcile --root "$SHARED_ROOT" \
  > "$SHARED_ROOT/results/app-journalfail-after_mutation_before_result.json"
```

Expected results match the Termux cases: torn intent leaves source, intent-only keeps source, moved destination recovers, completed result settles nothing, partial destination conflicts and keeps both files.

### App local SQLite crash

```sh
adb shell am start -n app.sift.storageprobe/.ProbeActivity \
  --es mode sqlitecrash --es root "$ROOT" --es rows 1000
adb shell am start -n app.sift.storageprobe/.ProbeActivity \
  --es mode sqlitecheck --es root "$ROOT" \
  --es result "$ROOT/results/app-sqlite-check.json"
```

The check must show `integrity=ok`, `rows=1000`, `journal_mode=delete`, and no WAL file.

### App atomic replace failpoints

Initialize a target from Termux:

```termux
"$HOME/.local/bin/probe" write-envelope --path "$SHARED_ROOT/fixtures/app-atomic.json" --generation 0 --size 2048
```

Run each point: `tmp_written`, `tmp_synced`, `renamed`.

```sh
adb shell am start -n app.sift.storageprobe/.ProbeActivity \
  --es mode atomicfail --es root "$ROOT" \
  --es path "$ROOT/fixtures/app-atomic.json" --es point tmp_synced \
  --el generation 1 --ei size 2048
```

Validate from Termux:

```termux
"$HOME/.local/bin/probe" read-envelope --path "$SHARED_ROOT/fixtures/app-atomic.json"
```

Old or new complete content must be readable. `tmp_written` and `tmp_synced` leave generation 0; `renamed` leaves generation 1. Temporary files may remain and must match `.sift-tmp-*`.

### App lock hold then force-stop

```sh
adb shell am start -n app.sift.storageprobe/.ProbeActivity \
  --es mode lockhold --es root "$ROOT" --el hold_ms 60000
```

After `$ROOT/results/app-lock-ready` exists, run from Termux:

```termux
"$HOME/.local/bin/probe" lock-try --lock "$SHARED_ROOT/Sift/.sift/lock"
```

Expect `acquired=false`. Then from the host:

```sh
adb shell am force-stop app.sift.storageprobe
```

Wait for the lock lease to expire (2 seconds is safe). Run the Termux `lock-try` again. Expect `acquired=true` via stale-lock recovery. The shared-storage lock is an exclusive directory claim with a 1.5 s heartbeat lease because Android FUSE returns `ENOSYS` for `flock`.

## Limits

- Failpoints and torn-file injection simulate crash ordering. They do not prove survival of a physical power cut.
- `fsync` success is recorded as returned by the device kernel/FUSE. Hardware write-cache durability is not observable.
- A gate pass needs the dated report `research/unified-android/16-g-storage-report.md`, both devices, the host crash modes above, and the cache placement decision. A harness session alone is not a gate pass.
