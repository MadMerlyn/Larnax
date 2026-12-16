#!/bin/sh
# Adds Larnax to your desktop's app menu, for this user only. Run it from
# the unpacked folder: ./install.sh   (./install.sh --remove to undo)
set -e
here=$(cd "$(dirname "$0")" && pwd)
apps="${XDG_DATA_HOME:-$HOME/.local/share}/applications"
icons="${XDG_DATA_HOME:-$HOME/.local/share}/icons/hicolor/256x256/apps"
if [ "$1" = "--remove" ]; then
    rm -f "$apps/larnax.desktop" "$icons/larnax.png"
    echo "Removed Larnax from the app menu."
    exit 0
fi
mkdir -p "$apps" "$icons"
cp "$here/larnax.png" "$icons/larnax.png"
sed "s|^Exec=larnax|Exec=\"$here/larnax\"|" "$here/larnax.desktop" > "$apps/larnax.desktop"
command -v update-desktop-database >/dev/null && update-desktop-database "$apps" 2>/dev/null || true
echo "Added Larnax to the app menu (runs $here/larnax)."
