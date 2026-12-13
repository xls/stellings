#!/usr/bin/env bash
# Builds a signed Release app and installs it on a connected iPhone or iPad.
#
# Usage:
#   bash shells/ios/install-device.sh              the first available physical device
#   bash shells/ios/install-device.sh "My iPhone"  a device by name or UDID
#
# Signing team and bundle id come from App/project.yml. The device must be paired
# with this Mac (USB or the same network) and have Developer Mode on.
set -euo pipefail

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
APP_DIR="$HERE/App"
DERIVED="$HERE/build/xcode"
BUNDLE_ID="$(sed -n 's/^ *PRODUCT_BUNDLE_IDENTIFIER: *//p' "$APP_DIR/project.yml" | head -1)"

DEVICE="${1:-}"
if [ -z "$DEVICE" ]; then
  DEVICE="$(xcrun devicectl list devices 2>/dev/null \
    | awk '/physical/ && /available/ { for (i = 1; i <= NF; i++) if ($i ~ /^[0-9A-F]{8}-[0-9A-F]{16}$/) { print $i; exit } }')"
  if [ -z "$DEVICE" ]; then
    echo "no available physical device; connect and unlock one, or pass its name" >&2
    exit 1
  fi
fi

if [[ "$DEVICE" =~ ^[0-9A-Fa-f]{8}-[0-9A-Fa-f]{16}$ ]]; then DEST="platform=iOS,id=$DEVICE"
else DEST="platform=iOS,name=$DEVICE"; fi

( cd "$APP_DIR" && xcodegen generate --quiet )

xcodebuild -project "$APP_DIR/Stellings.xcodeproj" -scheme Stellings -configuration Release \
  -destination "$DEST" -derivedDataPath "$DERIVED" -allowProvisioningUpdates -quiet build

xcrun devicectl device install app --device "$DEVICE" "$DERIVED/Build/Products/Release-iphoneos/Stellings.app"
xcrun devicectl device process launch --device "$DEVICE" "$BUNDLE_ID" \
  || echo "installed; unlock the device and open Stellings"
