#!/usr/bin/env bash
# Builds the Rust static library (crate shells/ios, lib stellings_ios) for iOS.
#
# Usage:
#   bash shells/ios/build-rust.sh            all slices, release, plus StellingsCore.xcframework
#   bash shells/ios/build-rust.sh --debug    the same with the debug profile
#   bash shells/ios/build-rust.sh --xcode    only the slices of the current Xcode build (pre-build phase)
#
# Output (shells/ios/build):
#   ios/libstellings_ios.a          device, aarch64-apple-ios
#   ios-sim/libstellings_ios.a      simulator, aarch64-apple-ios-sim and x86_64-apple-ios (lipo)
#   StellingsCore.xcframework       both, with include/stellings.h
set -euo pipefail

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
OUT="$HERE/build"
LIB=libstellings_ios.a

# Xcode runs scripts with a minimal PATH.
export PATH="$HOME/.cargo/bin:$PATH"
if [ -f "$HOME/.cargo/env" ]; then . "$HOME/.cargo/env"; fi

export IPHONEOS_DEPLOYMENT_TARGET="${IPHONEOS_DEPLOYMENT_TARGET:-17.0}"

PROFILE=release
MODE=all
for arg in "$@"; do
  case "$arg" in
    --debug) PROFILE=debug ;;
    --xcode) MODE=xcode ;;
    *) echo "unknown argument: $arg" >&2; exit 2 ;;
  esac
done
if [ -n "${STELLINGS_RUST_PROFILE:-}" ]; then PROFILE="$STELLINGS_RUST_PROFILE"; fi
# A plain string: bash 3.2 on macOS rejects empty arrays under set -u.
RELEASE_FLAG=""
if [ "$PROFILE" = release ]; then RELEASE_FLAG="--release"; fi

build() {
  local triple="$1"
  rustup target add "$triple" >/dev/null 2>&1 || true
  ( cd "$ROOT" && cargo build -p ios --lib --target "$triple" $RELEASE_FLAG )
}

lib_path() {
  echo "$ROOT/target/$1/$PROFILE/$LIB"
}

# Copies one slice, or lipo-merges several, into $OUT/$1.
place() {
  local dest="$OUT/$1"; shift
  mkdir -p "$dest"
  if [ "$#" -eq 1 ]; then
    cp "$(lib_path "$1")" "$dest/$LIB"
  else
    local inputs=()
    for t in "$@"; do inputs+=("$(lib_path "$t")"); done
    lipo -create "${inputs[@]}" -output "$dest/$LIB"
  fi
}

if [ "$MODE" = xcode ]; then
  # Xcode sets PLATFORM_NAME (iphoneos or iphonesimulator), ARCHS and CONFIGURATION.
  # The Rust profile stays release in Xcode Debug builds: the game is too slow without optimization.
  # Set STELLINGS_RUST_PROFILE=debug to override.
  case "${PLATFORM_NAME:-iphoneos}" in
    iphoneos)
      build aarch64-apple-ios
      place ios aarch64-apple-ios
      ;;
    iphonesimulator)
      triples=()
      for a in ${ARCHS:-arm64}; do
        case "$a" in
          arm64) triples+=(aarch64-apple-ios-sim) ;;
          x86_64) triples+=(x86_64-apple-ios) ;;
        esac
      done
      if [ "${#triples[@]}" -eq 0 ]; then echo "no supported simulator arch in ARCHS: ${ARCHS:-}" >&2; exit 1; fi
      for t in "${triples[@]}"; do build "$t"; done
      place ios-sim "${triples[@]}"
      ;;
    *) echo "unsupported PLATFORM_NAME: $PLATFORM_NAME" >&2; exit 1 ;;
  esac
  exit 0
fi

for t in aarch64-apple-ios aarch64-apple-ios-sim x86_64-apple-ios; do build "$t"; done
place ios aarch64-apple-ios
place ios-sim aarch64-apple-ios-sim x86_64-apple-ios

rm -rf "$OUT/StellingsCore.xcframework"
xcodebuild -create-xcframework \
  -library "$OUT/ios/$LIB" -headers "$HERE/include" \
  -library "$OUT/ios-sim/$LIB" -headers "$HERE/include" \
  -output "$OUT/StellingsCore.xcframework"
echo "built $OUT/StellingsCore.xcframework ($PROFILE)"
