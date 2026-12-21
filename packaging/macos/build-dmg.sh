#!/usr/bin/env bash
# Build dist/ScanX.app and dist/ScanX.dmg from the compiled ScanX binary.
#
# Runs on macOS only (uses codesign and hdiutil). Used by
# .github/workflows/release.yml; can also be run by hand after
# `cargo build --release`:
#
#   packaging/macos/build-dmg.sh [version]
#
# Environment:
#   SCANX_BIN   path to the compiled binary (default: target/release/scanx)

set -euo pipefail

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
VERSION="${1:-$(sed -n 's/^version = "\([^"]*\)".*/\1/p' "$ROOT/Cargo.toml" | head -n 1)}"
# CFBundleVersion must be numeric and dotted (e.g. 1.2.0, not 1.2.0-rc.1).
BUILD_VERSION="${VERSION%%-*}"
BIN="${SCANX_BIN:-$ROOT/target/release/scanx}"
DIST="$ROOT/dist"
APP="$DIST/ScanX.app"
STAGE="$DIST/dmg"
DMG="$DIST/ScanX.dmg"

if [[ "$(uname -s)" != "Darwin" ]]; then
  echo "build-dmg.sh must run on macOS (codesign and hdiutil are required)." >&2
  exit 1
fi
if [[ ! -f "$BIN" ]]; then
  echo "ScanX binary not found at $BIN — run 'cargo build --release' first." >&2
  exit 1
fi
if [[ -z "$VERSION" ]]; then
  echo "Could not determine the version; pass it as the first argument." >&2
  exit 1
fi

echo "==> Building ScanX.app (version $VERSION, build $BUILD_VERSION)"
rm -rf "$APP" "$STAGE"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp "$BIN" "$APP/Contents/MacOS/ScanX"
chmod 755 "$APP/Contents/MacOS/ScanX"
cp "$ROOT/assets/brand/scanx.icns" "$APP/Contents/Resources/AppIcon.icns"
sed -e "s/@VERSION@/$VERSION/g" \
    -e "s/@BUILD_VERSION@/$BUILD_VERSION/g" \
    -e "s/@EXECUTABLE@/ScanX/g" \
    -e "s/@ICON@/AppIcon/g" \
    "$HERE/Info.plist" > "$APP/Contents/Info.plist"
printf 'APPL????' > "$APP/Contents/PkgInfo"

# Ad-hoc signature: enough for ScanX to run on the machine that built it and
# for the bundle to be internally consistent. Public releases are not notarized,
# so first launch needs right-click -> Open (or System Settings -> Privacy &
# Security -> Open Anyway).
echo "==> Signing (ad-hoc)"
codesign --force --deep --sign - "$APP"
codesign --verify --deep --strict "$APP"

echo "==> Building ScanX.dmg"
mkdir -p "$STAGE"
cp -R "$APP" "$STAGE/ScanX.app"
ln -s /Applications "$STAGE/Applications"
cp "$ROOT/LICENSE" "$STAGE/LICENSE.txt"
hdiutil create -volname "ScanX $VERSION" -srcfolder "$STAGE" -ov -format UDZO "$DMG" >/dev/null
rm -rf "$STAGE"

echo "==> Done"
echo "    $APP"
echo "    $DMG"
