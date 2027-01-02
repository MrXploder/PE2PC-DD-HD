"""Mach-O inventory before runtime linkage, scoped to each image and main."""
import re
import subprocess
from collections import defaultdict
from pathlib import Path

import pclink


def static_inventory(images):
    expected = defaultdict(set)
    for image in images:
        for sym in pclink.elf_symbols(image):
            if sym.is_local and sym.typed_func and sym.name.isidentifier():
                expected[image, sym.file.removeprefix("build/USA/src/").removesuffix(".i")].add(sym.name)
    return expected


def reserved_symbols(path):
    symbols = []
    for line in Path(path).read_text().splitlines():
        name, address, flags, file, image = line.split("\t")
        symbols.append(dict(name=name, address=int(address, 16), function="f" in flags, local="l" in flags,
                            object=file.removeprefix("build/USA/src/").removesuffix(".i"), image=image))
    return symbols


def in_port_code(address):
    return pclink.PORT_BASE <= address < pclink.PORT_BASE + pclink.PORT_CODE_SIZE


def inventory(rows, directory, env, expected, target, generated=None):
    exports = defaultdict(set)
    imports = defaultdict(set)
    for row in rows:
        image, unit = row["image"], row["object"]
        local = set()
        functions = set()
        row["functions"] = []
        row["port_data"] = None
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
                row["port_data"] = []
                for line in (generated / image / unit / "port_data.tsv").read_text().splitlines():
                    name, addr, size = line.split("\t")
                    row["port_data"].append(dict(name=name, address=int(addr), size=int(size)))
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
        thunks = [(f["address"], pclink.native_fn(image, f["address"], f["name"])) for f in row["functions"]
                  if not in_port_code(f["address"])]
        results.append(pclink.Result(image, row["object"], thunks=thunks))
    for image, fingerprint in pclink.fingerprint_inventory(results).items():
        summary[image]["fingerprint"] = fingerprint
    return summary


# Match the types accepted by addr32's callCode. Only the result can be void.
_VALUE = r"(?:[iu](?:8|16|32|64)|p|f|d)"
_SIGNATURE = re.compile(rf"(?:v|{_VALUE})(?:_{_VALUE})*")


def validate_tables(rows, expected_pairs, reserved):
    """Check a complete inventory against unfiltered gen_units.unit_pairs.

    Return results, signatures, port tables and defects grouped by image. A
    single defect prevents publication of the entire set, even if some images
    are complete.
    """
    defects = defaultdict(list)
    expected = set()
    for unit, image in expected_pairs:
        key = image, unit["object"]
        if key in expected:
            defects[image].append(f"{key[1]}: duplicate expected pair")
        expected.add(key)

    empty = [], {}, {"thunks": [], "data": []}
    if not expected:
        return *empty, {pclink.MAIN: ["empty expected pair list"]}
    snapshot = pclink.snapshot_fingerprints()
    images = {image for image, _ in expected}
    for image in sorted(snapshot.keys() - images):
        defects[image].append("image missing from expected pairs")
    for image in sorted(images - snapshot.keys()):
        defects[image].append("missing snapshot fingerprint")

    code_end = pclink.PORT_BASE + pclink.PORT_CODE_SIZE
    data_end = pclink.PORT_DATA_BASE + pclink.PORT_DATA_SIZE
    by_address = {}
    globals_seen = set()
    locals_seen = set()
    for entry in reserved:
        image, obj, name, address = entry["image"], entry["object"], entry["name"], entry["address"]
        label = f"reserved {name} at 0x{address:08X}"
        if address in by_address:
            defects[image].append(f"{label}: duplicate address")
        by_address[address] = entry
        unique = (name, obj) if entry["local"] else name
        seen_names = locals_seen if entry["local"] else globals_seen
        if unique in seen_names:
            defects[image].append(f"{label}: duplicate name")
        seen_names.add(unique)
        if entry["function"]:
            inside = pclink.PORT_BASE <= address < code_end
        else:
            inside = pclink.PORT_DATA_BASE <= address < data_end
        if not inside or address % 4:
            defects[image].append(f"{label}: invalid address")
        if (image, obj) not in expected:
            defects[image].append(f"{label}: pair {obj} not expected")
    counts = defaultdict(int)

    def valid_signature(image, obj, name, address, signature):
        if not isinstance(signature, str) or not _SIGNATURE.fullmatch(signature):
            defects[image].append(f"{obj}: invalid signature for {name} at 0x{address:08X}: {signature!r}")
            return False
        return True

    seen = set()
    addresses = set()
    results = []
    signatures = {}
    port = {"thunks": [], "data": []}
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
        if not isinstance(row.get("port_data"), list):
            defects[image].append(f"{obj}: missing port data inventory")
            continue
        for item in row["port_data"]:
            name, address, size = item.get("name"), item.get("address"), item.get("size")
            entry = by_address.get(address)
            if entry is None or entry["function"] or (entry["name"], entry["image"], entry["object"]) != (name, image, obj):
                defects[image].append(f"{obj}: port data {name!r} at {address!r} is not reserved")
                continue
            counts[address] += 1
            if type(size) is not int or size <= 0:
                defects[image].append(f"{obj}: invalid size {size!r} for {name}")
                continue
            port["data"].append((address, size))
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
            signature = function.get("signature")
            if type(address) is int and in_port_code(address):
                entry = by_address.get(address)
                if entry is None or not entry["function"] or (entry["name"], entry["image"], entry["object"]) != (name, image, obj):
                    defects[image].append(f"{obj}: port function {name} at 0x{address:08X} is not reserved")
                    continue
                counts[address] += 1
                if valid_signature(image, obj, name, address, signature):
                    port["thunks"].append((address, pclink.native_fn(image, address, name), signature))
                continue
            if type(address) is not int or not 0 <= address <= 0xFFFFFFFF or not load <= address < load + size or address % 4:
                defects[image].append(f"{obj}: invalid address {address!r} for {name}")
                continue
            key = image, address
            if key in addresses:
                defects[image].append(f"{obj}: duplicate address 0x{address:08X}")
                continue
            addresses.add(key)
            result.thunks.append((address, pclink.native_fn(image, address, name)))
            if valid_signature(image, obj, name, address, signature):
                signatures[key] = signature
        for name in sorted(set(row["static_functions"]) - names):
            defects[image].append(f"{obj}: missing static entry {name}")

    for image, obj in sorted(expected - seen):
        defects[image].append(f"{obj}: missing pair")
    for address, entry in sorted(by_address.items()):
        if counts[address] != 1:
            defects[entry["image"]].append(
                f"reserved {entry['name']} at 0x{address:08X}: defined {counts[address]} times")
    previous_end = 0
    for address, size in sorted(port["data"]):
        if address < previous_end:
            defects[by_address[address]["image"]].append(f"port data at 0x{address:08X} overlaps the previous one")
        previous_end = address + size
        if previous_end > data_end:
            defects[by_address[address]["image"]].append(f"port data at 0x{address:08X} exceeds the region")
    # Recompute the digest from actual bodies, including empty tables.
    for image, thunks in pclink.image_thunks(results).items():
        digest = pclink.thunks_digest([address for address, _ in thunks])
        if digest != snapshot[image][5]:
            defects[image].append(f"fingerprint mismatch: {digest} != {snapshot[image][5]}")
    if defects:
        return *empty, dict(defects)
    port["thunks"].sort()
    port["data"].sort()
    return results, signatures, port, {}
