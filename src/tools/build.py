#!/usr/bin/env python3
"""Build pe2.exe in one command: units, game library and host, with optional checks and install."""

import argparse
import hashlib
import os
import shutil
import subprocess
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
EXE = ROOT / "target" / "i686-pc-windows-msvc" / "release" / "pe2.exe"
INSTALLED = ROOT.parent / "pe2.exe"


def step(name: str, cmd: list) -> None:
    print(f"== {name}", flush=True)
    start = time.monotonic()
    if subprocess.run([str(c) for c in cmd], cwd=ROOT).returncode:
        raise SystemExit(f"failed: {name}")
    print(f"   {time.monotonic() - start:.1f} s", flush=True)


def sha256(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def install() -> None:
    if INSTALLED.exists():
        old = sha256(INSTALLED)
        backup = INSTALLED.with_name(f"pe2-{old[:12]}.exe.bak")
        if not backup.exists():
            shutil.copy2(INSTALLED, backup)
        print(f"== backup {backup.name} sha256 {old}")
    tmp = INSTALLED.with_name("pe2.exe.tmp")
    shutil.copy2(EXE, tmp)
    os.replace(tmp, INSTALLED)
    print(f"== installed {INSTALLED} sha256 {sha256(INSTALLED)}")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--check", action="store_true", help="also run cargo fmt --check and clippy")
    parser.add_argument("--test", action="store_true", help="also run the pe2-host tests")
    parser.add_argument("--install", action="store_true", help="replace ../pe2.exe, keeping a backup by its sha256")
    modes = parser.add_mutually_exclusive_group()
    modes.add_argument("--quick", action="store_true", help="run synthetic validation without discs or installation")
    modes.add_argument("--extended", action="store_true", help="repeat cases and check available resources and references")
    parser.add_argument("--a", type=Path, help="reference A for --extended, relative to the project root")
    parser.add_argument("--b", type=Path, help="reference B for --extended, relative to the project root")
    parser.add_argument("tasks", nargs="*", metavar="check|test|install|quick|extended", help="same as the options")
    args = parser.parse_args()
    for task in args.tasks:
        if task not in ("check", "test", "install", "quick", "extended"):
            parser.error(f"unknown task {task}")
        setattr(args, task, True)

    if args.quick and args.extended:
        parser.error("choose --quick or --extended")
    if (args.a or args.b) and not args.extended:
        parser.error("--a and --b require --extended")
    if args.quick or args.extended:
        if args.install:
            parser.error("validation cannot install pe2.exe")
        from validation import validate

        validate(args)
        return

    step("units", [sys.executable, "tools/gen_units.py"])
    step("game library", [sys.executable, "tools/build_game.py"])
    step("host", ["cargo", "build", "--release"])
    if args.check:
        step("format", ["cargo", "fmt", "--all", "--check"])
        step("clippy", ["cargo", "clippy", "--release", "-p", "pe2-host", "--tests"])
    if args.test:
        step("tests", ["cargo", "test", "--release", "-p", "pe2-host"])
    if args.install:
        install()


if __name__ == "__main__":
    main()
