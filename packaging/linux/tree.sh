# shellcheck shell=bash
# Lays out an installed engine as Linux wants it. The AppImage and the Flatpak share it.
#
# Usage: . tree.sh, then tree <installed engine> <version> <where>

ID=io.github.ulysse_mercadal.game_engine

tree() {
    local here
    here="$(dirname "${BASH_SOURCE[0]}")"
    mkdir -p "$3/bin" "$3/lib"
    cp -r "$1" "$3/lib/game_engine"
    for program in editor player engine-mcp; do
        ln -s "../lib/game_engine/$program" "$3/bin/$program"
    done
    install -Dm644 "$here/$ID.desktop" "$3/share/applications/$ID.desktop"
    install -Dm644 "$here/../icon.svg" "$3/share/icons/hicolor/scalable/apps/$ID.svg"
    install -Dm644 "$here/$ID.metainfo.xml" "$3/share/metainfo/$ID.metainfo.xml"
    # A tilde says that a candidate comes before its version.
    sed -i "s/@VERSION@/${2/-/\~}/; s/@DATE@/$(date -u +%F)/" "$3/share/metainfo/$ID.metainfo.xml"
}
