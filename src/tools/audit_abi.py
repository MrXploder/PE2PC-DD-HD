"""Compare Clang diagnostics and complete record layouts for the migration."""
import argparse
import json
import os
import re
import subprocess
import sys
from collections import Counter
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from build import ARM64, I686
from build_game import ROOT, DECOMP
from probe_units import clang_args

WARN = ["-W" + name for name in (
    "int-conversion", "pointer-to-int-cast", "int-to-pointer-cast", "shorten-64-to-32",
    "implicit-function-declaration", "incompatible-function-pointer-types")]


def compile_unit(job):
    out, n, unit, target = job
    args = [a for a in clang_args(unit) if a not in ("-w", "-fsyntax-only")]
    if target == ARM64:
        args = [a for a in args if a not in ("-mno-sse", "-mno-mmx", "-fdata-sections")]
        args[args.index("--target=" + I686)] = "--target=" + ARM64
    args[1:1] = ["-c", "-o", os.devnull, *WARN, "-fno-caret-diagnostics", "-Xclang", "-fdump-record-layouts",
                 "-Xclang", "-fdump-record-layouts-complete"]
    result = subprocess.run(args, cwd=DECOMP, capture_output=True, text=True, errors="replace", timeout=90)
    prefix = out / f"{n}-{target}"
    prefix.with_suffix(".layout").write_text(result.stdout.replace(str(ROOT) + "/", ""))
    prefix.with_suffix(".log").write_text(result.stderr.replace(str(ROOT) + "/", ""))
    if result.returncode and (": error: " not in result.stderr or ": fatal error: " in result.stderr):
        raise RuntimeError(f"check {prefix}.log")


def records(text):
    result = {}
    seen = Counter()
    for block in text.split("*** Dumping AST Record Layout")[1:]:
        rows = block.split("*** Dumping IRgen", 1)[0].strip().splitlines()
        name = rows[0].split("| ", 1)[1]
        if name.startswith(("struct __NSConstantString_tag", "struct __va_list_tag")):
            continue
        if "sizeof=" not in rows[-1]:
            raise ValueError(name)
        seen[name] += 1
        result[name, seen[name]] = tuple(row.strip() for row in rows[1:])
    return result


def layout_shape(rows):
    size, fields = None, []
    for row in rows:
        offset, _, text = row.partition("|")
        text = text.strip()
        if text.startswith("[sizeof="):
            match = re.match(r"\[sizeof=(\d+),.*?align=(\d+)", text)
            size = (int(match[1]), int(match[2]))
        elif text:
            fields.append((offset.strip(), text.split()[-1]))
    return size, fields


def layout_differences(original, generated):
    def shapes(text):
        result, seen = {}, Counter()
        for (name, _), rows in records(re.sub(r"\((unnamed|anonymous)[^)]*\)", r"(\1)", text)).items():
            size, fields = layout_shape(rows)
            anonymous = "(unnamed)" in name or "(anonymous)" in name
            key = (name, tuple(f[1] for f in fields) if anonymous else ())
            seen[key] += 1
            result[key + (seen[key],)] = (size, fields)
        return result

    a, b = shapes(original), shapes(generated)
    result = []
    for key in sorted(a):
        name = key[0] if key[2] == 1 else f"{key[0]} #{key[2]}"
        if key not in b:
            result.append(f"{name}: missing from generated")
            continue
        (size_a, fields_a), (size_b, fields_b) = a[key], b[key]
        if size_a != size_b:
            result.append(f"{name}: size and alignment {size_a} versus {size_b}")
        for x, y in zip(fields_a, fields_b):
            if x != y:
                result.append(f"{name}.{x[1]}: offset {x[0]} versus {y[0]}")
    return result


def bits(rows):
    return tuple(r for r in rows or () if re.match(r"\d+:", r))


def compare(left, right):
    for key in sorted(left.keys() | right.keys()):
        a, b = left.get(key), right.get(key)
        if not a or not b:
            status = "missing"
        elif a == b:
            status = "same"
        else:
            status = "changed"
        yield key[0], status, bits(a) != bits(b), a, b


def review(line):
    if "function-pointer" in line or "implicit-function" in line:
        return "1.6 signatures and call ABI"
    if "pointer-to-int" in line or "int-to-pointer" in line:
        return "1.4 address conversion"
    if "shorten-64" in line:
        return "1.5 rule 5 width"
    return "1.5 manual source review"


def report(out, units):
    variants = {}
    totals = {}
    diagnostics = {}
    summaries = []
    for n, unit in enumerate(units):
        entry = dict(index=n, object=unit["object"], source=unit["source"])
        layouts = []
        for target in (I686, ARM64):
            prefix = out / f"{n}-{target}"
            counts = Counter()
            log = prefix.with_suffix(".log").read_text()
            if ": fatal error: " in log:
                raise ValueError(f"incomplete compilation: {prefix}")
            for line in log.splitlines():
                match = re.search(r": (warning|error): ", line)
                if not match:
                    continue
                level = match[1]
                flag = re.search(r"\[(-W[^]]+)\]$", line)
                kind = flag[1] if flag else level
                counts[level] += 1
                if flag:
                    counts[kind] += 1
                totals.setdefault(target, Counter())[kind] += 1
                diagnostics.setdefault((target, line), []).append(n)
            entry[target] = counts
            dump = prefix.with_suffix(".layout").read_text()
            if "*** Dumping AST Record Layout" not in dump:
                raise ValueError(f"missing AST dump: {prefix}")
            layouts.append(records(dump))
        for variant in compare(*layouts):
            variants.setdefault(variant, []).append(n)
        summaries.append(entry)

    def save(name, value):
        (out.parent / name).write_text(json.dumps(value, ensure_ascii=False, indent=1) + "\n")

    save("units.json", summaries)
    save("diagnostics.json", [dict(target=t, diagnostic=d, units=ids, review=review(d))
                              for (t, d), ids in diagnostics.items()])
    save("layouts.json", [dict(name=name, status=status, bit_changes=bits, i686=a, arm64=b,
                               units=ids, review="1.5 compare bit positions" if bits else "1.5 compare i686 offsets")
                          for (name, status, bits, a, b), ids in variants.items()])
    for t in totals:
        print(t, sum(bool(u[t]["error"]) for u in summaries), "failed",
              sum(u[t]["warning"] for u in summaries), "warnings", totals[t].most_common(12))
    print("records", Counter(v[1] for v in variants), "bit changes", sum(v[2] for v in variants))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--report-only", action="store_true")
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    out = args.output.resolve() / "raw"
    out.mkdir(parents=True, exist_ok=True)
    units = json.loads((ROOT / "snapshot/units.json").read_text())
    if args.report_only:
        return report(out, units)
    subprocess.run([sys.executable, ROOT / "tools/gen_port_headers.py"], check=True)
    with ThreadPoolExecutor(6) as pool:
        list(pool.map(compile_unit, ((out, n, u, t) for n, u in enumerate(units) for t in (I686, ARM64))))
    report(out, units)


if __name__ == "__main__":
    main()
