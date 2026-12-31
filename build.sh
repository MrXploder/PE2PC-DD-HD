#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

if [[ "$(uname -sm)" == "Darwin arm64" ]]; then
    tools="${PE2_TOOLCHAIN_DIR:-$ROOT/toolchain/mac}"
    for file in rust/bin/rustc rust/bin/cargo llvm/bin/clang llvm/bin/llvm-ar \
                llvm/include/clang/Tooling/Tooling.h llvm/lib/libclangTooling.a; do
        [[ -f "$tools/$file" ]] || { echo "Missing $file. Run ./toolchain/setup.sh" >&2; exit 1; }
    done
    tools="$(cd "$tools" && pwd)"
    export PATH="$tools/rust/bin:$tools/llvm/bin:$PATH"
    export CARGO_HOME="$tools/cargo"
    export CC=clang CXX=clang++
    SDKROOT="$(xcrun --sdk macosx --show-sdk-path)"
    export SDKROOT
    cd "$ROOT/src"
    exec python3.12 tools/build.py "$@"
fi

if [[ "$(uname -s)" != "Linux" ||
      "$(uname -m)" != "x86_64" ]]; then
    echo "Error: Steam Deck (Linux x86_64) required." >&2
    exit 1
fi

if [[ ! -x "$ROOT/toolchain/cargo/bin/cargo" ||
      ! -x "$ROOT/toolchain/sysroot/usr/bin/clang" ||
      ! -d "$ROOT/toolchain/windows-sdk/sdk/lib/um/x86" ]]; then
    echo "Toolchain missing. Run ./toolchain/setup.sh" >&2
    exit 1
fi

source "$ROOT/toolchain/env.sh"

# Cargo builds Windows test binaries even on SteamOS.
export PATH="$PATH:$ROOT/src/tools"
export CARGO_TARGET_I686_PC_WINDOWS_MSVC_RUNNER="${CARGO_TARGET_I686_PC_WINDOWS_MSVC_RUNNER:-pe2-test-proton}"

install=1
explicit_install=0
validation=0
args=()

for arg in "$@"; do
    case "$arg" in
        --no-install)
            install=0
            ;;
        --install)
            explicit_install=1
            ;;
        --quick|--extended|quick|extended)
            validation=1
            install=0
            args+=("$arg")
            ;;
        --profile|--profile=*|--toolchain-check|--check|--test|-h|--help)
            install=0
            args+=("$arg")
            ;;
        *)
            args+=("$arg")
            ;;
    esac
done

if [[ "$install" == 1 || "$validation" == 1 && "$explicit_install" == 1 ]]; then
    args+=("--install")
fi

cd "$ROOT/src"
exec python3 tools/build.py "${args[@]}"
