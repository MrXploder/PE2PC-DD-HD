#!/usr/bin/env bash
cd "$(dirname "$0")/.."
out=sync/deck.txt
pfx=proton/pfx/drive_c
limit() { if command -v timeout >/dev/null; then timeout 120 "$@"; else "$@"; fi; }
{
    echo "## fecha"; date
    echo "## sistema"; uname -srm; grep -E '^(NAME|VERSION_ID)=' /etc/os-release
    echo "## herramientas de linux"
    for t in python3 clang clang-cl llvm-lib lld-link cargo rustc wine distrobox podman; do
        printf '%s: %s\n' "$t" "$(command -v "$t" || echo no)"
    done
    echo "## prefijo de proton"
    ls "$pfx" "$pfx/Program Files" "$pfx/Program Files (x86)" "$pfx/users/steamuser" 2>&1
    echo "## ejecutables de compilacion en el prefijo"
    find "$pfx" -maxdepth 7 -iregex '.*/\(clang\|clang-cl\|llvm-lib\|lld-link\|link\|cl\|python\|cargo\|rustc\)\.exe' 2>/dev/null | head -40
    echo "## otros prefijos de wine"
    ls -d ~/.wine ~/.local/share/wineprefixes/* 2>/dev/null
    echo "## xwin y distrobox"
    ls ~/xwin 2>&1 | head; distrobox list 2>&1 | head
    echo "## historial de comandos"
    cat ~/.bash_history ~/.zsh_history ~/.local/share/fish/fish_history 2>/dev/null | grep -iE 'build_game|gen_units|cargo (build|check)|proton|wine|clang|xwin' | tail -40
    echo "## sesiones de codex"
    limit grep -rlF build_game ~/.codex 2>/dev/null | head -20 | limit python3 -c '
import re, sys
seen = set()
for path in sys.stdin.read().split():
    text = open(path, errors="replace").read()
    for m in re.finditer(r"build_game|gen_units|cargo build", text):
        line = text[max(0, m.start() - 160):m.end() + 160].replace("\\n", " ")
        if line not in seen and len(seen) < 40:
            seen.add(line)
            print(line)
' 
} > "$out" 2>&1
echo "Listo: $out. Ahora: git add $out && git commit -m 'chore(sync): informe de la deck' && git push"
