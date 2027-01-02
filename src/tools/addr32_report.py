"""Mach-O inventory before runtime linkage, scoped to each image and main."""
import re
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


# Match the types accepted by addr32's callCode. Only the result can be void.
_VALUE = r"(?:[iu](?:8|16|32|64)|p|f|d)"
_SIGNATURE = re.compile(rf"(?:v|{_VALUE})(?:_{_VALUE})*")


def validate_tables(rows, expected_pairs):
    """Check a complete inventory against unfiltered gen_units.unit_pairs.

    Return results, signatures and defects grouped by image. A single defect
    prevents publication of the entire set, even if some images are complete.
    """
    defects = defaultdict(list)
    expected = set()
    for unit, image in expected_pairs:
        key = image, unit["object"]
        if key in expected:
            defects[image].append(f"{key[1]}: duplicate expected pair")
        expected.add(key)

    if not expected:
        return [], {}, {pclink.MAIN: ["empty expected pair list"]}
    snapshot = pclink.snapshot_fingerprints()
    images = {image for image, _ in expected}
    for image in sorted(snapshot.keys() - images):
        defects[image].append("image missing from expected pairs")
    for image in sorted(images - snapshot.keys()):
        defects[image].append("missing snapshot fingerprint")

    seen = set()
    addresses = set()
    results = []
    signatures = {}
    for row in rows:
        image, obj = row["image"], row["object"]
        key = image, obj
        if key in seen:
            defects[image].append(f"{obj}: duplicate pair")
            continue
        seen.add(key)
        if key not in expected:
            defects[image].append(f"{obj}: unexpected pair")
            continue
        if row.get("compiled") is not True or row.get("generation_error") or row.get("compile_error"):
            defects[image].append(f"{obj}: compilation incomplete")
            continue
        if row.get("layout_errors") != []:
            defects[image].append(f"{obj}: layout mismatch or unchecked layout")
        if row.get("missing_static") != []:
            defects[image].append(f"{obj}: missing or unchecked statics: {row.get('missing_static')}")
        if not isinstance(row.get("functions"), list) or not isinstance(row.get("static_functions"), list):
            defects[image].append(f"{obj}: missing function inventory")
            continue
        if image not in snapshot:
            continue
        load, size = snapshot[image][:2]
        result = pclink.Result(image, obj)
        results.append(result)
        names = set()
        for function in row["functions"]:
            name, address = function.get("name"), function.get("address")
            if not isinstance(name, str) or not name.isascii() or not name.isidentifier():
                defects[image].append(f"{obj}: invalid function name {name!r}")
                continue
            names.add(name)
            if type(address) is not int or not 0 <= address <= 0xFFFFFFFF or not load <= address < load + size or address % 4:
                defects[image].append(f"{obj}: invalid address {address!r} for {name}")
                continue
            key = image, address
            if key in addresses:
                defects[image].append(f"{obj}: duplicate address 0x{address:08X}")
                continue
            addresses.add(key)
            result.thunks.append((address, pclink.native_fn(image, address, name)))
            signature = function.get("signature")
            if not isinstance(signature, str) or not _SIGNATURE.fullmatch(signature):
                defects[image].append(f"{obj}: invalid signature for {name} at 0x{address:08X}: {signature!r}")
            else:
                signatures[key] = signature
        for name in sorted(set(row["static_functions"]) - names):
            defects[image].append(f"{obj}: missing static entry {name}")

    for image, obj in sorted(expected - seen):
        defects[image].append(f"{obj}: missing pair")
    # Recompute the digest from actual bodies, including empty tables.
    for image, thunks in pclink.image_thunks(results).items():
        digest = pclink.thunks_digest([address for address, _ in thunks])
        if digest != snapshot[image][5]:
            defects[image].append(f"fingerprint mismatch: {digest} != {snapshot[image][5]}")
    if defects:
        return [], {}, dict(defects)
    return results, signatures, {}
