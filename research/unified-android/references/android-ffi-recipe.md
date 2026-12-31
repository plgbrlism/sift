# sift Android minimal FFI shell

This is the G-NDK/G-FFI proof shell. It has one read-only protocol and no media mutations, model downloader, or `INTERNET` permission.

## Pinned tools

| Tool | Version |
|---|---|
| Rust | 1.89.0, target `aarch64-linux-android` |
| cargo-ndk | 4.1.2 |
| JDK | 17 |
| Android NDK | 28.2.13676358 |
| Android SDK Build Tools | 36.0.0 |
| Android SDK Platform | API 36 |
| Gradle | 9.9.4 |
| Android Gradle Plugin | 9.5.3 |
| `jni` crate | 0.22.5 |

AGP 9.5 provides built-in Kotlin. Do not apply `org.jetbrains.kotlin.android`.

## Build

```bash
export ANDROID_HOME=/path/to/android-sdk
export ANDROID_NDK_HOME="$ANDROID_HOME/ndk/28.2.13676358"
export JAVA_HOME=/path/to/jdk17
export PATH="$HOME/.cargo/bin:$PATH"

rustup target add aarch64-linux-android --toolchain 1.89.0
cargo install cargo-ndk --version 4.1.2 --locked

./scripts/build-android-ffi.sh
(cd android && ./gradlew :app:assembleDebug :app:assembleRelease)
```

The native output goes to `android/app/src/main/jniLibs/arm64-v8a/libsift_mobile_ffi.so`. Gradle packages `android/app/src/main/jniLibs`; no `.so` is committed.

## Device smoke

The Activity copies the read-only fixture from assets to app-private `filesDir/fixture`, then calls:

1. `nativeHello` and checks protocol version 1.
2. `nativeOpen` with the fixture root.
3. `nativeCall` with `plan.summary` for `p-fixture`.
4. `nativeClose`.

```bash
adb install -r android/app/build/outputs/apk/debug/app-debug.apk
adb shell am start -n app.sift.android/.MainActivity
adb logcat -d -s SiftJni
```

Release is minified by R8. Install a signed release APK and repeat the same log check.

## Protocol v1

Every response has `version`, `ok`, `request_id`, `result`, and `error`. Unknown versions, operations, fields, malformed JSON, bad handles, and requests over 64 KiB are rejected. The only mutating-free operations are `library.open` and `plan.summary`. `library.open` holds no writer lock and reads only `Sift/.sift/library.json` and `Sift/.sift/revision`. `plan.summary` validates a sealed sort plan digest and returns counts; it does not check media or apply.

This shell does not validate G-STORAGE. State writes, lock, fsync, recovery, and cache behavior remain out of scope.
