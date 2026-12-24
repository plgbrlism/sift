#!/usr/bin/env bash
# build release and install the sift binary (Linux/macOS)
set -euo pipefail

usage() {
    cat <<'EOF'
usage: install.sh [--prefix DIR]
  --prefix DIR   install root (default: /usr/local if writable, else ~/.local)
  PREFIX=DIR also accepted
EOF
}

prefix="${PREFIX:-}"
while [ "$#" -gt 0 ]; do
    case "$1" in
        --prefix)
            [ "$#" -ge 2 ] || { usage >&2; exit 2; }
            prefix="$2"
            shift 2
            ;;
        --prefix=*)
            prefix="${1#*=}"
            shift
            ;;
        -h|--help)
            usage
            exit 0
            ;;
        *)
            prefix="$1"
            shift
            ;;
    esac
done

repo="$(cd "$(dirname "$0")" && pwd)"
cd "$repo"

command -v cargo >/dev/null 2>&1 || { echo "error: cargo not found; install Rust from https://rustup.rs" >&2; exit 1; }

if [ -z "$prefix" ]; then
    if [ -w /usr/local/bin ] 2>/dev/null || [ "$(id -u)" = 0 ]; then
        prefix="/usr/local"
    else
        prefix="$HOME/.local"
    fi
fi

if [ "$(id -u)" = 0 ]; then
    if [ -n "${SUDO_USER:-}" ]; then
        # cargo/rustup live in the invoking user's home, not root's
        sudo -H -u "$SUDO_USER" cargo build --release
    else
        cargo build --release
    fi
else
    cargo build --release
fi

bin_dir="$prefix/bin"
if [ "$(id -u)" = 0 ]; then
    install -d "$bin_dir"
    install -m 755 target/release/sift "$bin_dir/sift"
else
    if mkdir -p "$bin_dir" 2>/dev/null && [ -w "$bin_dir" ]; then
        install -m 755 target/release/sift "$bin_dir/sift"
    else
        sudo install -d "$bin_dir"
        sudo install -m 755 target/release/sift "$bin_dir/sift"
    fi
fi

echo "installed sift to $bin_dir/sift"
case ":$PATH:" in
    *":$bin_dir:"*) ;;
    *) echo "note: add $bin_dir to PATH" ;;
esac

for tool in ffmpeg ffprobe; do
    if command -v "$tool" >/dev/null 2>&1; then
        echo "dependency ok: $tool"
    else
        echo "warning: $tool not found; video features need it (install ffmpeg / ffprobe)" >&2
    fi
done
if command -v pkg-config >/dev/null 2>&1 && pkg-config --exists libheif 2>/dev/null; then
    echo "optional dependency ok: libheif"
else
    echo "note: libheif not found; HEIC/HEIF/AVIF decoding disabled (optional)"
fi
echo "run 'sift doctor' after setup to verify tools, models and drives"
