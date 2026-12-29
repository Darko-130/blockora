#!/usr/bin/env bash
# Lädt die Reserve-Bibliotheken für eine fremde Architektur aus Ubuntu 22.04,
# ohne das Bausystem zu verändern. Aufruf: fetch-libs.sh aarch64 ZIELORDNER
# Braucht apt und das Paket ubuntu-keyring.
set -euo pipefail
case "$1" in
    aarch64) deb=arm64; url=http://ports.ubuntu.com/ubuntu-ports ;;
    x86_64) deb=amd64; url=http://archive.ubuntu.com/ubuntu ;;
    *) echo "Unbekannte Architektur: $1" >&2; exit 1 ;;
esac
tmp="$(mktemp -d)"; trap 'rm -rf "$tmp"' EXIT
mkdir -p "$tmp"/{lists/partial,cache/archives/partial,parts,debs,root}
touch "$tmp/status"
key=/usr/share/keyrings/ubuntu-archive-keyring.gpg
for suite in jammy jammy-updates; do
    echo "deb [arch=$deb signed-by=$key] $url $suite main universe"
done > "$tmp/sources.list"
cat > "$tmp/apt.conf" <<CONF
APT::Architecture "$deb"; APT::Architectures { "$deb"; }; APT::Sandbox::User "";
Dir::State "$tmp"; Dir::State::status "$tmp/status"; Dir::Cache "$tmp/cache";
Dir::Etc::sourcelist "$tmp/sources.list"; Dir::Etc::sourceparts "$tmp/parts"; Dir::Etc::parts "$tmp/parts";
CONF
export APT_CONFIG="$tmp/apt.conf"
apt-get update -qq
(cd "$tmp/debs" && apt-get download -qq libxkbcommon0 libxkbcommon-x11-0 libxcb-xkb1 \
    libvulkan1 libwayland-client0 libxcursor1 libxi6)
for d in "$tmp"/debs/*.deb; do dpkg-deb -x "$d" "$tmp/root"; done
mkdir -p "$2"
cp -a "$tmp"/root/usr/lib/*-linux-gnu/. "$2/"
