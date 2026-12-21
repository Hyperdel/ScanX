#!/bin/sh
# Per-user install of ScanX from the Linux tarball (no administrator rights).
#
#   ./install.sh
#
# Installs:
#   ~/.local/bin/ScanX                                   the executable
#   ~/.local/share/applications/scanx.desktop            "ScanX" in the application menu
#   ~/.local/share/icons/hicolor/512x512/apps/scanx.png  menu icon
#
# Uninstall: delete those three files.

set -eu

HERE="$(cd "$(dirname "$0")" && pwd)"
BIN_DIR="${HOME}/.local/bin"
APP_DIR="${XDG_DATA_HOME:-$HOME/.local/share}/applications"
ICON_DIR="${XDG_DATA_HOME:-$HOME/.local/share}/icons/hicolor/512x512/apps"

mkdir -p "$BIN_DIR" "$APP_DIR" "$ICON_DIR"
install -m 755 "$HERE/ScanX" "$BIN_DIR/ScanX"
install -m 644 "$HERE/scanx.desktop" "$APP_DIR/scanx.desktop"
install -m 644 "$HERE/scanx.png" "$ICON_DIR/scanx.png"

if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database "$APP_DIR" >/dev/null 2>&1 || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
  gtk-update-icon-cache -q -t "${XDG_DATA_HOME:-$HOME/.local/share}/icons/hicolor" >/dev/null 2>&1 || true
fi

echo "Installed ScanX:"
echo "  $BIN_DIR/ScanX"
echo "  $APP_DIR/scanx.desktop"
echo "  $ICON_DIR/scanx.png"
case ":${PATH}:" in
  *":${BIN_DIR}:"*) ;;
  *) echo; echo "Note: $BIN_DIR is not on your PATH. Add it or start ScanX from the application menu." ;;
esac
