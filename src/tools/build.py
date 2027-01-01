#!/usr/bin/env python3
"""Build pe2.exe in one command: units, game library and host, with optional checks and install."""

import argparse
import hashlib
import os
import platform
import shutil
import subprocess
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
I686 = "i686-pc-windows-msvc"
ARM64 = "aarch64-apple-darwin"
INSTALLED = ROOT.parent / "pe2.exe"


def pilot_queue(directory: Path) -> Path:
    import build_game
    import pclink

    generated = directory / "queue"
    step("queue", [build_game.ADDR32_BIN, "--root", ROOT, "--out", generated, "--image", "main",
                   "--object", "pilot_queue", "--", "--target=i686-pc-windows-msvc", "tools/pilot_queue.c"])
    images = pclink.snapshot_fingerprints()
    load = 0x8017D5C0
    names = [name for name, info in images.items() if info[0] == load and
             any(s.typed_func and s.addr == load + 16 for s in pclink.elf_symbols(name))]
    if len(names) < 2:
        raise SystemExit("pilot requires two images sharing the entry at 0x8017D5D0")
    lines = [f"#define LOAD 0x{load:X}u"]
    for index, (table, sites) in enumerate((("a", [16, 24, 32]), ("b", [16])), 1):
        data = bytes([index]) * 64
        mask = [(site, site + 5) for site in sites]
        prefix = pclink.masked_fnv(data, 0, 16, mask)
        full = pclink.masked_fnv(data, 0, len(data), mask)
        lines.append(f'#define IMAGE_{table.upper()} {{"{names[index - 1]}", {table}, {len(sites)}, LOAD, '
                     f'64, 64, 0x{prefix:X}ull, 0x{full:X}ull}}')
    for index in (1, 2):
        data = bytes([index]) * 32
        prefix = pclink.masked_fnv(data, 0, 16, [])
        full = pclink.masked_fnv(data, 0, 32, [(20, 25)])
        lines.append(f'#define READ_{index} {{"read-{index}", read_{index}, 1, 0x801f0000, '
                     f'32, 32, 0x{prefix:X}ull, 0x{full:X}ull}}')
    (directory / "pilot_images.h").write_text("\n".join(lines) + "\n")
    return generated


def pilot_audio(directory: Path) -> Path:
    main = ROOT / "decomp/src/main"
    functions = []
    for file, signature in (
        ("sndbank", "void linInterpSetup(LinInterp* ramp, s32 startLevel, s32 endLevel, s32 updateCount)"),
        ("sndbank", "s32 linInterpApply(LinInterp* ramp, s32 level)"),
        ("sndbank", "void linInterpStep(LinInterp* ramp)"),
        ("cdaudio", "static void _cdAudioStartFadeOut(s32 updateCount)"),
        ("cdaudio", "s32 cdAudioCancel(void)"),
        ("cdaudio", "static inline void _cdAudioAdvanceStopFade(volatile CdAudioProgress* progress)"),
        ("cdaudio", "static s32 _cdAudioStopDriver(void)"),
        ("boot", "void cdAudioCancelAndWait(void)"),
    ):
        source = (main / f"{file}.c").read_text()
        start = source.index(signature + "\n{")
        functions.append(source[start:source.index("\n}", start) + 2])
    (directory / "pilot_audio.h").write_text("\n".join(functions) + "\n")
    return ROOT / "tools/pilot_audio.c"


def step(name: str, cmd: list, timeout=None) -> None:
    print(f"== {name}", flush=True)
    start = time.monotonic()
    if subprocess.run([str(c) for c in cmd], cwd=ROOT, timeout=timeout).returncode:
        raise SystemExit(f"failed: {name}")
    print(f"   {time.monotonic() - start:.1f} s", flush=True)


