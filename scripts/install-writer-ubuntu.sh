#!/bin/sh
# Build Sloth Writer and install it for the current Ubuntu user.
set -eu

if [ -r /etc/os-release ]; then
    . /etc/os-release
fi
case "${ID:-} ${ID_LIKE:-}" in
    *ubuntu*|*debian*) ;;
    *)
        echo "This installer is for Ubuntu (or a compatible Debian system)." >&2
        exit 1
        ;;
esac

cd "$(dirname "$0")/.."

if ! command -v cargo >/dev/null 2>&1; then
    echo "Rust/Cargo is required. Install it from https://rustup.rs/ and run this again." >&2
    exit 1
fi

if [ "$(id -u)" -ne 0 ] && command -v sudo >/dev/null 2>&1; then
    echo "Installing Ubuntu build dependencies..."
    sudo apt-get update
    sudo apt-get install -y --no-install-recommends \
        build-essential pkg-config \
        libxkbcommon-dev libwayland-dev libx11-dev libxcursor-dev \
        libxrandr-dev libxi-dev libgl1-mesa-dev libfontconfig1-dev \
        desktop-file-utils
fi

echo "Building Sloth Writer..."
cargo build --release --locked -p sloth-writer

bin="$HOME/.local/bin"
data="${XDG_DATA_HOME:-$HOME/.local/share}"
icon="$data/icons/hicolor/512x512/apps/sloth-writer.png"
desktop="$data/applications/sloth-writer.desktop"

mkdir -p "$bin" "$(dirname "$icon")" "$(dirname "$desktop")"
install -m 755 target/release/sloth-writer "$bin/sloth-writer"
install -m 644 writer/icons/icon-512.png "$icon"
install -m 644 writer/packaging/linux/sloth-writer.desktop "$desktop"

if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "$data/applications" 2>/dev/null || true
fi

echo "Sloth Writer is installed: find it in your applications menu, or run sloth-writer."
case ":$PATH:" in
    *":$bin:"*) ;;
    *) echo "(Add $bin to your PATH to run it by name.)" ;;
esac
