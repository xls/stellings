# Stellings for iPhone and iPad

A native UIKit app (Swift) hosts the game. The game is a Rust static library with a C ABI. The app does not use winit.

## Layout

| Path | Content |
| --- | --- |
| `src/lib.rs` | C ABI over `game::Game` (crate `ios`, library `stellings_ios`) |
| `include/stellings.h` | C header for the ABI, hand-written |
| `build-rust.sh` | Builds the static library and `StellingsCore.xcframework` |
| `App/project.yml` | XcodeGen spec for the Xcode project |
| `App/Stellings/` | Swift sources, `Info.plist`, `PrivacyInfo.xcprivacy` |

## Requirements

- A Mac with Xcode 16 or later.
- Rust through rustup.
- XcodeGen: `brew install xcodegen`.

## Build on a Mac

1. Add the iOS targets:
   `rustup target add aarch64-apple-ios aarch64-apple-ios-sim x86_64-apple-ios`
2. From the repository root, build the Rust library:
   `bash shells/ios/build-rust.sh`
3. Generate the Xcode project:
   `cd shells/ios/App && xcodegen generate`
4. Open `shells/ios/App/Stellings.xcodeproj` in Xcode.
5. Select a device or a simulator and push Run.

Signing is automatic with team `7KUJHBBE4P` and bundle id `net.rizos.stellings`.
To sign with another team, change `DEVELOPMENT_TEAM` and `PRODUCT_BUNDLE_IDENTIFIER` in `project.yml`
and run `xcodegen generate` again.

## Install on a device from the command line

`bash shells/ios/install-device.sh` builds a signed Release app, installs it on the first available
paired iPhone or iPad, and opens it. Pass a device name or UDID to choose a device.

## TestFlight

`bash shells/ios/upload-testflight.sh` archives a Release build and uploads it to App Store Connect.
It uses the Apple account that is signed in to Xcode. Xcode creates the distribution certificate and
profile when they are missing. The app record for `net.rizos.stellings` must exist in App Store Connect.

Each upload gets the date and time as its build number, for example `20261214.1530`.
Set `BUILD_NUMBER` to choose another. For a new version, change `MARKETING_VERSION` in `project.yml`.
After an upload, the build shows in App Store Connect under TestFlight when processing is done.

## App icon

The icon is `App/Stellings/Assets.xcassets/AppIcon.appiconset/icon-1024.png` (1024 x 1024, no transparency).
It is a placeholder made from the game sprites by `tools/make-ios-icon.py`. To change it, replace the PNG.

The pre-build phase runs `build-rust.sh --xcode`. It builds only the slice for the current destination.
If Xcode does not find `cargo`, make sure that `~/.cargo/bin` exists or set `PATH` in the script phase.

## Link check

If the link step reports missing symbols, print the native libraries that Rust needs:

`cargo rustc -p ios --lib --release --target aarch64-apple-ios --crate-type staticlib -- --print native-static-libs`

Add each framework or library in the output to `OTHER_LDFLAGS` in `project.yml`.

## Bundle layout

The app bundle root holds three folder references from the repository `assets` folder: `fonts/`, `full/` and `levels/`.
The app passes `Bundle.main.resourcePath` to `stellings_create`.

## Release build

Use `bash shells/ios/build-rust.sh` for all slices with the release profile.
Use `--debug` for the debug profile. Archive in Xcode with Product > Archive, or use `upload-testflight.sh`.
