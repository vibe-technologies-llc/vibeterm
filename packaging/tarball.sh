#!/usr/bin/env bash
set -euo pipefail

output=${1:-$PWD/assets}
root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)

cd "$root"

version=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -n 1)
machine=$(uname -m)

if [ "$machine" = x86_64 ]; then
    machine=x86_64_v3
    export RUSTFLAGS="-C target-cpu=x86-64-v3"
fi

sh packaging/trained.sh cargo build --locked --release --package vibeterm

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
name=vibeterm-$version-$machine

sh packaging/install.sh "${CARGO_TARGET_DIR:-target}/release" "$work/$name"
mkdir -p "$output"
tar --owner=0 --group=0 --sort=name -C "$work" -czf "$output/$name.tar.gz" "$name"
