#!/usr/bin/env bash
# Verify release archives and the signed Android APK before a draft release is created.
set -euo pipefail

app_id="app.sift.android"
required_license_assets=(
    "apple-amlr.txt"
    "onnxruntime-MIT.txt"
    "onnxruntime-ThirdPartyNotices.txt"
    "photo-sorter-MIT.txt"
    "lucide-ISC.txt"
    "geonames-CC-BY-4.0.txt"
    "sift-Apache-2.0.txt"
)
forbidden_path_re='(^|/)(mobileclip[^/]*|models?)(/|$)|\.(onnx|pt|pth|ckpt|safetensors|gguf|tflite|mlmodel|mlpackage)(/|$)'

die() {
    echo "error: $*" >&2
    exit 1
}

version_code() {
    local version=$1 major minor patch
    [[ $version =~ ^([0-9]+)\.([0-9]+)\.([0-9]+)$ ]] || die "invalid version: $version"
    major=${BASH_REMATCH[1]}
    minor=${BASH_REMATCH[2]}
    patch=${BASH_REMATCH[3]}
    (( 10#$minor < 1000 && 10#$patch < 1000 )) || die "minor and patch must be below 1000: $version"
    local code=$((10#$major * 1000000 + 10#$minor * 1000 + 10#$patch))
    (( code <= 2100000000 )) || die "versionCode exceeds Android maximum: $version"
    printf '%s\n' "$code"
}

archive_entries() {
    local file=$1
    case "$file" in
        *.tar.gz) tar -tzf "$file" ;;
        *.zip|*.apk) unzip -Z1 "$file" ;;
        *) die "unsupported archive type: $file" ;;
    esac
}

check_no_model_files() {
    local file=$1 entry
    while IFS= read -r entry; do
        [[ -z $entry ]] && continue
        if grep -Eiq "$forbidden_path_re" <<<"$entry"; then
            die "model file or model directory in $file: $entry"
        fi
    done < <(archive_entries "$file")
}

check_archive() {
    local file=$1 entries expected_binary=$2
    [[ -f $file ]] || die "missing archive: $file"
    entries=$(archive_entries "$file")
    grep -Eq '(^|/)LICENSE$' <<<"$entries" || die "missing LICENSE in $file"
    grep -Eq '(^|/)ACKNOWLEDGEMENTS\.md$' <<<"$entries" || die "missing ACKNOWLEDGEMENTS.md in $file"
    grep -Eq "(^|/)$expected_binary$" <<<"$entries" || die "missing $expected_binary in $file"
    for asset in "${required_license_assets[@]}"; do
        grep -Eq "(^|/)licenses/$asset$" <<<"$entries" || die "missing licenses/$asset in $file"
    done
    check_no_model_files "$file"
}

find_android_tool() {
    local tool=$1 sdk=${ANDROID_SDK_ROOT:-${ANDROID_HOME:-}}
    if command -v "$tool" >/dev/null 2>&1; then
        command -v "$tool"
        return
    fi
    [[ -n $sdk && -d $sdk/build-tools ]] || die "Android SDK build-tools not found; set ANDROID_SDK_ROOT"
    local candidate
    candidate=$(find "$sdk/build-tools" -maxdepth 2 -type f -name "$tool" 2>/dev/null | sort -V | tail -n 1)
    [[ -n $candidate ]] || die "$tool not found in $sdk/build-tools"
    printf '%s\n' "$candidate"
}

check_apk() {
    local apk=$1 version=$2 expected_code=$3 apksigner aapt2 badging permissions entries
    expected_code=${expected_code:-$(version_code "$version")}
    [[ -f $apk ]] || die "missing APK: $apk"
    check_no_model_files "$apk"

    entries=$(archive_entries "$apk")
    for asset in "${required_license_assets[@]}"; do
        grep -qx "assets/licenses/$asset" <<<"$entries" || die "missing notice asset in APK: assets/licenses/$asset"
    done
    grep -qx 'lib/arm64-v8a/libsift_mobile_ffi.so' <<<"$entries" || die "missing arm64 JNI library in APK"
    if grep -Eq '^lib/(armeabi|x86)' <<<"$entries"; then
        die "non-arm64 ABI library in APK"
    fi

    apksigner=$(find_android_tool apksigner)
    aapt2=$(find_android_tool aapt2)
    "$apksigner" verify --print-certs "$apk" >/dev/null || die "APK signature verification failed: $apk"

    badging=$("$aapt2" dump badging "$apk") || die "aapt2 could not read $apk"
    grep -Fq "package: name='$app_id' versionCode='$expected_code' versionName='$version'" <<<"$badging" \
        || die "APK package or version mismatch; expected $app_id $version ($expected_code)"
    grep -Fq "native-code: 'arm64-v8a'" <<<"$badging" || die "APK native-code is not arm64-v8a only"
    if grep -Eq "^native-code: .*'(armeabi|x86)" <<<"$badging"; then
        die "APK contains a non-arm64 ABI"
    fi

    permissions=$("$aapt2" dump permissions "$apk") || die "aapt2 could not read APK permissions"
    if grep -Fq "android.permission.INTERNET" <<<"$permissions"; then
        die "APK declares android.permission.INTERNET"
    fi
}

verify_release() {
    local artifacts=$1 version=$2 require_apk=$3
    local expected=(
        "sift-$version-x86_64-unknown-linux-gnu.tar.gz"
        "sift-$version-aarch64-unknown-linux-gnu.tar.gz"
        "sift-$version-aarch64-apple-darwin.tar.gz"
        "sift-$version-x86_64-pc-windows-msvc.zip"
    )
    local apk="sift-android-$version-arm64.apk" platform file
    [[ -d $artifacts ]] || die "artifacts directory not found: $artifacts"

    platform=$(version_code "$version")

    for file in "${expected[@]}"; do
        case "$file" in
            *.zip) check_archive "$artifacts/$file" 'sift\.exe' ;;
            *) check_archive "$artifacts/$file" 'sift' ;;
        esac
    done

    if [[ $require_apk == 1 ]]; then
        check_apk "$artifacts/$apk" "$version" "$platform"
    elif [[ -f "$artifacts/$apk" ]]; then
        check_apk "$artifacts/$apk" "$version" "$platform"
    fi
    echo "release artifacts verified for $version"
}

