#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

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
        --check|--test|-h|--help)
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
