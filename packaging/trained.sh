#!/bin/sh
set -eu

if [ $# -lt 2 ]; then
    echo "usage: trained.sh cargo COMMAND [OPTIONS]" >&2
    exit 2
fi

root=$(cd "$(dirname "$0")/.." && pwd)
flags=${RUSTFLAGS--C target-cpu=native}
built=${CARGO_TARGET_DIR:-$root/target}

case $built in
    /*) ;;
    *) built=$PWD/$built ;;
esac

measured=$built/measured
seen=$measured/seen
profile=$measured/seen.profdata
training=$measured/release/examples/training

major() {
    sed -n 's/.*LLVM version:\{0,1\} \([0-9]*\).*/\1/p' | head -n 1
}

merger() {
    compiler=$(rustc -vV)
    host=$(echo "$compiler" | sed -n 's/^host: //p')
    wanted=$(echo "$compiler" | major)

    for tool in "${LLVM_PROFDATA:-}" "$(rustc --print sysroot)/lib/rustlib/$host/bin/llvm-profdata" \
        "llvm-profdata-$wanted" llvm-profdata; do
        if [ -n "$tool" ] && command -v "$tool" >/dev/null 2>&1 &&
            [ "$("$tool" --version | major)" = "$wanted" ]; then
            command -v "$tool"
            return
        fi
    done

    echo "trained.sh: no llvm-profdata of LLVM $wanted; rustup has it as llvm-tools" >&2
    return 1
}

has_been_trained() {
    [ -n "$(find "$profile" -newer "$training" 2>/dev/null)" ]
}

train() {
    merge=$(merger) || return 1

    RUSTFLAGS="$flags -C profile-generate=$seen" cargo build --locked --release \
        --package vibeterm --example training --target-dir "$measured" || return 1

    if has_been_trained; then
        return 0
    fi

    rm -rf "$seen"
    "$training" || return 1
    "$merge" merge --output "$profile" "$seen"
}

if (cd "$root" && train); then
    export RUSTFLAGS="$flags -C profile-use=$profile"
else
    echo "trained.sh: building without a profile" >&2
fi

exec "$@"
