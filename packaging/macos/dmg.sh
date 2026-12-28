#!/usr/bin/env bash
# Makes the disk image, with the application inside.
#
# Usage: dmg.sh <installed engine> <version> <file to make>

set -euo pipefail
here="$(dirname "$0")"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

app="$work/image/Game Engine.app"
mkdir -p "$app/Contents/Resources" "$work/icon.iconset"
cp -R "$1" "$app/Contents/MacOS"
mv "$app/Contents/MacOS/first_game" "$app/Contents/Resources/first_game"
# macOS only takes numbers here.
sed "s/@VERSION@/${2%%-*}/" "$here/Info.plist" > "$app/Contents/Info.plist"

for size in 16 32 128 256 512; do
    sips -z $size $size "$here/../icon.png" --out "$work/icon.iconset/icon_${size}x$size.png"
    sips -z $((size * 2)) $((size * 2)) "$here/../icon.png" \
        --out "$work/icon.iconset/icon_${size}x$size@2x.png"
done > /dev/null
iconutil --convert icns --output "$app/Contents/Resources/icon.icns" "$work/icon.iconset"

# Without an account of Apple, this only says that the application is complete.
codesign --force --sign - "$app"/Contents/MacOS/*
codesign --force --sign - "$app"
codesign --verify --deep --strict "$app"

ln -s /Applications "$work/image/Applications"
mkdir -p "$(dirname "$3")"
hdiutil create -volname "Game Engine" -srcfolder "$work/image" -format UDZO -ov "$3"
