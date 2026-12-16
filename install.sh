#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "$0")" && pwd)"
IMAGE="localhost/urlsesam-builder:f45"
SET_DEFAULT=0

for arg in "$@"; do
    case "$arg" in
        --set-default)
            SET_DEFAULT=1
            ;;
        -h|--help)
            echo "Usage: $0 [--set-default]"
            exit 0
            ;;
        *)
            echo "Unknown option: $arg" >&2
            exit 2
            ;;
    esac
done

if ! podman image exists "$IMAGE"; then
    echo "==> Building $IMAGE in Podman"
    podman build -t "$IMAGE" -f "$ROOT/Containerfile" "$ROOT"
fi

echo "==> Checking formatting, clippy, unit tests, and building release binaries in Podman"
podman run --rm \
    -v "$ROOT:/src:Z" \
    -v urlsesam-cargo-home:/cargo \
    -v urlsesam-target:/target \
    -e CARGO_HOME=/cargo \
    -e CARGO_TARGET_DIR=/target \
    -w /src \
    "$IMAGE" \
    bash -lc 'cargo fmt --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace && cargo build --workspace --release'

echo "==> Installing binaries to ~/.local/bin"
mkdir -p "$HOME/.local/bin"
for bin in urlsesam urlsesam-app; do
    podman run --rm -v urlsesam-target:/target:ro "$IMAGE" \
        cat "/target/release/$bin" > "$HOME/.local/bin/$bin.new"
    chmod 0755 "$HOME/.local/bin/$bin.new"
    mv "$HOME/.local/bin/$bin.new" "$HOME/.local/bin/$bin"
done

echo "==> Installing desktop entry and icon"
mkdir -p "$HOME/.local/share/applications" "$HOME/.local/share/icons/hicolor/scalable/apps"
cp "$ROOT/data/io.github.perkelelabs.UrlSesam.svg" "$HOME/.local/share/icons/hicolor/scalable/apps/io.github.perkelelabs.UrlSesam.svg"
sed "s|@BIN@|$HOME/.local/bin/urlsesam|g" "$ROOT/data/io.github.perkelelabs.UrlSesam.desktop" \
    > "$HOME/.local/share/applications/io.github.perkelelabs.UrlSesam.desktop"
update-desktop-database "$HOME/.local/share/applications" 2>/dev/null || true
gtk-update-icon-cache -f -t "$HOME/.local/share/icons/hicolor" 2>/dev/null || true

if [[ "$SET_DEFAULT" -eq 1 ]]; then
    echo "==> Setting URLSesam as default web browser"
    "$HOME/.local/bin/urlsesam" set-default
fi

echo "Done! Installed: urlsesam, urlsesam-app, and desktop entry."
