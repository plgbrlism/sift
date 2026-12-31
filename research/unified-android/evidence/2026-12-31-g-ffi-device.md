# G-FFI Device Evidence

Date: 2026-12-31. Status: **Passed** for the minimal protocol v1 shell.

## Device

- Model: Infinix X6711 (`Infinix-X6711`)
- Android: 14 / API 34
- ABI: `arm64-v8a`
- Page size: 4096
- Fingerprint: `Infinix/X6711-GL/Infinix-X6711:14/UP1A.231005.007/250418V840:user/release-keys`
- Connection: wireless debugging via `adb`

## Build

Toolchain: Rust 1.89.0, NDK `28.2.13676358`, JDK 17, Gradle 9.9.4, AGP 9.5.3.

```sh
./scripts/build-android-ffi.sh
(cd android && ./gradlew :app:assembleDebug :app:assembleRelease --no-daemon)
```

Debug APK SHA-256: `a6b75e53bb30ba4ecb4c3ddf6395f005022fd3f562720797b160ce49931a3449`.
Release APK SHA-256: `853c6c39f46af73be313bc193a83cf3c5efc2094f9232cb677cb3c0488a062b9`.
The release APK was signed with an uncommitted ephemeral test key and verified with APK Signature Scheme v3.

## Debug APK device log

```text
adb install -r android/app/build/outputs/apk/debug/app-debug.apk
adb shell am start -n app.sift.android/.MainActivity
adb logcat -d -s SiftJni
```

```text
I SiftJni : HELLO {"version":1,"ok":true,"request_id":null,"result":{"core_version":"0.3.1","features":["library.open","plan.summary"],"protocol_version":1,"target":"aarch64-linux-android"},"error":null}
I SiftJni : OPEN {"version":1,"ok":true,"request_id":"open-1","result":{"handle":1,"library_id":"fixture-library","name":"Fixture library","revision":7,"state_version":1},"error":null}
I SiftJni : SUMMARY {"version":1,"ok":true,"request_id":"summary-1","result":{"base_revision":7,"blocked":0,"copies":0,"digest":"blake3:48021ccf5643a5ec85079da2ed355fc96be610f1f1a2aa4d9e105121388b2e18","excluded":0,"groups":1,"in_place":0,"items":2,"kind":"sort","mode":"date.calendar","moves":2,"plan_id":"p-fixture","skips":0,"warnings":0},"error":null}
I SiftJni : CLOSE {"version":1,"ok":true,"request_id":null,"result":{"closed":true},"error":null}
```

## Signed minified release APK device log

```text
adb install /tmp/opencode/app-release-test.apk
adb shell am start -n app.sift.android/.MainActivity
adb logcat -d -s SiftJni
```

```text
I SiftJni : HELLO {"version":1,"ok":true,"request_id":null,"result":{"core_version":"0.3.1","features":["library.open","plan.summary"],"protocol_version":1,"target":"aarch64-linux-android"},"error":null}
I SiftJni : OPEN {"version":1,"ok":true,"request_id":"open-1","result":{"handle":1,"library_id":"fixture-library","name":"Fixture library","revision":7,"state_version":1},"error":null}
I SiftJni : SUMMARY {"version":1,"ok":true,"request_id":"summary-1","result":{"base_revision":7,"blocked":0,"copies":0,"digest":"blake3:48021ccf5643a5ec85079da2ed355fc96be610f1f1a2aa4d9e105121388b2e18","excluded":0,"groups":1,"in_place":0,"items":2,"kind":"sort","mode":"date.calendar","moves":2,"plan_id":"p-fixture","skips":0,"warnings":0},"error":null}
I SiftJni : CLOSE {"version":1,"ok":true,"request_id":null,"result":{"closed":true},"error":null}
```

## Result

G-FFI passes on real arm64 Android. The shell loads the JNI library, negotiates protocol version 1, opens the fixture library, and returns the plan summary from both debug and minified release APKs. This does not validate writes, locks, apply, or storage.
