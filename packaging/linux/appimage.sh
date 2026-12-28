#!/usr/bin/env bash
# Makes the AppImage.
#
# Usage: appimage.sh <installed engine> <version> <file to make>

set -euo pipefail
here="$(dirname "$0")"
# shellcheck source=packaging/linux/tree.sh
. "$here/tree.sh"

# What is downloaded is checked, for a release to only contain what was chosen here.
fetch() {
    curl -fsSL --retry 5 -o "$work/$1" "https://github.com/AppImage/$2"
    echo "$3  $work/$1" | sha256sum --check --quiet
}

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
fetch appimagetool appimagetool/releases/download/1.9.1/appimagetool-x86_64.AppImage \
    ed4ce84f0d9caff66f50bcca6ff6f35aae54ce8135408b3fa33abfc3cb384eb0
fetch runtime type2-runtime/releases/download/20251108/runtime-x86_64 \
    2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d
chmod +x "$work/appimagetool"

app="$work/app"
tree "$1" "$2" "$app/usr"
install -m755 "$here/AppRun" "$app/AppRun"
ln -s "usr/share/applications/$ID.desktop" "$app/$ID.desktop"
ln -s "usr/share/icons/hicolor/scalable/apps/$ID.svg" "$app/$ID.svg"
mkdir -p "$(dirname "$3")"
# The machines of GitHub cannot mount an AppImage without more packages.
ARCH=x86_64 APPIMAGE_EXTRACT_AND_RUN=1 \
    "$work/appimagetool" --no-appstream --runtime-file "$work/runtime" "$app" "$3"
