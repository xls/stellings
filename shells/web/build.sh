#!/usr/bin/env bash
# Builds the web version into shells/web/dist.
# Needs: rustup target wasm32-unknown-unknown, python3. Installs wasm-bindgen-cli when missing.
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../.." && pwd)"
dist="$here/dist"
cd "$root"

# Release profile for the web build only.
export CARGO_PROFILE_RELEASE_OPT_LEVEL=s
export CARGO_PROFILE_RELEASE_LTO=true
export CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1

rustup target add wasm32-unknown-unknown >/dev/null 2>&1 || true
cargo build -p web --release --target wasm32-unknown-unknown

# wasm-bindgen-cli must match the wasm-bindgen crate version in Cargo.lock exactly.
want="$(grep -A1 '^name = "wasm-bindgen"$' Cargo.lock | sed -n 's/^version = "\(.*\)"$/\1/p')"
have="$(wasm-bindgen --version 2>/dev/null | awk '{print $2}' || true)"
if [ "$have" != "$want" ]; then
  echo "installing wasm-bindgen-cli $want (found '${have:-none}')"
  cargo install wasm-bindgen-cli --version "$want" --locked
fi

rm -rf "$dist"
mkdir -p "$dist"
wasm-bindgen --target web --no-typescript --out-dir "$dist" --out-name stellings \
  "target/wasm32-unknown-unknown/release/stellings.wasm"

if command -v wasm-opt >/dev/null 2>&1; then
  echo "running wasm-opt"
  wasm-opt -Os --enable-bulk-memory --enable-nontrapping-float-to-int --enable-sign-ext \
    --enable-mutable-globals --enable-reference-types --enable-multivalue \
    -o "$dist/stellings_bg.wasm" "$dist/stellings_bg.wasm"
fi

cp "$here/index.html" "$here/loader.js" "$here/manifest.webmanifest" "$dist/"
# privacy policy and privacy choices pages, linked from the App Store
cp "$here/pages/privacy.html" "$here/pages/privacy-choices.html" "$here/pages/support.html" "$dist/"
# stamp a build id into the URLs so cached files from older builds are never mixed with new ones
build_id="${GITHUB_SHA:-$(date +%s)}"
build_id="${build_id:0:12}"
sed -i.bak "s/__BUILD__/$build_id/g" "$dist/index.html" "$dist/loader.js" && rm -f "$dist"/*.bak
echo "build id $build_id"

py="$(command -v python3 || command -v python)"
"$py" - "$root/assets" "$dist/assets" <<'PY'
import json, os, shutil, sys
src, dst = sys.argv[1], sys.argv[2]
def copy(rel):
    os.makedirs(os.path.dirname(os.path.join(dst, rel)), exist_ok=True)
    shutil.copyfile(os.path.join(src, rel), os.path.join(dst, rel))
fonts = ["fonts/Fredoka.ttf", "fonts/Fredoka-Bold.ttf", "fonts/OFL.txt"]
for f in fonts:
    copy(f)
sprites = []
for name in sorted(os.listdir(os.path.join(src, "full"))):
    if not name.endswith(".json"):
        continue
    with open(os.path.join(src, "full", name), encoding="utf-8") as fh:
        image = (json.load(fh).get("meta") or {}).get("image")
    if not image:
        continue
    sprites.append({"json": "full/" + name, "image": "full/" + image})
    copy("full/" + name)
    copy("full/" + image)
levels = ["levels/" + n for n in sorted(os.listdir(os.path.join(src, "levels"))) if n.endswith(".json")]
for l in levels:
    copy(l)
terrain = ["terrain/" + n for n in sorted(os.listdir(os.path.join(src, "terrain"))) if n.endswith(".png")]
for t in terrain:
    copy(t)
manifest = {"font": fonts[0], "bold_font": fonts[1], "sprites": sprites, "levels": levels, "terrain": terrain}
if os.path.isfile(os.path.join(src, "ambient", "ambient.json")):
    copy("ambient/ambient.json")
    copy("ambient/ambient.png")
    manifest["ambient"] = {"json": "ambient/ambient.json", "image": "ambient/ambient.png"}
with open(os.path.join(dst, "manifest.json"), "w", encoding="ascii", newline="\n") as fh:
    json.dump(manifest, fh, indent=1)
    fh.write("\n")
print("manifest: %d atlas pages, %d levels, %d terrain textures" % (len(sprites), len(levels), len(terrain)))
PY

echo "built $dist"
