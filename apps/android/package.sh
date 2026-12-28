#!/bin/bash
# Build a release APK signed with a local, reusable self-signed key.
# Usage: apps/android/package.sh [arm64-v8a|x86_64|armeabi-v7a]
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
cd "$ROOT"

ABI="${1:-arm64-v8a}"
case "$ABI" in
    arm64-v8a) SUFFIX="arm64" ;;
    x86_64) SUFFIX="x86_64" ;;
    armeabi-v7a) SUFFIX="armeabi-v7a" ;;
    *) echo "Unsupported ABI: $ABI" >&2; exit 1 ;;
esac

VERSION="${LITEMD_VERSION:-$(awk -F'"' '/^version = /{print $2; exit}' "$ROOT/Cargo.toml")}"
bash "$ROOT/apps/android/build-native.sh" "$ABI"

SIGN_DIR="${LITEMD_SIGNING_DIR:-$HOME/.litemd}"
KEYSTORE="${LITEMD_ANDROID_KEYSTORE:-$SIGN_DIR/android-release.jks}"
PROPS="${LITEMD_SIGNING_PROPERTIES:-$SIGN_DIR/android-signing.properties}"
ALIAS="${LITEMD_ANDROID_KEY_ALIAS:-litemd}"

if [ -n "${JAVA_HOME:-}" ] && [ -x "$JAVA_HOME/bin/keytool" ]; then
    KEYTOOL="$JAVA_HOME/bin/keytool"
else
    KEYTOOL="$(command -v keytool || true)"
fi
if [ -z "$KEYTOOL" ]; then
    echo "keytool not found; set JAVA_HOME to a JDK 17 installation" >&2
    exit 1
fi

if [ ! -f "$KEYSTORE" ]; then
    PASSWORD="${LITEMD_ANDROID_KEYSTORE_PASSWORD:-$(openssl rand -hex 16)}"
    mkdir -p "$SIGN_DIR"
    chmod 700 "$SIGN_DIR"
    "$KEYTOOL" -genkeypair -v \
        -keystore "$KEYSTORE" \
        -alias "$ALIAS" \
        -keyalg RSA -keysize 2048 -validity 10000 \
        -storepass "$PASSWORD" -keypass "$PASSWORD" \
        -dname "CN=LiteMD, O=LiteMD, C=CN"
    chmod 600 "$KEYSTORE"
    cat > "$PROPS" <<EOF
storeFile=$KEYSTORE
storePassword=$PASSWORD
keyAlias=$ALIAS
keyPassword=$PASSWORD
EOF
    chmod 600 "$PROPS"
    echo "Generated local Android signing key: $KEYSTORE"
elif [ ! -f "$PROPS" ]; then
    echo "Signing key exists but properties file is missing: $PROPS" >&2
    exit 1
fi

export LITEMD_SIGNING_PROPERTIES="$PROPS"
(
    cd "$ROOT/apps/android/LiteMD"
    ./gradlew assembleRelease --no-daemon -PlitemdAbi="$ABI"
)

APK="$ROOT/apps/android/LiteMD/app/build/outputs/apk/release/app-release.apk"
OUT="$ROOT/dist/android/LiteMD-$VERSION-$SUFFIX.apk"
mkdir -p "$ROOT/dist/android"
cp "$APK" "$OUT"
echo "Packaged $OUT"
