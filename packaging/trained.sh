#!/bin/sh
set -eu

if [ $# -lt 2 ]; then
    echo "usage: trained.sh cargo COMMAND [OPTIONS]" >&2
    exit 2
fi

root=$(cd "$(dirname "$0")/.." && pwd)
separator=$(printf '\037')
if [ -n "${CARGO_ENCODED_RUSTFLAGS+set}" ]; then
    flags=$CARGO_ENCODED_RUSTFLAGS
else
    flags=$(printf '%s' "${RUSTFLAGS--C target-cpu=native}" | tr -s ' \t\n' '\037\037\037')
    flags=${flags#"$separator"}
    flags=${flags%"$separator"}
fi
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

with_flag() {
    printf '%s' "${flags:+$flags$separator}-C$separator$1"
}

stays_offline() {
    if [ "${CARGO_NET_OFFLINE:-}" = true ]; then
        return 0
    fi

    for argument in "$@"; do
        case $argument in
            --) return 1 ;;
            --offline | --frozen) return 0 ;;
        esac
    done

    return 1
}

has_been_trained() {
    [ -n "$(find "$profile" -newer "$training" 2>/dev/null)" ]
}

train() {
    merge=$(merger) || return 1

    CARGO_ENCODED_RUSTFLAGS=$(with_flag "profile-generate=$seen") cargo build --locked --release \
        --package vibeterm --example training --target-dir "$measured" ${offline:+"$offline"} || return 1

    if has_been_trained; then
        return 0
    fi

    rm -rf "$seen"
    "$training" || return 1
    "$merge" merge --output "$profile" "$seen"
}

offline=
if stays_offline "$@"; then
    offline=--offline
fi

if (cd "$root" && train); then
    CARGO_ENCODED_RUSTFLAGS=$(with_flag "profile-use=$profile")
    export CARGO_ENCODED_RUSTFLAGS
else
    echo "trained.sh: building without a profile" >&2
fi

exec "$@"
