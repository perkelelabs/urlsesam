#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "$0")" && pwd)"
IMAGE="localhost/urlsesam-builder:f45"
SET_DEFAULT=0
INSTALL_EXTENSION=1
EXT_UUID="urlsesam@perkelelabs.com"
EXT_SRC="$ROOT/gnome-extension/$EXT_UUID"
EXT_DST="$HOME/.local/share/gnome-shell/extensions/$EXT_UUID"

for arg in "$@"; do
    case "$arg" in
        --set-default)
            SET_DEFAULT=1
            ;;
        --no-gnome-extension)
            INSTALL_EXTENSION=0
            ;;
        -h|--help)
            echo "Usage: $0 [--set-default] [--no-gnome-extension]"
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

RELOGIN_NOTE=0
if [[ "$INSTALL_EXTENSION" -eq 1 && -d "$EXT_SRC" ]]; then
    echo "==> Installing GNOME Shell activation helper ($EXT_UUID)"
    mkdir -p "$HOME/.local/share/gnome-shell/extensions"

    if command -v gnome-extensions >/dev/null 2>&1 && [[ "${XDG_CURRENT_DESKTOP:-}" == *GNOME* ]]; then
        if ! gnome-extensions info "$EXT_UUID" >/dev/null 2>&1; then
            TMP_EXT_DIR="$(mktemp -d)"
            if gnome-extensions pack --force --extra-source=impl.js -o "$TMP_EXT_DIR" "$EXT_SRC" >/dev/null 2>&1 \
                && gnome-extensions install --force "$TMP_EXT_DIR/$EXT_UUID.shell-extension.zip" >/dev/null 2>&1; then
                true
            else
                rm -rf "$EXT_DST"
                cp -r "$EXT_SRC" "$EXT_DST"
            fi
            rm -rf "$TMP_EXT_DIR"
        else
            rm -rf "$EXT_DST"
            cp -r "$EXT_SRC" "$EXT_DST"
        fi

        if command -v gsettings >/dev/null 2>&1; then
            ENABLED_EXTS="$(gsettings get org.gnome.shell enabled-extensions 2>/dev/null || true)"
            if [[ -n "$ENABLED_EXTS" && "$ENABLED_EXTS" != *"$EXT_UUID"* ]]; then
                if [[ "$ENABLED_EXTS" == "@as []" || "$ENABLED_EXTS" == "[]" ]]; then
                    UPDATED_EXTS="['$EXT_UUID']"
                else
                    UPDATED_EXTS="${ENABLED_EXTS%]}, '$EXT_UUID']"
                fi
                gsettings set org.gnome.shell enabled-extensions "$UPDATED_EXTS" || true
            fi
        fi

        if gnome-extensions info "$EXT_UUID" 2>/dev/null | grep -q "State: ACTIVE"; then
            gnome-extensions disable "$EXT_UUID" 2>/dev/null || true
            gnome-extensions enable "$EXT_UUID" 2>/dev/null || true
        elif gnome-extensions info "$EXT_UUID" >/dev/null 2>&1; then
            gnome-extensions enable "$EXT_UUID" 2>/dev/null || true
        else
            RELOGIN_NOTE=1
        fi
    else
        rm -rf "$EXT_DST"
        cp -r "$EXT_SRC" "$EXT_DST"
    fi
fi

echo "Done! Installed: urlsesam, urlsesam-app, and desktop entry."
if [[ "$RELOGIN_NOTE" -eq 1 ]]; then
    echo "Note: Log out and back in on Wayland for GNOME Shell to load $EXT_UUID."
fi
