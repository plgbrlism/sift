#!/usr/bin/env bash
# Build a release archive for this host (Linux/macOS).
set -euo pipefail

cd "$(cd "$(dirname "$0")/.." && pwd)"
command -v cargo >/dev/null 2>&1 || { echo "error: cargo not found" >&2; exit 1; }

cargo build --release
version="$(awk -F'"' '/^version = "/ {print $2; exit}' Cargo.toml)"
target="$(rustc -vV | awk '/^host: / {print $2}')"
bin="target/release/sift"
[ -x "$bin" ] || { echo "error: $bin not found" >&2; exit 1; }

dist="$PWD/dist"
mkdir -p "$dist"
stage="$(mktemp -d)"
trap 'rm -rf "$stage"' EXIT
bundle="$stage/sift-$version-$target"
mkdir -p "$bundle"
cp "$bin" "$bundle/sift"
cp README.md LICENSE THIRD_PARTY_LICENSES.md install.sh install.ps1 "$bundle/"
chmod 755 "$bundle/sift" "$bundle/install.sh"
tar -C "$stage" -czf "$dist/sift-$version-$target.tar.gz" "sift-$version-$target"
(cd "$dist" && shasum -a 256 "sift-$version-$target.tar.gz" > "sift-$version-$target.tar.gz.sha256" 2>/dev/null \
    || sha256sum "sift-$version-$target.tar.gz" > "sift-$version-$target.tar.gz.sha256")
echo "wrote $dist/sift-$version-$target.tar.gz"
