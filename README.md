# Stellings

**[Play it in your browser](https://www.rizos.net/stellings/)**

A crowd of small star-haired Stellars drops out of a swirling portal and marches forward. They do not stop. They do not look down. They walk off cliffs, into water and straight into walls, and turn back only when something stops them.

Your job is to get enough of them home to the golden gate. You cannot steer them. You can only give them jobs: dig a hole, drill a tunnel, build a ramp, plant a spring pad, stand in the way with both arms out, or freeze solid and become part of the level. Every level hands you a few of each, and every one counts.

There are dozens of levels in three worlds, from a gentle first dig to a finale that needs almost every trick in the book. When it all goes wrong, press Nuke twice: every Stellar gets a ten-second fuse and pops in a shower of sparks.

The music and sound effects come from an emulated SID sound chip, written from scratch, playing original tunes through a small tracker.

## The jobs

| Key | Job | What it does |
|---|---|---|
| 1 | Climber | Scales vertical walls. Stays with the Stellar. |
| 2 | Glider | Opens a leaf cape on long falls. Stays with the Stellar. |
| 3 | Digger | Digs straight down through soil. |
| 4 | Tunneler | Drills sideways through soil. |
| 5 | Ramp builder | Lays 12 planks in a rising ramp. |
| 6 | Spring | Plants a pad that launches the Stellars behind. |
| 7 | Stopper | Stands with arms out and turns Stellars back. Tap again to release. |
| 8 | Freezer | Turns into a crystal block that others can walk on. |

Rock cannot be dug. Falls that are too long are fatal. Water is always fatal.

## Controls

| Action | Mouse and keyboard | Touch |
|---|---|---|
| Pick a job | Click a card, or keys 1, 2, 3... for the cards from left to right | Tap a card |
| Give the job | Click a Stellar | Tap a Stellar |
| Zoom | Mouse wheel | Pinch |
| Move the view | Right-drag or arrow keys | Drag with one finger |
| Whole level / close view | Double-click empty ground | Double-tap empty ground |
| Release a stopper | Click it with the Stopper card, or click twice | Tap it with the Stopper card, or tap twice |
| Pause | Space or P | Pause button |
| Speed 1x / 3x | F | Speed button |
| Restart | R | Restart button |
| Nuke (press twice) | N | Nuke button, twice |
| Finish once enough are saved | Enter | Finish level button |
| Menu (restart, levels, settings) | Esc | Menu button, top right |
| Mute | M | Settings |

On a phone, the camera starts close and follows the crowd. The web version goes fullscreen and turns to landscape on your first tap where the browser allows it. On iPhone, use Share, then Add to Home Screen for true fullscreen.

## Build and run

You need Rust 1.88 or later (edition 2024). Install it from https://rustup.rs.

### Windows, macOS and Linux

```
cargo run --release -p desktop
```

Add `-- --level 5` to start at level 5. The game finds the `assets` folder next to the executable or in the current directory.

On Linux, install the build packages first. The list is in `packaging/linux/BUILD.txt`. On Debian or Ubuntu:

```
sudo apt install pkg-config libx11-dev libxkbcommon-dev libwayland-dev libasound2-dev
```

To make a macOS app bundle, run `packaging/macos/make-app.sh` on a Mac. To make an AppImage, run `packaging/linux/make-appimage.sh` on Linux.

### Web (WebGPU, with a WebGL2 fallback)

```
rustup target add wasm32-unknown-unknown
bash shells/web/build.sh
cd shells/web/dist
python -m http.server 8000
```

Open http://localhost:8000. On Windows you can run `shells\web\build.ps1` instead of the bash script. Every push to `main` builds the web version and publishes it to GitHub Pages through `.github/workflows/pages.yml`.

### iPhone and iPad

The iOS app is a native UIKit host around a Rust static library. It does not use winit. You need a Mac with Xcode 16 and XcodeGen.

```
rustup target add aarch64-apple-ios aarch64-apple-ios-sim
bash shells/ios/build-rust.sh
cd shells/ios/App
xcodegen generate
open Stellings.xcodeproj
```

Pick your device and run. To build and install on a connected iPhone in one step, run `bash shells/ios/install-device.sh`. To send a build to TestFlight, run `bash shells/ios/upload-testflight.sh`. See `shells/ios/README.md` for details, including how to sign with another team.

### Android

You need the Android SDK, NDK 27 and cargo-ndk. See `shells/android/README.md` for the full steps. In short:

```
cargo install cargo-ndk
cd shells/android
gradle wrapper --gradle-version 8.11.1
./gradlew assembleRelease
```

## How it is built

| Folder | What it is |
|---|---|
| `crates/sim` | The rules. Deterministic integer simulation at 30 ticks per second, a pixel terrain bitmap and the level format. |
| `crates/render` | A small renderer on wgpu: terrain shading on the GPU and batched sprite quads from atlas pages. |
| `crates/game` | Everything platform-neutral: camera, interface, input, particles, and the feedback events for sound and haptics. |
| `crates/audio` | The SID chip emulator, the tracker, the music, the sound effects and the volume mixer. |
| `shells/*` | One thin host per platform: desktop (winit), web (wasm), iOS (UIKit) and Android. |
| `assets` | Sprite atlas pages, fonts and the level files. |
| `tools/gen_levels.py` | Generates the level files. |

Every level file holds a recorded solution. `cargo test -p sim` replays all of them and fails if any level cannot be won.

## Credits

Interface font: Fredoka, under the SIL Open Font License (see `assets/fonts/OFL.txt`).