self_test() {
    local version=1.2.3 tmp good bad failed=0 script
    script="$(cd "$(dirname "$0")" && pwd)/$(basename "$0")"
    tmp=$(mktemp -d)
    self_test_tmp=$tmp
    trap 'rm -rf "$self_test_tmp"' EXIT
    good="$tmp/good"
    mkdir -p "$good"
    make_unix_archive() {
        local target=$1 file=$2 stage
        stage=$(mktemp -d "$tmp/stage.XXXXXX")
        mkdir -p "$stage/sift-$version-$target"
        mkdir -p "$stage/sift-$version-$target/licenses"
        for asset in "${required_license_assets[@]}"; do
            printf 'notice\n' > "$stage/sift-$version-$target/licenses/$asset"
        done
        printf '#!/bin/sh\n' > "$stage/sift-$version-$target/sift"
        printf 'license\n' > "$stage/sift-$version-$target/LICENSE"
        printf 'notices\n' > "$stage/sift-$version-$target/ACKNOWLEDGEMENTS.md"
        tar -C "$stage" -czf "$file" "sift-$version-$target"
    }
    make_windows_archive() {
        local file=$1 stage
        stage=$(mktemp -d "$tmp/stage.XXXXXX")
        mkdir -p "$stage/sift-$version-x86_64-pc-windows-msvc/licenses"
        for asset in "${required_license_assets[@]}"; do
            printf 'notice\n' > "$stage/sift-$version-x86_64-pc-windows-msvc/licenses/$asset"
        done
        printf 'bin\n' > "$stage/sift-$version-x86_64-pc-windows-msvc/sift.exe"
        printf 'license\n' > "$stage/sift-$version-x86_64-pc-windows-msvc/LICENSE"
        printf 'notices\n' > "$stage/sift-$version-x86_64-pc-windows-msvc/ACKNOWLEDGEMENTS.md"
        (cd "$stage" && zip -qr "$file" "sift-$version-x86_64-pc-windows-msvc")
    }
    make_unix_archive x86_64-unknown-linux-gnu "$good/sift-$version-x86_64-unknown-linux-gnu.tar.gz"
    make_unix_archive aarch64-unknown-linux-gnu "$good/sift-$version-aarch64-unknown-linux-gnu.tar.gz"
    make_unix_archive aarch64-apple-darwin "$good/sift-$version-aarch64-apple-darwin.tar.gz"
    make_windows_archive "$good/sift-$version-x86_64-pc-windows-msvc.zip"
    if ! "$script" --version "$version" --artifacts "$good" >/dev/null 2>&1; then
        echo "self-test FAIL: rejected valid release archives" >&2
        failed=1
    fi

    bad="$tmp/bad"
    cp -a "$good" "$bad"
    stage=$(mktemp -d "$tmp/stage.XXXXXX")
    mkdir -p "$stage/sift-$version-x86_64-unknown-linux-gnu/assets/models" "$stage/sift-$version-x86_64-unknown-linux-gnu/licenses"
    for asset in "${required_license_assets[@]}"; do
        printf 'notice\n' > "$stage/sift-$version-x86_64-unknown-linux-gnu/licenses/$asset"
    done
    printf 'weights\n' > "$stage/sift-$version-x86_64-unknown-linux-gnu/assets/models/mobileclip2_s2.onnx"
    printf '#!/bin/sh\n' > "$stage/sift-$version-x86_64-unknown-linux-gnu/sift"
    printf 'license\n' > "$stage/sift-$version-x86_64-unknown-linux-gnu/LICENSE"
    printf 'notices\n' > "$stage/sift-$version-x86_64-unknown-linux-gnu/ACKNOWLEDGEMENTS.md"
    tar -C "$stage" -czf "$bad/sift-$version-x86_64-unknown-linux-gnu.tar.gz" "sift-$version-x86_64-unknown-linux-gnu"
    if "$script" --version "$version" --artifacts "$bad" >/dev/null 2>&1; then
        echo "self-test FAIL: accepted a release archive containing a model file" >&2
        failed=1
    fi

    rm -rf "$bad"
    cp -a "$good" "$bad"
    stage=$(mktemp -d "$tmp/stage.XXXXXX")
    mkdir -p "$stage/sift-$version-x86_64-pc-windows-msvc/licenses"
    for asset in "${required_license_assets[@]}"; do
        printf 'notice\n' > "$stage/sift-$version-x86_64-pc-windows-msvc/licenses/$asset"
    done
    printf 'bin\n' > "$stage/sift-$version-x86_64-pc-windows-msvc/sift.exe"
    printf 'license\n' > "$stage/sift-$version-x86_64-pc-windows-msvc/LICENSE"
    printf 'weights\n' > "$stage/sift-$version-x86_64-pc-windows-msvc/mobileclip2_s2.onnx"
    (cd "$stage" && zip -qr "$bad/sift-$version-x86_64-pc-windows-msvc.zip" "sift-$version-x86_64-pc-windows-msvc")
    if "$script" --version "$version" --artifacts "$bad" >/dev/null 2>&1; then
        echo "self-test FAIL: accepted a Windows archive containing a model file" >&2
        failed=1
    fi

    rm -rf "$bad"
    cp -a "$good" "$bad"
    stage=$(mktemp -d "$tmp/stage.XXXXXX")
    mkdir -p "$stage/sift-$version-x86_64-unknown-linux-gnu/licenses"
    for asset in "${required_license_assets[@]}"; do
        printf 'notice\n' > "$stage/sift-$version-x86_64-unknown-linux-gnu/licenses/$asset"
    done
    printf '#!/bin/sh\n' > "$stage/sift-$version-x86_64-unknown-linux-gnu/sift"
    printf 'license\n' > "$stage/sift-$version-x86_64-unknown-linux-gnu/LICENSE"
    tar -C "$stage" -czf "$bad/sift-$version-x86_64-unknown-linux-gnu.tar.gz" "sift-$version-x86_64-unknown-linux-gnu"
    if "$script" --version "$version" --artifacts "$bad" >/dev/null 2>&1; then
        echo "self-test FAIL: accepted a release archive without notices" >&2
        failed=1
    fi

    fakebin="$tmp/bin"
    mkdir -p "$fakebin"
    cat > "$fakebin/apksigner" <<'FAKE'
#!/bin/sh
exit 0
FAKE
    cat > "$fakebin/aapt2" <<'FAKE'
#!/bin/sh
set -eu
[ "$1" = "dump" ] || exit 1
case "$2" in
    badging)
        printf "package: name='app.sift.android' versionCode='1002003' versionName='1.2.3' compileSdkVersion='37'\n"
        printf "native-code: 'arm64-v8a'\n"
        ;;
    permissions)
        if [ "${FAKE_INTERNET:-0}" = "1" ]; then
            printf "uses-permission: android.permission.INTERNET\n"
        fi
        ;;
    *) exit 1 ;;
