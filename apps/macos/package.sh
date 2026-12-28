#!/bin/bash
# Package LiteMD as an ad-hoc signed macOS DMG (no Developer ID or notarization).
# Usage: apps/macos/package.sh [release|debug]
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
PROFILE="${1:-release}"
cd "$ROOT"

VERSION="${LITEMD_VERSION:-$(awk -F'"' '/^version = /{print $2; exit}' "$ROOT/Cargo.toml")}"
bash "$ROOT/apps/macos/build.sh" "$PROFILE"

APP="$ROOT/apps/macos/build/LiteMD.app"
DIST="$ROOT/dist/macos"
OUT="$DIST/LiteMD-$VERSION-macos.dmg"
STAGE="$(mktemp -d)"
RW="$(mktemp -u).dmg"
MOUNT_DIR="$(mktemp -d)"
MOUNT_POINT=""
cleanup() {
    if [ -n "$MOUNT_POINT" ]; then
        hdiutil detach "$MOUNT_POINT" -quiet >/dev/null 2>&1 || \
            hdiutil detach "$MOUNT_POINT" -force -quiet >/dev/null 2>&1 || true
    fi
    rm -rf "$STAGE" "$RW" "$MOUNT_DIR"
}
trap cleanup EXIT

mkdir -p "$DIST"
cp -R "$APP" "$STAGE/LiteMD.app"
ln -s /Applications "$STAGE/Applications"
hdiutil create -volname "LiteMD" -srcfolder "$STAGE" -ov -format UDRW -fs APFS "$RW" >/dev/null
ATTACH_OUT="$(hdiutil attach "$RW" -readwrite -noverify -noautoopen -mountpoint "$MOUNT_DIR")"
MOUNT_POINT="$MOUNT_DIR"
DISK_NAME="$(basename "$MOUNT_POINT")"

osascript - "$DISK_NAME" "$MOUNT_POINT/LiteMD.app/Contents/Resources/dmg-background.png" <<'APPLESCRIPT'
on run argv
set diskName to item 1 of argv
set bgPath to item 2 of argv
tell application "Finder"
    activate
    tell disk diskName
        open
        set current view of container window to icon view
        set toolbar visible of container window to false
        set statusbar visible of container window to false
        set the bounds of container window to {200, 200, 920, 680}
        set viewOptions to the icon view options of container window
        set arrangement of viewOptions to not arranged
        set icon size of viewOptions to 128
        set background picture of viewOptions to (POSIX file bgPath as alias)
        set position of item "LiteMD.app" of container window to {170, 72}
        set position of item "Applications" of container window to {550, 72}
        update without registering applications
        delay 1
        close
    end tell
end tell
end run
APPLESCRIPT

sync
rm -rf "$MOUNT_POINT/.fseventsd" 2>/dev/null || true
hdiutil detach "$MOUNT_POINT" -quiet
MOUNT_POINT=""
rm -f "$OUT"
hdiutil convert "$RW" -format UDZO -o "$OUT" >/dev/null

echo "Packaged $OUT"
