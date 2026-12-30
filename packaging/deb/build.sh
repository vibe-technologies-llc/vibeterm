#!/usr/bin/env bash
set -euo pipefail

output=${1:-$PWD/assets}
root=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)

cd "$root"

declared=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -n 1)
version="${declared//-/\~}-1"
architecture=$(dpkg --print-architecture)
built=${CARGO_TARGET_DIR:-target}/release

if [ "$architecture" = amd64 ]; then
    export RUSTFLAGS="-C target-cpu=x86-64-v3"
fi

sh packaging/trained.sh cargo build --locked --release --package vibeterm

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
stage=$work/vibeterm

sh packaging/install.sh "$built" "$stage" usr/share/doc/vibeterm usr/share/zsh/vendor-completions
mv "$stage/usr/share/doc/vibeterm/LICENSE" "$stage/usr/share/doc/vibeterm/copyright"
find "$stage/usr/share/man" -type f -exec gzip -9n {} +

mkdir -p "$work/links/debian" "$stage/DEBIAN"
printf 'Source: vibeterm\n\nPackage: vibeterm\nArchitecture: any\n' >"$work/links/debian/control"
program=$(realpath "$built/vibeterm")
libraries=$(cd "$work/links" && dpkg-shlibdeps -O -e"$program" | sed -n 's/^shlibs:Depends=//p')

{
    printf 'Package: vibeterm\n'
    printf 'Version: %s\n' "$version"
    printf 'Architecture: %s\n' "$architecture"
    printf 'Maintainer: vibeterm\n'
    printf 'Section: x11\n'
    printf 'Priority: optional\n'
    printf 'Installed-Size: %s\n' "$(du -sk "$stage" | cut -f1)"
    printf 'Depends: %s, hicolor-icon-theme, libvulkan1, fonts-dejavu-core | fonts-noto-mono\n' "$libraries"
    printf 'Recommends: mesa-vulkan-drivers, fonts-noto-color-emoji, xdg-utils\n'
    printf 'Provides: x-terminal-emulator\n'
    printf 'Homepage: https://github.com/vibe-technologies-llc/vibeterm\n'
    printf 'Description: terminal for Wayland, drawn with Vulkan and built for low latency\n'
    printf ' It shows a key pressed at the next refresh, and has the pictures, keys and\n'
    printf ' notifications that coding harnesses ask for.\n'
} >"$stage/DEBIAN/control"

mkdir -p "$output"
dpkg-deb --root-owner-group --build "$stage" "$output/vibeterm_${version}_$architecture.deb"
