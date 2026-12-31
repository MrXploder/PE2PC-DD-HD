#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

if [[ "$(uname -sm)" == "Darwin arm64" ]]; then
    exec bash "$ROOT/setup-macos.sh" "$@"
fi

if [[ "$(uname -s)" != "Linux" ||
      "$(uname -m)" != "x86_64" ]]; then
    echo "Error: Steam Deck (Linux x86_64) required." >&2
    exit 1
fi

exec bash "$ROOT/setup-linux.sh" "$@"
