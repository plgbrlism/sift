#!/usr/bin/env bash
# Release sift: bump versions, run gates, push a tag, verify CI and the draft
# release, publish crates, then publish the GitHub release with changelog notes.
#
# usage: scripts/release.sh [patch|minor|major|X.Y.Z] [--dry-run]
#        scripts/release.sh X.Y.Z --resume
set -euo pipefail

BRANCH=main
REMOTE=origin
CORE_PKG=sift-media-core
CLI_PKG=sift-media

bump=patch
explicit=
dry_run=0
resume=0

for arg in "$@"; do
  case "$arg" in
    patch|minor|major) bump=$arg ;;
    --dry-run) dry_run=1 ;;
    --resume) resume=1 ;;
    [0-9]*.[0-9]*.[0-9]*) explicit=$arg ;;
    *) echo "unknown argument: $arg" >&2; exit 2 ;;
  esac
done
if [[ $resume -eq 1 && -z $explicit ]]; then
  echo "--resume needs an explicit version" >&2
  exit 2
fi

cd "$(git rev-parse --show-toplevel)"

if [[ $(git symbolic-ref --short HEAD) != "$BRANCH" ]]; then
  echo "must be on '$BRANCH'" >&2
  exit 1
fi
[[ -z $(git status --porcelain) ]] || { echo "working tree not clean" >&2; exit 1; }
git remote get-url "$REMOTE" >/dev/null 2>&1 || { echo "remote '$REMOTE' not found" >&2; exit 1; }
command -v cargo >/dev/null 2>&1 || { echo "cargo not found" >&2; exit 1; }
command -v gh >/dev/null 2>&1 || { echo "gh not found" >&2; exit 1; }
command -v curl >/dev/null 2>&1 || { echo "curl not found" >&2; exit 1; }
gh auth status >/dev/null 2>&1 || { echo "gh is not authenticated" >&2; exit 1; }
cargo owner --list "$CLI_PKG" >/dev/null 2>&1 || { echo "cargo credentials cannot manage $CLI_PKG" >&2; exit 1; }

git fetch --all --tags --quiet

