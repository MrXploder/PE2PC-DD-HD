"""Mach-O inventory before runtime linkage, scoped to each image and main."""
import subprocess
from collections import defaultdict

import pclink


def static_inventory(images):
    expected = defaultdict(set)
    for image in images:
        for sym in pclink.elf_symbols(image):
            if sym.is_local and sym.typed_func and sym.name.isidentifier():
                expected[image, sym.file.removeprefix("build/USA/src/").removesuffix(".i")].add(sym.name)
    return expected


def inventory(rows, directory, env, expected, target, generated=None):
    exports = defaultdict(set)
    imports = defaultdict(set)
    for row in rows:
        image, unit = row["image"], row["object"]
        local = set()
        functions = set()
        row["functions"] = []
        if row["compiled"]:
            path = directory / image / (unit + ".o")
            result = subprocess.run(["llvm-nm", "-P", path], env=env, check=True, text=True, capture_output=True)
            for line in result.stdout.splitlines():
                name, kind, *_ = line.split()
                if kind in ("t", "T"):
                    functions.add(pclink.c_name(name, target))
                if kind == "U":
                    imports[image].add(name)
                elif kind == "t":
                    local.add(pclink.c_name(name, target))
                elif kind.isupper():
                    exports[image].add(name)
            if generated is not None:
                table = generated / image / unit / "signatures.tsv"
                for line in table.read_text().splitlines():
                    name, addr, signature = line.split("\t")
                    if name in functions:
                        row["functions"].append(dict(name=name, address=int(addr), signature=signature or None))
        names = expected[image, unit]
        row["static_functions"] = sorted(names)
        row["missing_static"] = sorted(names - local) if row["compiled"] else None
    return {image: sorted(imports[image] - exports[image] - exports["main"])
            for image in sorted({row["image"] for row in rows})}


def image_summary(rows):
    """Candidate masks only. A partial digest must never reach the runtime."""
    results = []
    summary = {}
    for row in rows:
        image = row["image"]
        stats = summary.setdefault(image, dict(pairs=0, compiled=0, compile_seconds=0.0))
        stats["pairs"] += 1
        stats["compiled"] += int(row["compiled"])
        stats["compile_seconds"] += row["compile_seconds"] or 0
        thunks = [(f["address"], pclink.native_fn(image, f["address"], f["name"])) for f in row["functions"]]
        results.append(pclink.Result(image, row["object"], thunks=thunks))
    for image, fingerprint in pclink.fingerprint_inventory(results).items():
        summary[image]["fingerprint"] = fingerprint
    return summary
