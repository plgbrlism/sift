#!/usr/bin/env bash
# Require a truthful gate table and compatibility notes in a 1.0 changelog section.
set -euo pipefail

version=${1:?usage: check-release-notes.sh VERSION CHANGELOG}
changelog=${2:-CHANGELOG.md}
all_gates=(G-NDK G-FFI G-STORAGE G-ONNX G-USEARCH G-DECODE G-VIDEO G-FDROID G-LICENSE G-MEMORY G-DEVICE)
required_gates=(G-NDK G-FFI G-STORAGE G-ONNX G-USEARCH G-VIDEO G-LICENSE G-MEMORY G-DEVICE)

[[ $version =~ ^([0-9]+)\.[0-9]+\.[0-9]+$ ]] || { echo "invalid version: $version" >&2; exit 1; }
major=${BASH_REMATCH[1]}
if (( 10#$major < 1 )); then
    exit 0
fi

[[ -f $changelog ]] || { echo "changelog not found: $changelog" >&2; exit 1; }
section=$(awk -v ver="$version" '
  index($0, "## [" ver "]") == 1 { found=1; next }
  found && /^## \[/ { exit }
  found { print }
' "$changelog")
[[ -n $section ]] || { echo "$changelog has no section for $version" >&2; exit 1; }

grep -q '^### Compatibility' <<<"$section" || { echo "$changelog $version section has no Compatibility section" >&2; exit 1; }
grep -q '^### Release gates' <<<"$section" || { echo "$changelog $version section has no Release gates section" >&2; exit 1; }

for gate in "${all_gates[@]}"; do
    grep -Eq "^[[:space:]]*- $gate: (Passed|Unpassed|Blocked)" <<<"$section" \
        || { echo "$changelog $version section has no status for $gate" >&2; exit 1; }
done

for gate in "${required_gates[@]}"; do
    grep -Eq "^[[:space:]]*- $gate: Passed [0-9]{4}-[0-9]{2}-[0-9]{2}" <<<"$section" \
        || { echo "required gate $gate is not Passed with a date for $version" >&2; exit 1; }
done

echo "release notes verified for $version"
