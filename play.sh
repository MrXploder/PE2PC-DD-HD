#!/usr/bin/env bash
set -euo pipefail
root="$(cd "$(dirname "$0")" && pwd)"
steam="${STEAM_COMPAT_CLIENT_INSTALL_PATH:-$HOME/.local/share/Steam}"
if [[ ! -d "$steam" && -d "$HOME/.steam/steam" ]]; then
    steam="$HOME/.steam/steam"
fi
if [[ ! -d "$steam" && -d "$HOME/.var/app/com.valvesoftware.Steam/.local/share/Steam" ]]; then
    steam="$HOME/.var/app/com.valvesoftware.Steam/.local/share/Steam"
fi
proton="${PROTON_PATH:-$steam/steamapps/common/Proton 10.0/proton}"
if [[ ! -x "$proton" && -z "${PROTON_PATH:-}" ]]; then
    proton="$steam/steamapps/common/Proton - Experimental/proton"
fi
disks="$root/disk"
disk1="$disks/1.chd"
disk2="$disks/2.chd"
if [[ ! -f "$disk1" || ! -f "$disk2" ]]; then
    message="No se encontraron los dos discos en la carpeta disk de PE2DD."
    if command -v kdialog >/dev/null; then kdialog --error "$message"; fi
    printf '%s\n' "$message" >&2
    exit 1
fi
if [[ ! -x "$proton" ]]; then
    printf '%s\n' "No se encontró Proton. Instala Proton 10.0 en Steam o define PROTON_PATH." >&2
    exit 1
fi
export STEAM_COMPAT_CLIENT_INSTALL_PATH="$steam"
export STEAM_COMPAT_DATA_PATH="$root/proton" SteamAppId=0 SteamGameId=0
export PE2_HOME="Z:$root/data" PE2_MODS=1 PE2_MODEL_DUMP=1
export PE2_MODEL_DUMP="${PE2_MODEL_DUMP:-1}"
cd "$root"
# Let Windows redirect the game's console directly; Proton may lose its
# inherited console handle when launching the GUI executable from Steam.
exec "$proton" run cmd.exe /c "Z:$root/play.cmd" >> "$root/game.log" 2>&1
