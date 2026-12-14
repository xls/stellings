#!/bin/sh
# Build Stellings.app as a universal (arm64 + x86_64) bundle. Run on a Mac from any folder.
# Usage: packaging/macos/make-app.sh [--sign] [--no-build]
#   --sign      ad-hoc codesign the bundle (local use only)
#   --no-build  reuse existing target/*/release/desktop binaries
set -eu

HERE=$(cd "$(dirname "$0")" && pwd)
ROOT=$(cd "$HERE/../.." && pwd)
OUT="$ROOT/target/macos"
APP="$OUT/Stellings.app"
BIN=desktop
SIGN=0
BUILD=1
for a in "$@"; do
    case "$a" in
        --sign) SIGN=1 ;;
        --no-build) BUILD=0 ;;
        *) echo "unknown option: $a" >&2; exit 2 ;;
    esac
done

cd "$ROOT"
VERSION=$(sed -n '/^\[workspace.package\]/,/^\[/s/^version *= *"\(.*\)"/\1/p' Cargo.toml | head -n 1)
[ -n "$VERSION" ] || VERSION=0.1.0

if [ "$BUILD" = 1 ]; then
    rustup target add aarch64-apple-darwin x86_64-apple-darwin
    export MACOSX_DEPLOYMENT_TARGET=11.0
    cargo build --release -p desktop --target aarch64-apple-darwin
    cargo build --release -p desktop --target x86_64-apple-darwin
fi

rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources/assets"

lipo -create \
    "target/aarch64-apple-darwin/release/$BIN" \
    "target/x86_64-apple-darwin/release/$BIN" \
    -output "$APP/Contents/MacOS/$BIN"
chmod +x "$APP/Contents/MacOS/$BIN"

sed "s/@VERSION@/$VERSION/g" "$HERE/Info.plist" > "$APP/Contents/Info.plist"
printf 'APPL????' > "$APP/Contents/PkgInfo"

for d in fonts full levels terrain ambient; do
    cp -R "assets/$d" "$APP/Contents/Resources/assets/$d"
done

# Icon: optional. See the notes below for how to make AppIcon.icns.
if [ -f "$HERE/AppIcon.icns" ]; then
    cp "$HERE/AppIcon.icns" "$APP/Contents/Resources/AppIcon.icns"
else
    echo "note: $HERE/AppIcon.icns not found, bundle has no icon"
fi

if [ "$SIGN" = 1 ]; then
    codesign --force --deep --sign - "$APP"
    codesign --verify --verbose "$APP"
fi

lipo -info "$APP/Contents/MacOS/$BIN"
echo "built $APP"

# ---------------------------------------------------------------------------
# NOTES
#
# Icon (placeholder)
#   Put a 1024x1024 PNG at packaging/macos/icon-1024.png, then:
#     mkdir AppIcon.iconset
#     for s in 16 32 128 256 512; do
#       sips -z $s $s icon-1024.png --out AppIcon.iconset/icon_${s}x${s}.png
#       sips -z $((s*2)) $((s*2)) icon-1024.png --out AppIcon.iconset/icon_${s}x${s}@2x.png
#     done
#     iconutil -c icns AppIcon.iconset -o packaging/macos/AppIcon.icns
#   The script copies AppIcon.icns into Contents/Resources when it exists.
#
# Developer ID signing and notarization (needed to distribute outside your own Mac)
#   1. Join the Apple Developer Program and create a "Developer ID Application"
#      certificate. Install it in the login keychain.
#   2. Sign with the hardened runtime and a timestamp (replace the identity):
#        codesign --force --options runtime --timestamp \
#          --sign "Developer ID Application: Your Name (TEAMID)" \
#          target/macos/Stellings.app
#      wgpu with Metal needs no extra entitlements. Add an entitlements file
#      only if a later dependency needs one (for example audio input).
#   3. Zip and submit (store credentials once with
#      `xcrun notarytool store-credentials stellings-notary`):
#        ditto -c -k --keepParent target/macos/Stellings.app target/macos/Stellings.zip
#        xcrun notarytool submit target/macos/Stellings.zip \
#          --keychain-profile stellings-notary --wait
#   4. Staple the ticket, then re-zip or build a dmg for download:
#        xcrun stapler staple target/macos/Stellings.app
#        spctl --assess --type execute --verbose target/macos/Stellings.app
#   5. Replace com.example.stellings in Info.plist with your real bundle id
#      before signing.
# ---------------------------------------------------------------------------
