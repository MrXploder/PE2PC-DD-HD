import argparse
import json
import re
import sys
from pathlib import Path


def clean(value):
    if isinstance(value, dict):
        return {key: clean(item) for key, item in value.items() if not key.startswith("_")}
    if isinstance(value, list):
        return [clean(item) for item in value]
    if isinstance(value, str) and re.search(r"0x[0-9a-f]{9}", value, re.I):
        raise ValueError("posible puntero del proceso")
    return value


def read(path):
    rows = []
    lines = path.read_text(encoding="utf-8").splitlines()
    for line, raw in enumerate(lines, 1):
        try:
            row = clean(json.loads(raw))
            if not isinstance(row, dict):
                raise ValueError("se esperaba un objeto")
            kind = row.get("type")
            if line == 1:
                if kind != "case" or row.get("version") != 1:
                    raise ValueError("cabecera inválida")
                for key in ("name", "revision", "architecture", "config", "seed", "inputs"):
                    if key not in row:
                        raise ValueError(f"falta {key}")
                del row["revision"], row["architecture"]
            elif kind == "end":
                if line != len(lines) or row.get("count") != line - 2:
                    raise ValueError("final o recuento inválido")
                if row.get("status") not in ("ok", "fail", "skipped"):
                    raise ValueError("estado inválido")
                if row["status"] != "ok" and not row.get("reason"):
                    raise ValueError("falta motivo")
            elif kind in ("event", "state"):
                field = "data" if kind == "event" else "fields"
                if type(row.get("seq")) is not int or row["seq"] != line - 1:
                    raise ValueError("secuencia inválida")
                if not row.get("name") or not isinstance(row.get(field), dict):
                    raise ValueError("registro inválido")
            else:
                raise ValueError("tipo inválido")
            rows.append(row)
        except json.JSONDecodeError as error:
            reason = "registro truncado" if line == len(lines) else "JSON inválido"
            raise ValueError(f"{path}:{line}: {reason}") from error
        except ValueError as error:
            raise ValueError(f"{path}:{line}: {error}") from error
    if not rows or rows[-1]["type"] != "end":
        raise ValueError(f"{path}:{len(lines)+1}: final ausente")
    return rows


def difference(left, right, path="$"):
    if type(left) != type(right):
        return path
    if isinstance(left, dict):
        for key in sorted(left.keys() | right.keys()):
            field = f"{path}.{key}"
            if key not in left or key not in right:
                return field
            result = difference(left[key], right[key], field)
            if result:
                return result
    elif isinstance(left, list):
        for index, (a, b) in enumerate(zip(left, right)):
            result = difference(a, b, f"{path}[{index}]")
            if result:
                return result
        if len(left) != len(right):
            return f"{path}[{min(len(left), len(right))}]"
    elif left != right:
        return path


def compare(first, second):
    a, b = read(first), read(second)
    field = difference(a[0], b[0])
    if field:
        return 2, f"línea 1: {field}: condiciones distintas"
    for path, rows in ((first, a), (second, b)):
        if rows[-1]["status"] == "skipped":
            return 3, f"{path}: pendiente: {rows[-1]['reason']}"
    for index, (left, right) in enumerate(zip(a[1:], b[1:]), 1):
        field = difference(left, right)
        if not field:
            continue
        location = " / ".join(
            f"{path}:{index+1} seq={row.get('seq', 'end')}"
            for path, row in ((first, left), (second, right))
        )
        if "end" in (left["type"], right["type"]) and left["type"] != right["type"]:
            extra = first if right["type"] == "end" else second
            return 1, f"{location}: registros de más en {extra}"
        if index + 1 < min(len(a), len(b)):
            if (not difference(left, dict(b[index+1], seq=index))
                    and not difference(right, dict(a[index+1], seq=index))):
                return 1, f"{location}: registros intercambiados"
        return 1, f"{location}: {field}: valor distinto"
    return 0, "coinciden"


def replay(path):
    done = None
    mismatch = None
    for line, raw in enumerate(path.read_text(encoding="utf-8", errors="replace").splitlines(), 1):
        match = re.search(r"pe2: replay: (out of step at|done at) update (\d+)", raw)
        if match:
            if match[1] == "done at":
                done = int(match[2])
            elif mismatch is None:
                mismatch = (line, int(match[2]))
    if done is None:
        return 2, f"{path}: final de reproducción ausente"
    if mismatch:
        return 1, f"{path}:{mismatch[0]}: posición u orientación distinta en actualización {mismatch[1]}"
    return 0, f"reproducción completa en actualización {done}"


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("paths", nargs="+", type=Path)
    parser.add_argument("--replay", action="store_true")
    args = parser.parse_args()
    if len(args.paths) != (1 if args.replay else 2):
        parser.error("se requiere un registro de reproducción o dos casos")
    try:
        code, message = replay(*args.paths) if args.replay else compare(*args.paths)
    except (ValueError, OSError) as error:
        code, message = 2, str(error)
    print(message)
    return code


if __name__ == "__main__":
    sys.exit(main())
