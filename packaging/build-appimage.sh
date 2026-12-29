#!/usr/bin/env bash
# Baut dist/Blockora-<arch>.AppImage.
# Aufruf: packaging/build-appimage.sh [x86_64|aarch64], ohne Angabe für diesen Rechner.
#
# Voraussetzungen: Rust stable, squashfs-tools, curl, python3 sowie
#   pip install cargo-zigbuild ziglang
# Zig linkt gegen eine alte glibc, damit das AppImage auch auf älteren
# Distributionen startet.
set -euo pipefail
cd "$(dirname "$0")/.."
glibc=2.31
host="$(uname -m)"
arch="${1:-$host}"
case "$arch" in
    x86_64) tag=x86-64 ;;
    aarch64) tag=AArch64 ;;
    *) echo "Unbekannte Architektur: $arch (x86_64 oder aarch64)" >&2; exit 1 ;;
esac
target=$arch-unknown-linux-gnu
work=target/appimage-$arch
out=dist/Blockora-$arch.AppImage
app=$work/AppDir

rustup target add $target >/dev/null
PKG_CONFIG_ALLOW_CROSS=1 cargo zigbuild --release --locked -p blockora --target $target.$glibc

rm -rf "$app"
mkdir -p "$app/usr/bin" "$app/usr/lib/fallback" "$app/usr/share/licenses" dist
cp target/$target/release/blockora "$app/usr/bin/"
cp packaging/missing-libs "$app/usr/bin/"
cp packaging/AppRun packaging/blockora.desktop packaging/blockora.svg "$app/"
ln -s blockora.svg "$app/.DirIcon"
cp crates/app/assets/fonts/Inter-LICENSE.txt "$app/usr/share/licenses/"
python3 packaging/licenses.py $target > "$app/usr/share/licenses/THIRD-PARTY.txt"

# Kleine Bibliotheken, die winit und wgpu erst zur Laufzeit laden. Grafiktreiber
# gehören nicht dazu, die muss immer das System stellen.
# Für eine fremde Architektur kommen sie aus dem Ubuntu-Archiv.
libs=
if [ "$arch" != "$host" ]; then
    libs=$work/libs
    [ -d "$libs" ] || packaging/fetch-libs.sh "$arch" "$libs"
fi
find_lib() {
    if [ -n "$libs" ]; then
        find "$libs" -name "$1" -print -quit
    else
        ldconfig -p | awk -v l="$1" -v t="$tag" '$1 == l && index($0, t) { print $NF; exit }'
    fi
}
for lib in libxkbcommon.so.0 libxkbcommon-x11.so.0 libxcb-xkb.so.1 libvulkan.so.1 \
           libwayland-client.so.0 libXcursor.so.1 libXi.so.6; do
    path="$(find_lib "$lib")"
    if [ -z "$path" ]; then
        echo "Hinweis: $lib fehlt auf dem Bausystem und wird nicht beigelegt" >&2
        continue
    fi
    mkdir -p "$app/usr/lib/fallback/$lib"
    cp -L "$path" "$app/usr/lib/fallback/$lib/$lib"
done

# Ein AppImage ist die Runtime mit angehängtem SquashFS.
runtime=$work/runtime-$arch
[ -s "$runtime" ] || curl -sSfL -o "$runtime" \
    "https://github.com/AppImage/type2-runtime/releases/download/continuous/runtime-$arch"
rm -f "$work/app.squashfs"
mksquashfs "$app" "$work/app.squashfs" -root-owned -noappend -comp zstd -quiet -no-progress
cat "$runtime" "$work/app.squashfs" > "$out"
chmod +x "$out"
ls -lh "$out"
