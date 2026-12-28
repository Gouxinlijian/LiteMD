#!/bin/bash
# Build LiteMD.app (macOS, SwiftUI shell + Rust FFI dylib).
# Usage: apps/macos/build.sh [debug|release]
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
PROFILE="${1:-release}"
cd "$ROOT"

export PATH="$HOME/.cargo/bin:$PATH"
if [ "$PROFILE" = "release" ]; then
    TARGET_DIR="target/release"
    SWIFT_OPT="-O"
    cargo build -p litemd-ffi --release
else
    TARGET_DIR="target/debug"
    SWIFT_OPT="-Onone"
    cargo build -p litemd-ffi
fi

BUILD_DIR="$ROOT/apps/macos/build"
APP="$BUILD_DIR/LiteMD.app"
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Frameworks" "$APP/Contents/Resources"

TARGET_TRIPLE="$(uname -m)-apple-macos13.0"
xcrun swiftc $SWIFT_OPT -target "$TARGET_TRIPLE" \
    -I "$ROOT/bindings/swift" \
    "$ROOT"/apps/macos/LiteMD/*.swift \
    "$ROOT/bindings/swift/litemd_ffi.swift" \
    -L "$TARGET_DIR" -llitemd_ffi \
    -o "$APP/Contents/MacOS/LiteMD" \
    -Xlinker -rpath -Xlinker @executable_path/../Frameworks

cp "$TARGET_DIR/liblitemd_ffi.dylib" "$APP/Contents/Frameworks/liblitemd_ffi.dylib"
OLD_NAME="$(otool -D "$TARGET_DIR/liblitemd_ffi.dylib" | tail -n 1)"
install_name_tool -id "@rpath/liblitemd_ffi.dylib" "$APP/Contents/Frameworks/liblitemd_ffi.dylib"
if [ "$OLD_NAME" != "@rpath/liblitemd_ffi.dylib" ]; then
    install_name_tool -change "$OLD_NAME" "@rpath/liblitemd_ffi.dylib" "$APP/Contents/MacOS/LiteMD"
fi

cp "$ROOT/apps/macos/Info.plist" "$APP/Contents/Info.plist"
cp "$ROOT/apps/macos/Resources/AppIcon.icns" "$APP/Contents/Resources/AppIcon.icns"
cp "$ROOT/apps/macos/Resources/dmg-background.png" "$APP/Contents/Resources/dmg-background.png"
cp "$ROOT/apps/macos/Resources/dmg-background@2x.png" "$APP/Contents/Resources/dmg-background@2x.png"
VERSION="${LITEMD_VERSION:-$(awk -F'"' '/^version = /{print $2; exit}' "$ROOT/Cargo.toml")}"
if [ -n "$VERSION" ]; then
    /usr/libexec/PlistBuddy -c "Set :CFBundleShortVersionString $VERSION" "$APP/Contents/Info.plist" >/dev/null
fi
codesign --force --deep --sign - "$APP" >/dev/null

echo "Built $APP ($PROFILE)"
