#!/usr/bin/env bash
# Build the Linux bundles from the compiled ScanX binary:
#
#   dist/ScanX-x86_64.AppImage            single-file, double-click to run
#   dist/ScanX-linux-x86_64.tar.gz        plain binary + launcher + icon + LICENSE
#
# Used by .github/workflows/release.yml; can also be run by hand after
# `cargo build --release`:
#
#   packaging/linux/build-appimage.sh [version]
#
# Environment:
#   SCANX_BIN      path to the compiled binary (default: target/release/scanx)
#   APPIMAGETOOL   path to an appimagetool executable (downloaded to
#                  ~/.cache/scanx-tools when unset)

set -euo pipefail

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
VERSION="${1:-$(sed -n 's/^version = "\([^"]*\)".*/\1/p' "$ROOT/Cargo.toml" | head -n 1)}"
BIN="${SCANX_BIN:-$ROOT/target/release/scanx}"
DIST="$ROOT/dist"
ARCH="$(uname -m)"
APPDIR="$DIST/ScanX.AppDir"
APPIMAGE="$DIST/ScanX-$ARCH.AppImage"
TARBALL="$DIST/ScanX-linux-$ARCH.tar.gz"
TOOL_URL="https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-$ARCH.AppImage"

if [[ ! -f "$BIN" ]]; then
  echo "ScanX binary not found at $BIN — run 'cargo build --release' first." >&2
  exit 1
fi
if [[ ! -f "$ROOT/assets/brand/scanx-icon.png" ]]; then
  echo "Icon not found at assets/brand/scanx-icon.png" >&2
  exit 1
fi

mkdir -p "$DIST"

echo "==> Assembling AppDir (version $VERSION, arch $ARCH)"
rm -rf "$APPDIR"
mkdir -p "$APPDIR/usr/bin" "$APPDIR/usr/share/applications" \
         "$APPDIR/usr/share/icons/hicolor/512x512/apps" \
         "$APPDIR/usr/share/icons/hicolor/256x256/apps" \
         "$APPDIR/usr/share/metainfo"

install -m 755 "$BIN" "$APPDIR/usr/bin/ScanX"

cat > "$APPDIR/AppRun" <<'EOF'
#!/bin/sh
# AppRun — entry point of the ScanX AppImage.
HERE="$(dirname "$(readlink -f "$0")")"
exec "$HERE/usr/bin/ScanX" "$@"
EOF
chmod 755 "$APPDIR/AppRun"

install -m 644 "$HERE/scanx.desktop" "$APPDIR/scanx.desktop"
install -m 644 "$HERE/scanx.desktop" "$APPDIR/usr/share/applications/scanx.desktop"
install -m 644 "$ROOT/assets/brand/scanx-icon.png" "$APPDIR/scanx.png"
install -m 644 "$ROOT/assets/brand/scanx-icon.png" "$APPDIR/usr/share/icons/hicolor/512x512/apps/scanx.png"
install -m 644 "$ROOT/assets/brand/scanx-icon.png" "$APPDIR/usr/share/icons/hicolor/256x256/apps/scanx.png"
if command -v convert >/dev/null 2>&1; then
  convert "$ROOT/assets/brand/scanx-icon.png" -resize 256x256 "$APPDIR/usr/share/icons/hicolor/256x256/apps/scanx.png" || true
fi

# Minimal AppStream metadata (appimagetool warns when it is missing).
sed -e "s/@VERSION@/$VERSION/g" > "$APPDIR/usr/share/metainfo/io.github.hyperdel.scanx.appdata.xml" <<'EOF'
<?xml version="1.0" encoding="UTF-8"?>
<component type="desktop-application">
  <id>io.github.hyperdel.scanx.desktop</id>
  <name>ScanX</name>
  <summary>Universal downloader and reader for manga, comics, webtoons, graphic novels and BD</summary>
  <metadata_license>CC0-1.0</metadata_license>
  <project_license>MIT</project_license>
  <url type="homepage">https://github.com/hyperdel/ScanX</url>
  <url type="bugtracker">https://github.com/hyperdel/ScanX/issues</url>
  <launchable type="desktop-id">scanx.desktop</launchable>
  <releases>
    <release version="@VERSION@" date="2026-01-01"/>
  </releases>
  <content_rating type="oars-1.1"/>
</component>
EOF
cp "$APPDIR/usr/share/metainfo/io.github.hyperdel.scanx.appdata.xml" "$APPDIR/io.github.hyperdel.scanx.appdata.xml"

echo "==> Obtaining appimagetool"
TOOL="${APPIMAGETOOL:-}"
TOOL_IS_APPIMAGE=0
if [[ -z "$TOOL" ]]; then
  CACHE="${XDG_CACHE_HOME:-$HOME/.cache}/scanx-tools"
  TOOL="$CACHE/appimagetool-$ARCH.AppImage"
  if [[ ! -x "$TOOL" ]]; then
    mkdir -p "$CACHE"
    echo "    downloading $TOOL_URL"
    curl -fsSL --retry 3 -o "$TOOL" "$TOOL_URL"
    chmod +x "$TOOL"
  fi
fi
if head -c 4 "$TOOL" 2>/dev/null | grep -q ELF; then
  TOOL_IS_APPIMAGE=1
fi

echo "==> Building $APPIMAGE"
rm -f "$APPIMAGE"
export ARCH
if [[ "$TOOL_IS_APPIMAGE" == "1" ]]; then
  # --appimage-extract-and-run works without FUSE (containers, CI runners).
  "$TOOL" --appimage-extract-and-run --no-appstream "$APPDIR" "$APPIMAGE"
else
  "$TOOL" --no-appstream "$APPDIR" "$APPIMAGE"
fi

echo "==> Building $TARBALL"
PACK="$DIST/scanx-tarball"
rm -rf "$PACK"
mkdir -p "$PACK/ScanX-linux-$ARCH"
install -m 755 "$BIN" "$PACK/ScanX-linux-$ARCH/ScanX"
install -m 644 "$HERE/scanx.desktop" "$PACK/ScanX-linux-$ARCH/scanx.desktop"
install -m 644 "$ROOT/assets/brand/scanx-icon.png" "$PACK/ScanX-linux-$ARCH/scanx.png"
install -m 644 "$HERE/install.sh" "$PACK/ScanX-linux-$ARCH/install.sh"
install -m 644 "$ROOT/LICENSE" "$PACK/ScanX-linux-$ARCH/LICENSE"
install -m 644 "$ROOT/README.md" "$PACK/ScanX-linux-$ARCH/README.md"
chmod 755 "$PACK/ScanX-linux-$ARCH/install.sh"
tar -C "$PACK" -czf "$TARBALL" "ScanX-linux-$ARCH"
rm -rf "$PACK" "$APPDIR"

echo "==> Done"
echo "    $APPIMAGE"
echo "    $TARBALL"