def sha256(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def install(exe: Path) -> None:
    if INSTALLED.exists():
        old = sha256(INSTALLED)
        backup = INSTALLED.with_name(f"pe2-{old[:12]}.exe.bak")
        if not backup.exists():
            shutil.copy2(INSTALLED, backup)
        print(f"== backup {backup.name} sha256 {old}")
    tmp = INSTALLED.with_name("pe2.exe.tmp")
    shutil.copy2(exe, tmp)
    os.replace(tmp, INSTALLED)
    print(f"== installed {INSTALLED} sha256 {sha256(INSTALLED)}")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    native = ARM64 if (platform.system(), platform.machine()) == ("Darwin", "arm64") else I686
    parser.add_argument("--target", choices=(ARM64, I686), default=native)
    parser.add_argument("--profile", choices=("debug", "release"), default="release")
    parser.add_argument("--toolchain-check", action="store_true", help="compile isolated C and Rust objects")
    parser.add_argument("--pilot", action="store_true", help="link and run the isolated macOS ARM64 pilot")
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

    if args.target != native:
        parser.error(f"this host requires {native}")
    os.environ["CARGO_BUILD_TARGET"] = native
    os.environ["CARGO_TARGET_DIR"] = str(ROOT / "target")
    output = ROOT / "target" / native / args.profile
    print(f"{platform.system()} {platform.machine()} -> {native} ({args.profile}) {output}", flush=True)
    if args.pilot and (native != ARM64 or args.toolchain_check):
        parser.error("--pilot requires macOS ARM64 and must run separately")
    if args.toolchain_check or args.pilot:
        if any((args.install, args.quick, args.extended, args.check, args.test, args.a, args.b)):
            parser.error("--toolchain-check or --pilot must run separately")
        step("C archive", [sys.executable, "tools/build_game.py", "--target", native,
                           "--profile", args.profile, "--toolchain-check"])
        output.mkdir(parents=True, exist_ok=True)
        if args.pilot:
            directory = ROOT / "build" / native / args.profile
            objects = []
            pilot = output / "pilot"
            release = args.profile == "release"
            step("tmd object", [sys.executable, "tools/build_game.py", "--target", native, "--addr32", "--layouts",
                                "--filter", "main/tmd", "--profile", args.profile])
            tmd = ROOT / "build" / native / args.profile / "obj" / "main" / "main" / "tmd.o"
            objects.extend(["-C", f"link-arg={tmd}"])
            import build_game

            queue = pilot_queue(directory)
            converted = queue / "tools/pilot_queue.c"
            audio = pilot_audio(directory)
            for source in (converted, audio, "port/src/calls.c", "port/src/images.c", "port/src/gte.c",
                           "port/src/pgxp.c", "tools/pilot_calls.c", "tools/window_macos.c", "port/src/address.c",
                           "tools/pilot_memory.c", "tools/pilot_tmd.c"):
                obj = directory / Path(source).with_suffix(".o").name
                flags = [f"--target={native}", "-O2" if release else "-g", "-Iport/include", f"-I{directory}",
                         "-include", "pc/memory.h", "-Wall", "-Werror"]
                if source == audio:
                    flags.extend(["-Idecomp/include", "-Idecomp/include/decomp", "-Idecomp/src/main",
                                  "-D_LANGUAGE_C", "-DPC_PORT"])
                if source == converted:
                    flags.extend(["-include", queue / "pc_calls.h"])
                if source in (converted, audio):
                    error = build_game.compile_cooperative(source, obj, flags, os.environ, args.profile)
                    if error:
                        raise SystemExit(error)
                else:
                    step(source, ["clang", *flags, "-c", source, "-o", obj])
                objects.extend(["-C", f"link-arg={obj}"])
            step("Rust pilot", ["rustc", "--target", native, "-O" if release else "-g",
                                "--edition=2024", "tools/pilot.rs", *objects,
                                "-L", f"native={directory}", "-lstatic=toolchain", "-o", pilot])
            step("format", ["file", pilot])
            step("libraries", ["otool", "-L", pilot])
            for attempt in range(1, 6):
                step(f"pilot {attempt}", [pilot], timeout=15)
            return
        obj = output / "toolchain.o"
        subprocess.run(["rustc", "--target", native, "--crate-type=lib", "--emit=obj",
                        "-O" if args.profile == "release" else "-g", "-", "-o", obj],
                       input=b'pub fn width() -> usize { std::mem::size_of::<usize>() }', check=True)
        print(f"{obj} sha256 {sha256(obj)}")
        return
    if native == ARM64:
        parser.error("ARM64 host linking pending; use --toolchain-check")
    if args.profile == "debug" and (args.quick or args.extended or args.install):
        parser.error("validation and installation require release")
    profile = ["--release"] if args.profile == "release" else []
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
    step("game library", [sys.executable, "tools/build_game.py", "--target", native])
    step("host", ["cargo", "build", *profile])
    if args.check:
        step("format", ["cargo", "fmt", "--all", "--check"])
        step("clippy", ["cargo", "clippy", *profile, "-p", "pe2-host", "--tests"])
    if args.test:
        step("tests", ["cargo", "test", *profile, "-p", "pe2-host"])
    if args.install:
        install(output / "pe2.exe")


if __name__ == "__main__":
    main()
