#!/usr/bin/env bash
# Release sift: bump the version, refresh crates, publish to crates.io,
# push origin and tag.
#
# usage: scripts/release.sh [patch|minor|major|X.Y.Z] [--skip-update] [--skip-publish] [--dry-run]
#
#   patch|minor|major  bump level (default: patch)
#   X.Y.Z              explicit version
#   --skip-update      do not run `cargo update` (only sync the lockfile version)
#   --skip-publish     do not publish to crates.io
#   --dry-run          resolve the next version and print it, change nothing
set -euo pipefail

BRANCH=main
REMOTE=origin

bump=patch
explicit=
skip_update=0
skip_publish=0
dry_run=0

for arg in "$@"; do
  case "$arg" in
    patch|minor|major) bump=$arg ;;
    --skip-update) skip_update=1 ;;
    --skip-publish) skip_publish=1 ;;
    --dry-run) dry_run=1 ;;
    [0-9]*.[0-9]*.[0-9]*) explicit=$arg ;;
    *) echo "unknown argument: $arg" >&2; exit 2 ;;
  esac
done

cd "$(git rev-parse --show-toplevel)"

git remote get-url "$REMOTE" >/dev/null 2>&1 \
  || { echo "remote '$REMOTE' not found" >&2; exit 1; }

# --- preflight ---------------------------------------------------------------
branch=$(git symbolic-ref --short HEAD)
[[ $branch == "$BRANCH" ]] || { echo "must be on '$BRANCH' (currently '$branch')" >&2; exit 1; }
[[ -z $(git status --porcelain) ]] || { echo "working tree not clean" >&2; exit 1; }

git fetch --all --tags --quiet

# --- resolve next version ----------------------------------------------------
current=$(grep -m1 '^version = ' Cargo.toml | sed -E 's/.*"(.*)".*/\1/')
if [[ -n $explicit ]]; then
  next=$explicit
else
  IFS=. read -r major minor patch <<<"$current"
  case "$bump" in
    patch) next="$major.$minor.$((patch + 1))" ;;
    minor) next="$major.$((minor + 1)).0" ;;
    major) next="$((major + 1)).0.0" ;;
  esac
fi

echo "==> sift $current -> $next"
if [[ $dry_run -eq 1 ]]; then
  echo "    (dry run: nothing changed)"
  [[ $skip_publish -eq 1 ]] || echo "    would publish $next to crates.io"
  exit 0
fi

# --- bump + update crates ----------------------------------------------------
tmp="$(mktemp)"
awk -v ver="$next" 'BEGIN{done=0} /^version = "/ && !done {sub(/^version = "[^"]*"/, "version = \"" ver "\""); done=1} {print}' Cargo.toml > "$tmp"
mv "$tmp" Cargo.toml
tmp="$(mktemp)"
sed -E "s/(sift-core = \{ path = \"\.\.\/sift-core\", version = \")[^\"]*(\" \})/\1${next}\2/" crates/sift-cli/Cargo.toml > "$tmp"
mv "$tmp" crates/sift-cli/Cargo.toml
if [[ $skip_update -eq 1 ]]; then
  cargo update -w
else
  cargo update
fi

# --- gate --------------------------------------------------------------------
if ! cargo fmt --check || ! cargo clippy --all-targets -- -D warnings || ! cargo test; then
  echo "checks failed; rolling back the bump" >&2
  git checkout -- Cargo.toml Cargo.lock crates/sift-cli/Cargo.toml
  exit 1
fi

# --- commit (must precede publish: cargo publish refuses a dirty tree) -------
prev_head=$(git rev-parse HEAD)
git add Cargo.toml Cargo.lock crates/sift-cli/Cargo.toml
git commit -m "release: bump to version $next"

# --- publish to crates.io (from the committed tree; before any push) ---------
if [[ $skip_publish -eq 1 ]]; then
  echo "    (skip: crates.io publish)"
else
  publish_out=$(cargo publish --workspace 2>&1) && publish_ok=1 || publish_ok=0
  if [[ $publish_ok -eq 1 ]]; then
    echo "$publish_out" | tail -3
  elif printf '%s\n' "$publish_out" | grep -qiE "already (exists|uploaded)"; then
    echo "    crates.io already has $next; continuing" >&2
  else
    printf '%s\n' "$publish_out" >&2
    echo "cargo publish failed; rolling back the bump commit" >&2
    git reset --hard "$prev_head"
    exit 1
  fi
fi

# --- push --------------------------------------------------------------------
git tag -a "$next" -m "release $next"
git push "$REMOTE" "$BRANCH"
git push "$REMOTE" "refs/tags/$next"

echo "==> released $next"
echo "    crates.io: $next"
echo "    $(git rev-parse --short HEAD)  ($REMOTE/$BRANCH)"
