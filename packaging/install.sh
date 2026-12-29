#!/bin/sh
set -eu

if [ $# -lt 2 ]; then
    echo "usage: install.sh BUILT-FOLDER DESTINATION [LICENCE-FOLDER] [ZSH-FOLDER]" >&2
    exit 2
fi

built=$1
destination=$2
licences=${3:-usr/share/licenses/vibeterm}
zsh=${4:-usr/share/zsh/site-functions}
packaging=$(cd "$(dirname "$0")" && pwd)
root=$(dirname "$packaging")
page=$(find "$built/build" -name vibeterm.1 -path '*vibeterm*' -exec ls -t {} + | head -n 1)

if [ -z "$page" ]; then
    echo "install.sh: no manual was built under $built/build" >&2
    exit 1
fi

written=$(dirname "$page")

install -Dm755 "$built/vibeterm" "$destination/usr/bin/vibeterm"
install -Dm644 "$packaging/vibeterm.desktop" "$destination/usr/share/applications/vibeterm.desktop"
install -Dm644 "$packaging/vibeterm.svg" "$destination/usr/share/icons/hicolor/scalable/apps/vibeterm.svg"
install -Dm644 "$packaging/org.vibeterm.Vibeterm.metainfo.xml" \
    "$destination/usr/share/metainfo/org.vibeterm.Vibeterm.metainfo.xml"
install -Dm644 "$page" "$destination/usr/share/man/man1/vibeterm.1"
install -Dm644 "$packaging/vibeterm-config.5" "$destination/usr/share/man/man5/vibeterm-config.5"
install -Dm644 "$written/vibeterm.bash" "$destination/usr/share/bash-completion/completions/vibeterm"
install -Dm644 "$written/_vibeterm" "$destination/$zsh/_vibeterm"
install -Dm644 "$written/vibeterm.fish" "$destination/usr/share/fish/vendor_completions.d/vibeterm.fish"
install -Dm644 "$root/README.md" "$destination/usr/share/doc/vibeterm/README.md"
install -Dm644 "$root/LICENSE" "$destination/$licences/LICENSE"
