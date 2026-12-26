#!/usr/bin/env sh
# Regenerate shell completions and man pages from the clap CLI definition.
set -eu
cd "$(dirname "$0")/.."
exec cargo run --locked --example gen_cli_docs -- "$@"
