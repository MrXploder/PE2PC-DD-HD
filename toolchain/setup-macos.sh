#!/usr/bin/env bash
set -euo pipefail
[[ "$(uname -sm)" == "Darwin arm64" ]] || exit 1
root="$(cd "$(dirname "$0")" && pwd)"
dest="${PE2_TOOLCHAIN_DIR:-$root/mac}"
mkdir -p "$dest/cache"
cd "$dest"
while read -r hash file; do
    case "$file" in
        LLVM-*) url=https://github.com/llvm/llvm-project/releases/download/llvmorg-22.1.8 ;;
        *) url=https://static.rust-lang.org/dist ;;
    esac
    if [[ ! -f cache/$file ]]; then
        curl -fsSL --retry 2 -o "cache/$file.part" "$url/$file"
        mv "cache/$file.part" "cache/$file"
    fi
    printf '%s  cache/%s\n' "$hash" "$file" | shasum -a 256 -c -
    if [[ "$file" == LLVM-* ]]; then
        mkdir -p llvm
        tar -xf "cache/$file" -C llvm --strip-components 1
    else
        mkdir -p rust
        case "$file" in
            rust-std-*) component=rust-std-aarch64-apple-darwin ;;
            rustfmt-*|clippy-*) component="${file%%-*}-preview" ;;
            *) component="${file%%-*}" ;;
        esac
        tar -xf "cache/$file" -C rust --strip-components 2 "${file%.tar.xz}/$component"
    fi
done < "$root/manifests/macos-arm64.sha256"
