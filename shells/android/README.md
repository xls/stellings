# Stellings for Android

This folder contains the Android shell: a Rust library (`libstellings_android.so`) and a minimal Gradle project that packages it into an APK. The game runs on phones, tablets and foldables, in landscape and portrait, in fullscreen and in multi-window mode.

## Design

- Activity: a subclass of `android.app.NativeActivity` (`app/src/main/java/com/example/stellings/MainActivity.java`). The Rust side uses the `android-activity` crate with the `native-activity` feature.
- NativeActivity is part of Android. It needs no AndroidX library and no C glue code. GameActivity compiles C glue in the Rust build, so `cargo check` needs the NDK. The game needs no text input, so the IME support of GameActivity gives no advantage.
- Surface: the shell creates the wgpu surface from the `ANativeWindow`. When Android destroys the window, the shell drops the game. When a new window comes, the shell creates the game again and restores the level index. See "Open issues".
- Rotation, fold, unfold and multi-window resize: `android:configChanges` keeps the activity alive. The shell calls `Game::resize`, `Game::set_ui_scale` (dpi / 160) and `Game::set_safe_area`.
- Safe area: `MainActivity` reads the visible system bar insets and the display cutout insets on each layout, and sends them to Rust when they change.
- Touch: each Android pointer id goes to `Game::touch` as the touch id.
- Back: the back key and the back gesture (`OnBackInvokedCallback`, API 33 and higher) send `Key::Pause`. The shell joins two back signals that come less than 300 ms apart.
- Haptics: the shell calls `View.performHapticFeedback(int)` on the window decor view, on the Java main thread. This uses the system haptic setting and needs no `VIBRATE` permission. The shell reads each constant from `HapticFeedbackConstants` by name and uses the first one that the device API level supports:

| Game haptic | Constants, first choice first |
|---|---|
| Selection | `SEGMENT_TICK` (API 34), `CLOCK_TICK` |
| Light | `KEYBOARD_TAP` |
| Medium | `CONTEXT_CLICK` (API 23), `VIRTUAL_KEY` |
| Heavy | `LONG_PRESS` |
| Success | `CONFIRM` (API 30), `VIRTUAL_KEY` |
| Error | `REJECT` (API 30), `LONG_PRESS` |

- Sound and music: `route_audio` in `src/lib.rs` (marked `AUDIO HOOK`) receives these events. It does nothing until the audio crate is connected.
- Assets: Gradle copies `assets/fonts/Fredoka.ttf`, `assets/fonts/Fredoka-Bold.ttf`, the atlas pages in `assets/full` (without `stardust.json`) and `assets/levels/*.json` into the APK. The shell lists the `full` and `levels` folders with the AssetManager and sorts the file names.

## Requirements

- Rust 1.85 or higher, with the Android targets:
  `rustup target add aarch64-linux-android x86_64-linux-android`
- cargo-ndk 3 or higher: `cargo install cargo-ndk`
- JDK 17 or higher.
- Gradle 8.10 or higher (for JDK 23), or Android Studio.
- Android SDK with platform `android-35` and build-tools `35.0.0`.
- Android NDK `27.2.12479018` (r27c). Another NDK version also works if you change `ndkVersion` in `app/build.gradle.kts`.
- Minimum Android version: 8.0 (API 26). The audio crate uses AAudio, which needs API 26.

## Build

1. Install the NDK with the SDK manager:
   `sdkmanager "ndk;27.2.12479018"`
2. Set `ANDROID_HOME` to the SDK folder. Alternatively, write `sdk.dir=<SDK folder>` in `shells/android/local.properties`.
3. If the folder has no Gradle wrapper, create it once in `shells/android`:
   `gradle wrapper --gradle-version 8.11.1`
4. Build the APK in `shells/android`:
   `gradlew assembleRelease`
5. Install the APK on a connected device:
   `adb install -r app/build/outputs/apk/release/app-release.apk`

The release APK uses the debug key. Use a real key before you publish.

To build for the emulator too, set `stellings.abis=arm64-v8a,x86_64` in `gradle.properties`.

To build only the Rust library:

```
cargo ndk --platform 26 -t arm64-v8a -o shells/android/app/build/generated/rustJniLibs build --release -p android
```

To check the Rust code without the NDK:

```
cargo check -p android --target aarch64-linux-android
```

## Logs

```
adb logcat -s stellings
```

## Open issues

- The game crate cannot take a new surface. When Android destroys the window (app goes to the background), the shell drops the game. When the app returns, the level starts again. The fix needs `Game::release_surface` and `Game::attach_surface` in the game crate. The markers `SURFACE SWAP` in `src/lib.rs` show where to call them.
- A fold hinge in the middle of the screen is not reported. Safe area insets apply to the screen edges only.
- Rounded screen corners are not included in the safe area.
