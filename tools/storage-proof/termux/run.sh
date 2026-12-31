#!/bin/sh
set -eu

# Run inside Termux. Shared storage can be mounted noexec, so copy the probe
# binary into Termux private home before executing it.
#
# Usage: run.sh <shared-root> <probe-binary-on-shared-storage> [result-file]

ROOT=${1:?usage: run.sh <shared-root> <probe-binary> [result-file]}
SRC_BIN=${2:?usage: run.sh <shared-root> <probe-binary> [result-file]}
RESULT=${3:-"$ROOT/results/termux-peer.json"}
BIN_DIR="$HOME/.local/bin"
CACHE_DIR="$HOME/.cache/sift-storage-proof"

mkdir -p "$BIN_DIR" "$CACHE_DIR" "$ROOT/results"
cp "$SRC_BIN" "$BIN_DIR/probe"
chmod 700 "$BIN_DIR/probe"

exec "$BIN_DIR/probe" peer \
    --root "$ROOT" \
    --local-cache "$CACHE_DIR" \
    --result "$RESULT" \
    --timeout-sec 900
