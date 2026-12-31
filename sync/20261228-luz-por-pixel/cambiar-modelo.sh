#!/usr/bin/env bash
set -euo pipefail

root="$(cd "$(dirname "$0")/../.." && pwd)"
model="$root/data/mods/pe2dd/models/9dfdb95656d65363.glb"
backup="$root/data/respaldos/models/9dfdb95656d65363-original.glb"
v07="$(ls "$root"/sync/20261228-mapas-originales/archivos/*-v07.glb)"
original_sha=8ea1887108d02cdb3d3cecb3e91b107b48ce63a44a5d182f99d7f008443e8cd9
v07_sha=f048513523d5152c9f69b4686aa899a9c88a51915124110f89985c2fea28a785

sha() { sha256sum "$1" | cut -d' ' -f1; }
fail() { echo "error: $*" >&2; exit 1; }

case "${1:-}" in
    v07)
        [[ "$(sha "$v07")" == "$v07_sha" ]] || fail "la v07 no tiene el SHA-256 esperado"
        if [[ ! -f "$backup" ]]; then
            [[ "$(sha "$model")" == "$original_sha" ]] || fail "el modelo instalado no es el original y no hay respaldo"
            mkdir -p "$(dirname "$backup")"
            cp -p "$model" "$backup"
        fi
        [[ "$(sha "$backup")" == "$original_sha" ]] || fail "el respaldo no es el original"
        cp "$v07" "$model.tmp"
        mv "$model.tmp" "$model"
        [[ "$(sha "$model")" == "$v07_sha" ]] || fail "la copia instalada no coincide con la v07"
        ;;
    original)
        [[ -f "$backup" ]] || fail "no hay respaldo en $backup"
        [[ "$(sha "$backup")" == "$original_sha" ]] || fail "el respaldo no es el original"
        cp "$backup" "$model.tmp"
        mv "$model.tmp" "$model"
        [[ "$(sha "$model")" == "$original_sha" ]] || fail "la copia instalada no coincide con el original"
        ;;
    *)
        fail "uso: $0 v07|original"
        ;;
esac
echo "instalado: $(sha "$model")"
