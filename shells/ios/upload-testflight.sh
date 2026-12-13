#!/usr/bin/env bash
# Archives a Release build and uploads it to App Store Connect for TestFlight.
#
# Usage:
#   bash shells/ios/upload-testflight.sh
#
# Signing team and bundle id come from App/project.yml. The upload uses the Apple
# account signed in to Xcode (Settings > Accounts); Xcode creates the distribution
# certificate and profile when they are missing. The app record for the bundle id
# must exist in App Store Connect.
#
# Every upload needs a build number App Store Connect has not seen for this version.
# The default is the date and time, for example 20261214.1530.
# Set BUILD_NUMBER to choose one; bump MARKETING_VERSION in project.yml for a new version.
set -euo pipefail

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
APP_DIR="$HERE/App"
OUT="$HERE/build/testflight"
ARCHIVE="$OUT/Stellings.xcarchive"
TEAM="$(sed -n 's/^ *DEVELOPMENT_TEAM: *//p' "$APP_DIR/project.yml" | head -1)"
BUILD_NUMBER="${BUILD_NUMBER:-$(date +%Y%m%d.%H%M)}"

rm -rf "$OUT"
mkdir -p "$OUT"

( cd "$APP_DIR" && xcodegen generate --quiet )

echo "archiving build $BUILD_NUMBER"
xcodebuild -project "$APP_DIR/Stellings.xcodeproj" -scheme Stellings -configuration Release \
  -destination "generic/platform=iOS" -archivePath "$ARCHIVE" \
  -allowProvisioningUpdates -quiet \
  CURRENT_PROJECT_VERSION="$BUILD_NUMBER" archive

cat > "$OUT/ExportOptions.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>method</key>
	<string>app-store-connect</string>
	<key>destination</key>
	<string>upload</string>
	<key>teamID</key>
	<string>$TEAM</string>
	<key>signingStyle</key>
	<string>automatic</string>
	<key>uploadSymbols</key>
	<true/>
	<key>manageAppVersionAndBuildNumber</key>
	<false/>
</dict>
</plist>
EOF

echo "uploading to App Store Connect"
xcodebuild -exportArchive -archivePath "$ARCHIVE" -exportOptionsPlist "$OUT/ExportOptions.plist" \
  -exportPath "$OUT/export" -allowProvisioningUpdates

echo "uploaded build $BUILD_NUMBER; it shows in App Store Connect > TestFlight after processing"