current=$(awk -F'"' '/^version = "/ {print $2; exit}' Cargo.toml)
[[ $current =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "invalid current version: $current" >&2; exit 1; }

version_gt() {
  local a=$1 b=$2
  IFS=. read -r a1 a2 a3 <<<"$a"
  IFS=. read -r b1 b2 b3 <<<"$b"
  ((10#$a1 > 10#$b1)) && return 0
  ((10#$a1 < 10#$b1)) && return 1
  ((10#$a2 > 10#$b2)) && return 0
  ((10#$a2 < 10#$b2)) && return 1
  ((10#$a3 > 10#$b3))
}

if [[ -n $explicit ]]; then
  [[ $explicit =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "invalid version: $explicit" >&2; exit 2; }
  next=$explicit
  if version_gt "$current" "$next"; then
    echo "next version $next is older than $current" >&2
    exit 1
  fi
else
  IFS=. read -r major minor patch <<<"$current"
  case "$bump" in
    patch) next="$major.$minor.$((patch + 1))" ;;
    minor) next="$major.$((minor + 1)).0" ;;
    major) next="$((major + 1)).0.0" ;;
  esac
fi

tag="v$next"
if [[ $resume -eq 1 ]]; then
  git rev-parse -q --verify "refs/tags/$tag" >/dev/null || { echo "tag $tag does not exist" >&2; exit 1; }
else
  if git rev-parse -q --verify "refs/tags/$tag" >/dev/null; then
    echo "tag $tag already exists" >&2
    exit 1
  fi
  if git ls-remote --exit-code --tags "$REMOTE" "refs/tags/$tag" >/dev/null 2>&1; then
    echo "remote tag $tag already exists" >&2
    exit 1
  fi
fi
grep -q "^## \[$next\]" CHANGELOG.md || { echo "CHANGELOG.md has no section for $next" >&2; exit 1; }

bash scripts/check-release-notes.sh "$next" CHANGELOG.md

echo "==> sift $current -> $next"
if [[ $dry_run -eq 1 ]]; then
  echo "    (dry run: nothing changed)"
  exit 0
fi

prev_head=$(git rev-parse HEAD)

if [[ $resume -eq 0 ]]; then
has_android=0
if [[ -f android/app/build.gradle.kts ]]; then
  has_android=1
fi
has_ffi=0
if [[ -f crates/sift-mobile-ffi/Cargo.toml ]]; then
  has_ffi=1
fi

bump_files() {
  if [[ $next != "$current" ]]; then
    local tmp
    tmp=$(mktemp)
    awk -v ver="$next" 'BEGIN{done=0} /^version = "/ && !done {sub(/^version = "[^"]*"/, "version = \"" ver "\""); done=1} {print}' Cargo.toml > "$tmp"
    mv "$tmp" Cargo.toml
    perl -pi -e "s/(^$CORE_PKG = \\{ path = \"\\.\\.\\/$CORE_PKG\", version = \")[^\"]*(\" \\})/\${1}$next\${2}/" "crates/$CLI_PKG/Cargo.toml"
    if [[ $has_android -eq 1 ]]; then
      perl -pi -e "s/^(\s*versionName = \")[^\"]*(\")/\${1}$next\${2}/" android/app/build.gradle.kts
    fi
    if [[ $has_ffi -eq 1 ]]; then
      perl -pi -e "s/(sift-media-core = \\{ path = \"\.\.\\/sift-media-core\", version = \")[^\"]*(\")/\${1}$next\${2}/" crates/sift-mobile-ffi/Cargo.toml
    fi
  fi
  perl -pi -e "s/\"cli_version\": \"[^\"]+\"/\"cli_version\": \"$next\"/" docs/07-cli-and-config.md
  cargo update -w --quiet
  ./scripts/gen_cli_docs.sh >/dev/null
}

rollback_worktree() {
  local files=(Cargo.toml Cargo.lock "crates/$CLI_PKG/Cargo.toml" docs/07-cli-and-config.md docs/generated)
  if [[ $has_android -eq 1 ]]; then
    files+=(android/app/build.gradle.kts)
  fi
  if [[ $has_ffi -eq 1 ]]; then
    files+=(crates/sift-mobile-ffi/Cargo.toml)
  fi
  git checkout -- "${files[@]}"
}

bump_files
if ! (
  cargo fmt --all --check &&
  cargo clippy --locked --all-targets -- -D warnings &&
  cargo test --locked &&
  cargo build --release --locked &&
  ./scripts/gen_cli_docs.sh --check
); then
  echo "checks failed; rolling back the bump" >&2
  rollback_worktree
  exit 1
fi

if [[ -n $(git status --porcelain) ]]; then
  files=(Cargo.toml Cargo.lock "crates/$CLI_PKG/Cargo.toml" docs/07-cli-and-config.md docs/generated)
  if [[ $has_android -eq 1 ]]; then
    files+=(android/app/build.gradle.kts)
  fi
  if [[ $has_ffi -eq 1 ]]; then
    files+=(crates/sift-mobile-ffi/Cargo.toml)
  fi
  git add "${files[@]}"
  git commit -m "release: v$next"
fi

if ! cargo publish --workspace --dry-run --locked; then
  echo "publish dry-run failed; rolling back the release commit" >&2
  git reset --hard "$prev_head"
  exit 1
fi

git tag -a "$tag" -m "release $tag"
git push "$REMOTE" "$BRANCH"
git push "$REMOTE" "refs/tags/$tag"
fi

sha=$(git rev-parse "$tag^{commit}")
wait_run() {
  local workflow=$1 id status conclusion
  for _ in $(seq 1 240); do
    if ! id=$(gh run list --workflow "$workflow" --commit "$sha" --limit 1 --json databaseId --jq '.[0].databaseId // empty' 2>/dev/null); then
      sleep 10
      continue
    fi
    if [[ -n $id ]]; then
      if ! IFS=$'\t' read -r status conclusion < <(gh run view "$id" --json status,conclusion --jq '[.status, .conclusion] | @tsv' 2>/dev/null); then
        sleep 10
        continue
      fi
      if [[ $status == completed ]]; then
        if [[ $conclusion == success ]]; then
          echo "    $workflow passed"
          return 0
        fi
        echo "$workflow failed (run $id)" >&2
        return 1
      fi
    fi
    sleep 10
  done
  echo "$workflow timed out" >&2
  return 1
}

gh_retry() {
  local out
  for _ in $(seq 1 12); do
    if out=$(gh "$@" 2>/dev/null); then
      printf '%s\n' "$out"
      return 0
    fi
    sleep 5
  done
  return 1
}

echo "==> waiting for CI and draft release"
wait_run ci.yml
wait_run release.yml

assets=$(gh_retry release view "$tag" --json assets --jq '.assets[].name')
for asset in \
  "sift-$next-x86_64-unknown-linux-gnu.tar.gz" \
  "sift-$next-aarch64-unknown-linux-gnu.tar.gz" \
  "sift-$next-aarch64-apple-darwin.tar.gz" \
  "sift-$next-x86_64-pc-windows-msvc.zip" \
  "sift-android-$next-arm64.apk" \
  SHA256SUMS \
  SHA256SUMS.sigstore.json; do
  grep -Fxq "$asset" <<<"$assets" || { echo "draft release is missing $asset" >&2; exit 1; }
done

crate_exists() {
  local pkg=$1
  curl -A "sift-release-$next" -fsS -o /dev/null "https://crates.io/api/v1/crates/$pkg/$next" 2>/dev/null
}

wait_crate() {
  local pkg=$1
  for _ in $(seq 1 60); do
    crate_exists "$pkg" && return 0
    sleep 10
  done
  echo "$pkg $next did not appear on crates.io" >&2
  return 1
}

publish_crate() {
  local pkg=$1 out
  if crate_exists "$pkg"; then
    echo "    $pkg $next already published; continuing"
    return 0
  fi
  if out=$(cargo publish --locked -p "$pkg" 2>&1); then
    echo "    published $pkg $next"
  elif grep -qiE 'already (exists|uploaded)' <<<"$out"; then
    echo "    $pkg $next already published; continuing"
  else
    printf '%s\n' "$out" >&2
    echo "failed to publish $pkg $next; release $tag remains a draft" >&2
    return 1
  fi
  wait_crate "$pkg"
}

echo "==> publishing crates"
publish_crate "$CORE_PKG"
publish_crate "$CLI_PKG"

notes=$(mktemp)
trap 'rm -f "$notes"' EXIT
awk -v ver="$next" '
  index($0, "## [" ver "]") == 1 { found=1; next }
  found && /^## \[/ { exit }
  found { print }
' CHANGELOG.md > "$notes"
[[ -s $notes ]] || { echo "empty release notes for $next" >&2; exit 1; }

echo "==> publishing GitHub release"
gh release edit "$tag" --draft=false --title "$tag" --notes-file "$notes"
gh_retry release view "$tag" --json url --jq '.url'

echo "==> released $tag"
echo "    https://crates.io/crates/$CLI_PKG/$next"
echo "    https://crates.io/crates/$CORE_PKG/$next"
