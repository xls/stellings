#!/usr/bin/env bash
# Builds the release binary and packs an AppImage. Run on Linux from anywhere.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../.." && pwd)"
out="$here/out"
appdir="$out/Stellings.AppDir"

cd "$root"
cargo build --release -p desktop
bin="$root/target/release/desktop"
[ -x "$bin" ] || { echo "binary not found: $bin" >&2; exit 1; }

rm -rf "$appdir"
mkdir -p "$appdir/usr/bin" "$appdir/usr/share/stellings/assets" \
         "$appdir/usr/share/applications" "$appdir/usr/share/metainfo"
install -m755 "$bin" "$appdir/usr/bin/stellings"
for d in fonts full levels terrain ambient; do
    cp -r "$root/assets/$d" "$appdir/usr/share/stellings/assets/$d"
done
install -m644 "$here/stellings.desktop" "$appdir/usr/share/applications/stellings.desktop"
install -m644 "$here/stellings.desktop" "$appdir/stellings.desktop"
install -m644 "$here/stellings.metainfo.xml" "$appdir/usr/share/metainfo/io.github.stellings.Stellings.metainfo.xml"

# Icon: use packaging/linux/stellings.png if present, else a 1x1 placeholder.
if [ -f "$here/stellings.png" ]; then
    cp "$here/stellings.png" "$appdir/stellings.png"
else
    printf 'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==' | base64 -d > "$appdir/stellings.png"
fi
ln -sf stellings.png "$appdir/.DirIcon"

cat > "$appdir/AppRun" <<'RUN'
#!/bin/sh
here="$(dirname "$(readlink -f "$0")")"
export APPDIR="${APPDIR:-$here}"
exec "$here/usr/bin/stellings" "$@"
RUN
chmod +x "$appdir/AppRun"

if command -v appimagetool >/dev/null 2>&1; then
    ARCH="$(uname -m)" appimagetool "$appdir" "$out/Stellings-$(uname -m).AppImage"
    echo "built $out/Stellings-$(uname -m).AppImage"
else
    echo "appimagetool not found; AppDir ready at $appdir"
fi