esac
FAKE
    chmod +x "$fakebin/apksigner" "$fakebin/aapt2"
    make_fake_apk() {
        local out=$1 extra=${2:-} stage
        stage=$(mktemp -d "$tmp/apk.XXXXXX")
        mkdir -p "$stage/assets/licenses" "$stage/lib/arm64-v8a"
        for asset in "${required_license_assets[@]}"; do
            printf 'notice\n' > "$stage/assets/licenses/$asset"
        done
        printf 'manifest\n' > "$stage/AndroidManifest.xml"
        printf 'dex\n' > "$stage/classes.dex"
        printf 'so\n' > "$stage/lib/arm64-v8a/libsift_mobile_ffi.so"
        if [ "$extra" = "model" ]; then
            mkdir -p "$stage/assets/models"
            printf 'weights\n' > "$stage/assets/models/mobileclip2_s2.onnx"
        fi
        if [ "$extra" = "abi" ]; then
            mkdir -p "$stage/lib/x86_64"
            printf 'so\n' > "$stage/lib/x86_64/libbad.so"
        fi
        (cd "$stage" && zip -qr "$out" .)
    }
    apk_good="$tmp/apk-good"
    cp -a "$good" "$apk_good"
    make_fake_apk "$apk_good/sift-android-$version-arm64.apk"
    if ! PATH="$fakebin:$PATH" "$script" --version "$version" --artifacts "$apk_good" --require-apk >/dev/null 2>&1; then
        echo "self-test FAIL: rejected valid APK" >&2
        failed=1
    fi
    if FAKE_INTERNET=1 PATH="$fakebin:$PATH" "$script" --version "$version" --artifacts "$apk_good" --require-apk >/dev/null 2>&1; then
        echo "self-test FAIL: accepted an APK with INTERNET permission" >&2
        failed=1
    fi
    apk_bad="$tmp/apk-bad"
    cp -a "$good" "$apk_bad"
    make_fake_apk "$apk_bad/sift-android-$version-arm64.apk" model
    if PATH="$fakebin:$PATH" "$script" --version "$version" --artifacts "$apk_bad" --require-apk >/dev/null 2>&1; then
        echo "self-test FAIL: accepted an APK containing a model file" >&2
        failed=1
    fi
    rm -rf "$apk_bad"
    cp -a "$good" "$apk_bad"
    make_fake_apk "$apk_bad/sift-android-$version-arm64.apk" abi
    if PATH="$fakebin:$PATH" "$script" --version "$version" --artifacts "$apk_bad" --require-apk >/dev/null 2>&1; then
        echo "self-test FAIL: accepted an APK with a non-arm64 ABI" >&2
        failed=1
    fi

    if (( failed != 0 )); then
        exit 1
    fi
    echo "release artifact self-test passed"
}

mode=verify
artifacts= version= require_apk=0
while (($#)); do
    case "$1" in
        --self-test) mode=self-test ;;
        --artifacts) artifacts=${2:?missing value for --artifacts}; shift ;;
        --version) version=${2:?missing value for --version}; shift ;;
        --require-apk) require_apk=1 ;;
        -h|--help)
            echo "usage: $0 --self-test | --version VERSION --artifacts DIR [--require-apk]"
            exit 0
            ;;
        *) die "unknown argument: $1" ;;
    esac
    shift
done

if [[ $mode == self-test ]]; then
    self_test
else
    [[ -n $version && -n $artifacts ]] || die "--version and --artifacts are required"
    verify_release "$artifacts" "$version" "$require_apk"
fi
