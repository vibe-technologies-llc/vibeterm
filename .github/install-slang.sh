#!/bin/sh
set -eu

version=2026.23
sum=04b9bb43ec35431dac1d2edf3579885cdc2275be10b5d4e5f9581274f9243331
folder=${1:-$HOME/.local/slang}
archive=slang-$version-linux-x86_64.tar.gz

mkdir -p "$folder"
curl --fail --silent --show-error --location --retry 3 --output "$folder/$archive" \
    "https://github.com/shader-slang/slang/releases/download/v$version/$archive"
printf '%s  %s\n' "$sum" "$folder/$archive" | sha256sum --check --quiet
tar -xzf "$folder/$archive" -C "$folder"
rm "$folder/$archive"

if [ -n "${GITHUB_PATH:-}" ]; then
    printf '%s\n' "$folder/bin" >>"$GITHUB_PATH"
fi

"$folder/bin/slangc" -version
