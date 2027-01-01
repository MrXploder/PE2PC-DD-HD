#!/usr/bin/env python3
"""Syntax-check every game translation unit for the PC target and summarize errors.

A fast progress gauge for phase 1: runs `clang -fsyntax-only` over each unit in
build/units.json (see gen_units.py) with the port's include paths, then groups
the errors by kind so the next most common blocker is obvious.

    python tools/probe_units.py                 # all units
    python tools/probe_units.py --filter main/  # units whose object starts with main/
    python tools/probe_units.py --show 5        # also print 5 failing units' first errors
"""

import argparse
import collections
import concurrent.futures
import json
import os
import re
import subprocess
from pathlib import Path

from build_game import DECOMP, GAME_CFLAGS, INCLUDES, ROOT


def clang_args(unit: dict) -> list[str]:
    args = ["clang", *GAME_CFLAGS, "-fsyntax-only", "-ferror-limit=0"]
    args += [f"-I{p}" for p in INCLUDES]
    for name, value in unit["defines"].items():
        args.append(f"-D{name}" if value is None else f"-D{name}={value}")
    args.append(unit["source"])
    return args


def run(unit: dict) -> tuple[dict, list[str]]:
    proc = subprocess.run(clang_args(unit), cwd=DECOMP, capture_output=True, text=True, errors="replace")
    errors = [line for line in proc.stderr.splitlines() if " error: " in line]
    if proc.returncode and not errors:
        errors = [f"clang: error: {proc.stderr.strip() or proc.returncode}"]
    return unit, errors


def normalize(error: str) -> str:
    msg = error.split(" error: ", 1)[1]
    return re.sub(r"'[^']*'", "X", msg)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--units", type=Path, default=ROOT / "build" / "units.json")
    parser.add_argument("--filter", default="", help="only objects starting with this prefix")
    parser.add_argument("--show", type=int, default=0, help="print first errors of N failing units")
    parser.add_argument("--top", type=int, default=20)
    parser.add_argument("--addr32", action="store_true", help="compile ARM64 pairs and check layouts")
    parser.add_argument("--image", default="", help="with --addr32: limit to one image")
    args = parser.parse_args()
    if args.addr32:
        from build_game import addr32_mode
        if args.units != ROOT / "build" / "units.json" or args.show or args.top != 20:
            parser.error("--addr32 uses the build inventory and writes addr32-report.json")
        addr32_mode(args.filter, "release", False, True, args.image)
        return
    if args.image:
        parser.error("--image requires --addr32")

    units = [u for u in json.loads(args.units.read_text()) if u["object"].startswith(args.filter)]
    if not units:
        parser.error("ninguna unidad seleccionada")
    failed = []
    kinds = collections.Counter()
    first_kind = collections.Counter()
    with concurrent.futures.ThreadPoolExecutor(os.cpu_count()) as pool:
        for unit, errors in pool.map(run, units):
            if errors:
                failed.append((unit, errors))
                kinds.update(normalize(e) for e in errors)
                first_kind[normalize(errors[0])] += 1

    print(f"{len(units) - len(failed)}/{len(units)} units compile")
    print("\nfirst error per failing unit:")
    for kind, n in first_kind.most_common(args.top):
        print(f"  {n:6}  {kind}")
    print("\nall errors:")
    for kind, n in kinds.most_common(args.top):
        print(f"  {n:6}  {kind}")
    for unit, errors in failed[: args.show]:
        print(f"\n== {unit['object']} ({unit['source']})")
        print("\n".join(errors[:5]))
    if failed:
        raise SystemExit(1)


if __name__ == "__main__":
    main()
