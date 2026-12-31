#!/bin/sh
set -eu

dir=$(cd "$(dirname "$0")" && pwd)
id=$(date +%Y%m%d-%H%M%S)-$$
src=${1:--}
wait=${2:-60}

mkdir -p "$dir/inbox"
if [ "$src" = - ]; then
  cat > "$dir/inbox/$id.py.tmp"
else
  cp "$src" "$dir/inbox/$id.py.tmp"
fi
mv "$dir/inbox/$id.py.tmp" "$dir/inbox/$id.py"

end=$(( $(date +%s) + wait ))
while [ "$(date +%s)" -lt "$end" ]; do
  for status in ok err; do
    if [ -f "$dir/outbox/$id.$status" ]; then
      cat "$dir/outbox/$id.$status"
      [ "$status" = ok ] && exit 0 || exit 1
    fi
  done
  sleep 0.2
done

if [ -f "$dir/inbox/$id.py" ]; then
  rm -f "$dir/inbox/$id.py"
  echo "Blender no tomó el script en ${wait}s; ¿está activo el puente? ($id)" >&2
else
  echo "Blender sigue ejecutando $id; el resultado quedará en outbox/" >&2
fi
exit 2
