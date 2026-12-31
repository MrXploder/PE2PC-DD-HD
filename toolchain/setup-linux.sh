#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
DEST="${PE2_TOOLCHAIN_DIR:-$ROOT}"

RUST_VERSION="1.100.1"
XWIN_VERSION="0.10.0"
SDK_VERSION="10.0.26100"
CRT_VERSION="14.44.17.14"
TARGET="i686-pc-windows-msvc"

mkdir -p "$DEST"/{packages,sysroot,bin,cargo,rustup}

download() {
    local url="$1"
    local output="$2"
    local hash="$3"

    if [[ ! -f "$output" ]]; then
        curl -fL --retry 3 "$url" -o "$output.tmp"
        mv "$output.tmp" "$output"
    fi

    printf '%s  %s\n' "$hash" "$output" | sha256sum -c -
}

echo "=== LLVM packages ==="

while read -r name hash url; do
    [[ -z "$name" ]] && continue

    package="$DEST/packages/${url##*/}"

    download "$url" "$package" "$hash"

    tar --zstd -xf "$package" \
        -C "$DEST/sysroot" \
        --exclude='.PKGINFO' \
        --exclude='.BUILDINFO' \
        --exclude='.MTREE' \
        --exclude='.INSTALL'

done < "$ROOT/manifests/steamos-x86_64.lock"

echo "=== Rust ==="

export RUSTUP_HOME="$DEST/rustup"
export CARGO_HOME="$DEST/cargo"
export PATH="$CARGO_HOME/bin:$PATH"

if [[ ! -x "$CARGO_HOME/bin/rustup" ]]; then
    curl -fL --retry 3 \
        https://sh.rustup.rs \
        -o "$DEST/rustup-install.sh"

    sh "$DEST/rustup-install.sh" \
        -y \
        --no-modify-path \
        --profile minimal \
        --default-toolchain none
fi

rustup toolchain install "$RUST_VERSION" \
    --profile minimal

rustup default "$RUST_VERSION"
rustup component add rustfmt clippy
rustup target add "$TARGET"

echo "=== Xwin ==="

XWIN_ARCHIVE="xwin-${XWIN_VERSION}-x86_64-unknown-linux-musl.tar.gz"

read -r XWIN_HASH _ < "$ROOT/manifests/xwin-linux.sha256"

download \
    "https://github.com/Jake-Shadle/xwin/releases/download/${XWIN_VERSION}/${XWIN_ARCHIVE}" \
    "$DEST/$XWIN_ARCHIVE" \
    "$XWIN_HASH"

if [[ ! -x "$DEST/bin/xwin" ]]; then
    tar -xzf "$DEST/$XWIN_ARCHIVE" \
        -C "$DEST/bin" \
        --strip-components=1 \
        "${XWIN_ARCHIVE%.tar.gz}/xwin"
fi

echo "=== Windows SDK ==="

if [[ ! -d "$DEST/windows-sdk/crt/lib/x86" ||
      ! -d "$DEST/windows-sdk/sdk/lib/um/x86" ]]; then

    "$DEST/bin/xwin" \
        --arch x86 \
        --sdk-version "$SDK_VERSION" \
        --crt-version "$CRT_VERSION" \
        --cache-dir "$DEST/windows-cache" \
        --http-retry 3 \
        splat \
        --output "$DEST/windows-sdk"
fi

if [[ "$DEST" != "$ROOT" ]]; then
    cp "$ROOT/env.sh" "$DEST/env.sh"
fi

echo "=== Installation complete ==="
echo "$DEST"

