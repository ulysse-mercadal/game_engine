#!/usr/bin/env bash
# Makes the Flatpak, in a single file.
#
# Usage: flatpak.sh <installed engine> <version> <file to make>

set -euo pipefail
# shellcheck source=packaging/linux/tree.sh
. "$(dirname "$0")/tree.sh"

runtime=26.08
case "$2" in
    *-rc.*) branch=beta ;;
    *) branch=stable ;;
esac

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
mkdir -p "$work/app/var"
tree "$1" "$2" "$work/app/files"
# `flatpak build-init` writes the same file, but wants the tools to compile the program too.
cat > "$work/app/metadata" << METADATA
[Application]
name=$ID
runtime=org.freedesktop.Platform/x86_64/$runtime
sdk=org.freedesktop.Sdk/x86_64/$runtime
METADATA
# `device=all` is for the gamepads, and `filesystem=home` for the projects of the user.
flatpak build-finish "$work/app" --command=editor \
    --share=ipc --share=network --socket=wayland --socket=fallback-x11 \
    --device=all --filesystem=home
flatpak build-export "$work/repo" "$work/app" "$branch"
mkdir -p "$(dirname "$3")"
flatpak build-bundle --runtime-repo=https://dl.flathub.org/repo/flathub.flatpakrepo \
    "$work/repo" "$3" "$ID" "$branch"
