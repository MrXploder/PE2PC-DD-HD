#!/usr/bin/env python3
"""Build the game's native static library, build/game/pe2game.lib.

Steps, each skipped when its outputs are up to date:

1. gen_port_headers.py  - C versions of the decomp's GTE macro headers
2. compile              - every unit in build/units.json with clang (i686)
3. pclink.py            - rebind symbols for the identity-mapped PSX memory
4. runtime              - absolute PSX symbols, thunk tables, runtime stubs and
                          the port's C runtime (port/src)
5. archive              - everything into pe2game.lib for the Rust host

Prerequisites (see docs/engine/BUILDING.md): the decomp configured and its PSX build
run (`python ninja_config.py && ninja` in decomp/), then tools/gen_units.py.

    python tools/build_game.py            # incremental
    python tools/build_game.py --clean    # rebuild everything
    python tools/build_game.py --sanitize # report undefined behaviour (ubsan.c)
"""

import argparse
import concurrent.futures
import json
import os
import re
import shutil
import subprocess
import sys
import time
from collections import defaultdict
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
DECOMP = ROOT / "decomp"
BUILD = ROOT / "build"
OBJ_DIR = BUILD / "obj"
LINK_DIR = BUILD / "link"
GAME_DIR = BUILD / "game"
TARGET = "i686-pc-windows-msvc"

sys.path.insert(0, str(ROOT / "tools"))
import pclink  # noqa: E402

# PE2_ASSET_INCLUDES=<dir> (experiments): a folder of asset includes used
# before the decomp's generated ones (decomp/build/include/assets). Built
# from the snapshot (pclink.from_snapshot), its includes: the decomp's,
# their values taken out.
ASSET_OVERRIDE = [Path(p) for p in [os.environ.get("PE2_ASSET_INCLUDES")] if p]
if pclink.from_snapshot():
    ASSET_OVERRIDE.append(pclink.SNAPSHOT / "include")

INCLUDES = ASSET_OVERRIDE + [
    BUILD / "port_include",
    ROOT / "port" / "include",
    DECOMP / "include",
    DECOMP / "build",
    DECOMP / "build" / "include",
    ROOT / "port" / "include" / "psyq",  # the port's own SDK headers
    DECOMP / "include" / "decomp",
]

# Code generation that keeps the PSX build's semantics:
#   -funsigned-char   the decomp builds with unsigned plain char
#   -fwrapv           PSX code relies on wrapping signed arithmetic
#   -fno-strict-aliasing, -fno-delete-null-pointer-checks
#                     the code type-puns freely and may touch address 0
#   -fdata-sections   one section per data object, so pclink can attribute
#                     every section-relative data reference
#   -Dsection(x)=     drops the decomp's __attribute__((section(".data"))),
#                     which keeps const tables in .data to match the PSX
#                     layout: here it would merge objects -fdata-sections
#                     keeps apart, and clang refuses mixing const and
#                     writable objects in one section
#   -mno-sse -mno-mmx globals live at their PSX addresses, which are only as
#                     aligned as the PSX build made them; clang would assume
#                     its own (16-byte) alignment and emit aligned SSE moves.
#                     The game is fixed-point, so nothing is lost.
GAME_CFLAGS = [
    f"--target={TARGET}", "-O2", "-g0",
    "-funsigned-char", "-fwrapv", "-fno-strict-aliasing", "-fno-delete-null-pointer-checks",
    "-fdata-sections", "-fno-builtin", "-mno-sse", "-mno-mmx",
    "-D_LANGUAGE_C", "-DPC_PORT", "-Dsection(x)=",
    "-w",
    # GCC 2.8 accepted these; on i686 cdecl they are harmless.
    "-Wno-error=incompatible-function-pointer-types", "-Wno-error=int-conversion",
    "-Wno-error=return-type", "-Wno-error=implicit-function-declaration",
    "-Wno-error=implicit-int", "-Wno-error=incompatible-pointer-types",
]
# --sanitize: undefined behaviour whose result differs from the R3000's,
# reported at run time by port/src/ubsan.c. Left shifts of negative values
# are left out: with -fwrapv they behave as on the console.
SANITIZE_CFLAGS = ["-fsanitize=shift-exponent,array-bounds", "-fno-rtlib-defaultlib"]
RUNTIME_CFLAGS = [f"--target={TARGET}", "-O2", "-Wall", "-Wextra", "-Wno-unused-parameter",
                  f"-I{ROOT / 'port' / 'include'}"]


def run(cmd: list, **kw) -> None:
    proc = subprocess.run([str(c) for c in cmd], capture_output=True, text=True, **kw)
    if proc.returncode:
        sys.stderr.write(proc.stdout + proc.stderr)
        raise SystemExit(f"command failed: {' '.join(map(str, cmd[:6]))} ...")


# The port's own SDK headers. The decomp includes them as <psyq/NAME.h>,
# which port/include resolves before decomp/include.
SDK_HEADERS = ROOT / "port" / "include" / "psyq"


# Native-only sources in the decomp (not part of the PSX build), compiled as
# extra units: (object, source, image, unit whose defines they share).
PORT_UNITS = [
    ("main/pc/hasm", "src/main/pc/hasm.c", "main", "main/fs"),
    ("main/pc/menu", "src/main/pc/menu.c", "main", "main/fs"),
]


def add_port_units(units: list[dict], keep: dict[str, list[str]]):
    """Appends PORT_UNITS to the unit list, with the defines of a sibling
    unit of the same image."""
    by_object = {u["object"]: u for u in units}
    for obj, source, image, sibling in PORT_UNITS:
        units.append({"object": obj, "source": source, "defines": dict(by_object[sibling]["defines"]),
                      "overlays": [image]})
        keep[obj] = []
    return units, keep


def check_no_sdk_headers() -> None:
    """The native build uses the port's own SDK headers only. A header the
    port does not have yet would silently come from the decomp's SDK copy
    (it is on the include path as decomp/include/psyq/...): refuse that."""
    sdk = (DECOMP / "include" / "psyq").resolve()
    offenders = set()
    for dep in OBJ_DIR.rglob("*.d"):
        for path in depfile_deps(dep):
            try:
                if path.resolve().is_relative_to(sdk):
                    offenders.add(path.resolve().relative_to(sdk).as_posix())
            except OSError:
                pass
    if offenders:
        raise SystemExit("SDK headers without a port version: " + ", ".join(sorted(offenders)) +
                         " (add them to port/include/psyq)")


def outdated(target: Path, deps: list[Path]) -> bool:
    if not target.exists():
        return True
    t = target.stat().st_mtime
    return any(d.exists() and d.stat().st_mtime > t for d in deps)


def depfile_deps(depfile: Path) -> list[Path]:
    if not depfile.exists():
        return []
    text = depfile.read_text(encoding="utf-8", errors="replace").replace("\\\n", " ")
    _, _, deps = text.partition(": ")
    return [Path(d.replace("\\ ", " ")) for d in deps.split() if d != "\\"]


WRAP_DIR = BUILD / "wrap"


def static_functions(units: list[dict]) -> dict[str, list[str]]:
    """Static functions and data the PSX build emitted for each unit (from
    its image's ELF symbols, attributed by the FILE symbol).

    clang drops static functions nothing in their file references, but other
    images still call some of them by address, so every one the console
    binary has must exist. And static data nothing in its file writes, clang
    takes as constant and folds its values into the code; but here it lives
    in PSX RAM, loaded from the disc, where the game may change it. Taking
    every one's address keeps both: the functions, and the data read from
    memory as on the console (whatever values the build saw)."""
    by_image: dict[str, list] = {}
    out: dict[str, list[str]] = {}
    for unit in units:
        image = unit["overlays"][0]
        if image not in by_image:
            by_image[image] = pclink.elf_symbols(image)
        file = f"build/USA/src/{unit['object']}.i"
        names = sorted({s.name for s in by_image[image]
                        if s.file == file and s.is_local and not s.is_abs
                        and s.name.isidentifier() and not s.name.startswith("__")})
        out[unit["object"]] = names
    return out


def wrapper_source(unit: dict, keep: list[str]) -> Path:
    """A translation unit that includes the original source, then takes the
    address of its static functions and data (see static_functions)."""
    src = (DECOMP / unit["source"]).resolve().as_posix()
    text = f'#include "{src}"\n'
    if keep:
        refs = ", ".join(f"(void*)&{n}" for n in keep)
        text += f"static void* const pc_keep_statics[] __attribute__((used)) = {{{refs}}};\n"
    path = WRAP_DIR / f"{unit['object']}.c"
    path.parent.mkdir(parents=True, exist_ok=True)
    if not path.exists() or path.read_text(encoding="utf-8") != text:
        path.write_text(text, encoding="utf-8")
    return path


def compile_unit(unit: dict, keep: list[str], cflags: list[str], stamp: Path) -> bool:
    out = OBJ_DIR / f"{unit['object']}.o"
    dep = out.with_suffix(".d")
    original = (DECOMP / unit["source"]).resolve()
    wrapper = WRAP_DIR / f"{unit['object']}.c"
    if wrapper.exists() and not outdated(out, [original, stamp, *depfile_deps(dep)]) and dep.exists():
        return False
    out.parent.mkdir(parents=True, exist_ok=True)
    cmd = ["clang", *cflags, *(f"-I{p}" for p in INCLUDES)]
    for name, value in unit["defines"].items():
        cmd.append(f"-D{name}" if value is None else f"-D{name}={value}")
    # The names the PSX build has that the source declares (its symbols
    # also include the assembler's labels).
    preprocessed = subprocess.run([*cmd, "-E", "-P", str(original)], cwd=DECOMP, capture_output=True,
                                  text=True, errors="replace").stdout
    words = set(re.findall(r"[A-Za-z_]\w*", preprocessed))
    src = wrapper_source(unit, [n for n in keep if n in words])
    run([*cmd, "-c", "-MD", "-MF", dep, "-o", out, src], cwd=DECOMP)
    return True


ADDR32_SOURCES = ROOT / "tools" / "addr32"
ADDR32_TARGET = "aarch64-apple-darwin"
ADDR32_BIN = BUILD / ADDR32_TARGET / "tools" / "addr32"
ADDR32_OUT = BUILD / "addr32" / ADDR32_TARGET
CLANG_LIBS = ["clangTooling", "clangFrontend", "clangParse", "clangSema", "clangAnalysis",
              "clangAnalysisLifetimeSafety", "clangEdit", "clangASTMatchers", "clangAST", "clangLex", "clangDriver",
              "clangSerialization", "clangRewrite", "clangToolingCore", "clangToolingInclusions",
              "clangToolingInclusionsStdlib", "clangSupport", "clangOptions", "clangAPINotes", "clangBasic"]


def tool_env() -> dict:
    env = dict(os.environ)
    if shutil.which("llvm-config") is None:
        base = Path(os.environ.get("PE2_TOOLCHAIN_DIR") or ROOT.parent / "toolchain" / "mac")
        env["PATH"] = os.pathsep.join([str(base / "llvm" / "bin"), env.get("PATH", "")])
    if "SDKROOT" not in env:
        env["SDKROOT"] = subprocess.run(["xcrun", "--sdk", "macosx", "--show-sdk-path"], capture_output=True,
                                        text=True, check=True).stdout.strip()
    return env


def llvm_config(env: dict, *flags: str) -> list[str]:
    return subprocess.run(["llvm-config", *flags], capture_output=True, text=True, check=True, env=env).stdout.split()


def build_addr32() -> Path:
    sources = sorted(ADDR32_SOURCES.glob("*.cpp"))
    env = tool_env()
    libdir = llvm_config(env, "--libdir")[0]
    cmd = ["clang++", "-O2", "-nostdlib++", *llvm_config(env, "--cxxflags"), *sources, "-o", ADDR32_BIN,
           *llvm_config(env, "--ldflags"), *(f"-l{n}" for n in CLANG_LIBS),
           *llvm_config(env, "--libs"), *llvm_config(env, "--system-libs"),
           f"{libdir}/libc++.a", f"{libdir}/libc++abi.a", f"{libdir}/libunwind.a"]
    stamp = ADDR32_BIN.with_name("addr32.cmd")
    signature = " ".join(str(c) for c in cmd)
    if (not outdated(ADDR32_BIN, [*sources, *ADDR32_SOURCES.glob("*.h")]) and stamp.exists()
            and stamp.read_text(encoding="utf-8") == signature):
        return ADDR32_BIN
    ADDR32_BIN.parent.mkdir(parents=True, exist_ok=True)
    run(cmd, env=env)
    stamp.write_text(signature, encoding="utf-8")
    return ADDR32_BIN


def addr32_args(unit: dict, resource_dir: str) -> list[str]:
    args = [*GAME_CFLAGS, "-DPC_ADDR32", f"-resource-dir={resource_dir}"]
    args += [f"-I{p}" for p in INCLUDES]
    for name, value in unit["defines"].items():
        args.append(f"-D{name}" if value is None else f"-D{name}={value}")
    args.append(unit["source"])
    return args


def run_addr32(binary: Path, unit: dict, image: str, resource_dir: str, measure: bool) -> tuple[str, str, str]:
    out = ADDR32_OUT / image / unit["object"]
    symbols = [ROOT / "snapshot" / "symbols" / f"{n}.tsv" for n in dict.fromkeys([image, "main"])]
    cmd = [binary, "--signatures", "--root", ROOT, "--out", out, "--image", image, "--object", unit["object"],
           "--port-symbols", ROOT / "port" / "reserved.tsv",
           *(["--keep-output"] if measure else []),
           *(a for s in symbols for a in ("--symbols", s)), "--", *addr32_args(unit, resource_dir)]
    proc = subprocess.run([str(c) for c in cmd], cwd=DECOMP, capture_output=True, text=True, errors="replace")
    return image, unit["object"], (proc.stderr or f"addr32 failed ({proc.returncode})") if proc.returncode else ""


def addr32_compile_args(generated: Path, unit: dict, profile: str) -> list:
    root = ROOT.resolve()
    skip = ("--target=", "-mno-sse", "-mno-mmx", "-fdata-sections", "-Wno-error=int-conversion",
            "-Wno-error=incompatible-function-pointer-types", "-Wno-error=implicit-function-declaration")
    flags = [f for f in GAME_CFLAGS if not f.startswith(skip) and f not in ("-O2", "-g0")]
    flags += ["-O2", "-g0"] if profile == "release" else ["-O0", "-g"]
    mapped = [generated / p.resolve().relative_to(root) if p.resolve().is_relative_to(root) else p
              for p in INCLUDES]
    args = [*flags, "-DPC_ADDR32", "--target=aarch64-apple-darwin", "-ffp-contract=off", "-ferror-limit=0",
            *(f"-I{p}" for p in mapped), f"-I{ROOT / 'port' / 'include'}", "-include", "pc/memory.h",
            "-include", generated / "pc_calls.h"]
    for name, value in unit["defines"].items():
        args.append(f"-D{name}" if value is None else f"-D{name}={value}")
    return args


def compile_cooperative(source: Path, obj: Path, flags: list, env: dict, profile: str) -> str:
    raw = obj.with_suffix(".bc")
    instrumented = obj.with_suffix(".irq.bc")
    commands = [
        ["clang", *flags, "-Xclang", "-disable-llvm-passes", "-emit-llvm", "-c", source, "-o", raw],
        [ADDR32_BIN, "--interrupts", raw, instrumented],
        ["clang", f"--target={ADDR32_TARGET}", "-O2" if profile == "release" else "-O0",
         "-c", instrumented, "-o", obj],
    ]
    for command in commands:
        proc = subprocess.run(command, capture_output=True, text=True, errors="replace", env=env)
        if proc.returncode:
            obj.unlink(missing_ok=True)
            return proc.stderr or f"{command[0]} failed ({proc.returncode})"
    return ""


def compile_addr32(unit: dict, image: str, env: dict, profile: str, keep=()) -> str:
    generated = ADDR32_OUT / image / unit["object"]
    source = generated / (DECOMP / unit["source"]).resolve().relative_to(ROOT.resolve())
    if keep:
        refs = ", ".join(f"(void*)&{name}" for name in keep)
        wrapper = generated / "pc_keep.c"
        wrapper.write_text(f'#include "{source.relative_to(generated).as_posix()}"\n'
                           f'static void* const pc_keep_statics[] __attribute__((used)) = {{{refs}}};\n')
        source = wrapper
    obj = BUILD / ADDR32_TARGET / profile / "obj" / image / f"{unit['object']}.o"
    obj.parent.mkdir(parents=True, exist_ok=True)
    return compile_cooperative(source, obj, addr32_compile_args(generated, unit, profile), env, profile)


def addr32_layouts(unit: dict, image: str, env: dict, resource_dir: str) -> list[str]:
    import audit_abi
    generated = ADDR32_OUT / image / unit["object"]
    source = generated / (DECOMP / unit["source"]).resolve().relative_to(ROOT.resolve())
    dump = ["-c", "-o", os.devnull, "-Xclang", "-fdump-record-layouts", "-Xclang", "-fdump-record-layouts-complete"]
    original = subprocess.run(["clang", *addr32_args(unit, resource_dir)[:-1], *dump, unit["source"]], cwd=DECOMP,
                              capture_output=True, text=True, errors="replace", env=env)
    rewritten = subprocess.run(["clang", *addr32_compile_args(generated, unit, "release"), *dump, source],
                               capture_output=True, text=True, errors="replace", env=env)
    for result in (original, rewritten):
        if result.returncode or not result.stdout.strip():
            return [result.stderr or "record layout dump failed"]
    return audit_abi.layout_differences(without_ot_tag(original.stdout), without_ot_tag(rewritten.stdout))


def without_ot_tag(dump: str) -> str:
    marker = "*** Dumping AST Record Layout"
    head, *blocks = dump.split(marker)
    kept = [b for b in blocks
            if not (re.search(r"\| +unsigned int p$", b, re.M) and re.search(r"\| +unsigned char num$", b, re.M))]
    return marker.join([head, *kept])


def error_kind(line: str) -> str:
    message = line.split(": error: ", 1)[1]
    message = re.sub(r"'[^']*'", "'_'", message)
    message = re.sub(r"\"[^\"]*\"", '"_"', message)
    return re.sub(r"\d+", "N", message)


def addr32_mode(filter_prefix: str, profile: str, measure: bool, layouts: bool, image_filter: str = "") -> None:
    run([sys.executable, ROOT / "tools" / "gen_port_headers.py"])
    binary = build_addr32()
    units = json.loads((BUILD / "units.json").read_text())
    units, _ = add_port_units(units, {})
    units = [u for u in units if u["object"].startswith(filter_prefix)]
    env = tool_env()
    resource_dir = subprocess.run(["clang", "-print-resource-dir"], capture_output=True, text=True, check=True,
                                  env=env).stdout.strip()
    from gen_units import unit_pairs
    pairs = unit_pairs(units, image_filter)

    if not pairs:
        raise SystemExit("no matching unit/image pairs")
    from addr32_report import inventory, reserved_symbols, static_inventory
    reserved = reserved_symbols(ROOT / "port" / "reserved.tsv")
    kept = defaultdict(set)
    for symbol in reserved:
        if symbol["function"] and symbol["local"]:
            kept[symbol["image"], symbol["object"]].add(symbol["name"])
    statics = static_inventory({image for _, image in pairs})
    started = time.perf_counter()

    def job(pair):
        unit, image = pair
        start = time.perf_counter()
        image, obj, stop = run_addr32(binary, unit, image, resource_dir, measure)
        generated = time.perf_counter()
        errors = "" if stop and not measure else compile_addr32(
            unit, image, env, profile, sorted(statics[image, obj] | kept[image, obj]))
        end = time.perf_counter()
        differences = addr32_layouts(unit, image, env, resource_dir) if layouts and not (errors or stop) else []
        return image, obj, stop, errors, differences, generated - start, end - generated

    with concurrent.futures.ThreadPoolExecutor(os.cpu_count()) as pool:
        results = list(pool.map(job, pairs))
    directory = BUILD / ADDR32_TARGET / profile
    rows = [dict(image=image, object=obj, generation_error=stop, compile_error=errors,
                 compiled=not (stop or errors), generation_seconds=generation,
                 compile_seconds=None if stop and not measure else compilation,
                 layout_errors=diff if layouts and not (stop or errors) else None)
            for image, obj, stop, errors, diff, generation, compilation in results]
    elapsed = time.perf_counter() - started
    unresolved = inventory(rows, directory / "obj", env, statics, ADDR32_TARGET, ADDR32_OUT)
    from addr32_report import image_summary, validate_tables
    report = dict(wall_seconds=elapsed, pairs=rows, unresolved=unresolved, images=image_summary(rows))
    complete = not (image_filter or filter_prefix)
    link = directory / "link"
    if link.exists():
        shutil.rmtree(link)
    defects = {}
    if complete:
        tables, signatures, port, defects = validate_tables(rows, pairs, reserved)
        report["table_defects"] = defects
        if not defects:
            pclink.write_image_tables(tables, pclink.ImageCatalog(units), link, signatures=signatures, port=port)
    directory.mkdir(parents=True, exist_ok=True)
    report_path = directory / ("addr32-report.json" if complete else "addr32-selection.json")
    report_path.write_text(json.dumps(report, indent=2) + "\n")
    print(f"inventory: {report_path}")
    if complete and defects:
        print(f"image tables not written: {sum(map(len, defects.values()))} defects in {len(defects)} images")
    elif complete:
        print(f"image tables: {link / 'thunks.c'}")
    stopped = [r for r in results if r[2]]
    broken = [r for r in results if r[3]]
    different = [r for r in results if r[4]]
    compiled = [r for r in results if not r[3] and (measure or not r[2])]
    print(f"{len(results) - len(stopped)} of {len(results)} pairs generated, "
          f"{len(compiled)} compiled for {ADDR32_TARGET}")
    for image, obj, message, *_ in stopped:
        print(f"[{image}] {obj}")
        sys.stderr.write(message)
    kinds: dict[str, int] = {}
    for image, obj, _, errors, *_ in broken:
        print(f"[{image}] {obj}: compile errors")
        for line in errors.splitlines():
            if ": error: " in line:
                kinds[error_kind(line)] = kinds.get(error_kind(line), 0) + 1
    for kind, count in sorted(kinds.items(), key=lambda kv: (-kv[1], kv[0])):
        print(f"{count:7d}  {kind}")
    for image, obj, _, _, differences, *_ in different:
        print(f"[{image}] {obj}: layout differences")
        for difference in differences:
            print(f"  {difference}")
    if layouts:
        print(f"{sum(len(r[4]) for r in results)} layout differences in {len(different)} pairs")
    if stopped or broken or different or defects or any(row["missing_static"] for row in rows):
        raise SystemExit(1)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    default = "aarch64-apple-darwin" if sys.platform == "darwin" else TARGET
    parser.add_argument("--target", choices=(TARGET, "aarch64-apple-darwin"), default=default)
    parser.add_argument("--profile", choices=("debug", "release"), default="release")
    parser.add_argument("--toolchain-check", action="store_true")
    parser.add_argument("--clean", action="store_true")
    parser.add_argument("--route-calls", action="store_true",
                        help="debug build: calls between game functions go through the dispatcher, "
                             "so PE2_INTERPRET can run any function as original MIPS code")
    parser.add_argument("--sanitize", action="store_true",
                        help="debug build: report shifts by 32 or more and out-of-bounds array "
                             "indexing at run time ([ubsan] lines on stderr)")
    parser.add_argument("--addr32", action="store_true",
                        help="rewrite each unit's sources with the addr32 tool (aarch64-apple-darwin)")
    parser.add_argument("--measure", action="store_true",
                        help="with --addr32: write the output and compile it even when generation stops")
    parser.add_argument("--layouts", action="store_true",
                        help="with --addr32: compare record layouts of the original and the generated unit")
    parser.add_argument("--image", default="", help="with --addr32: select one image")
    parser.add_argument("--filter", default="", help="with --addr32: only objects starting with this prefix")
    args = parser.parse_args()
    if args.addr32:
        if args.target != ADDR32_TARGET:
            parser.error("--addr32 requires --target aarch64-apple-darwin")
        if args.toolchain_check or args.clean or args.route_calls or args.sanitize:
            parser.error("--addr32 must run separately")
        addr32_mode(args.filter, args.profile, args.measure, args.layouts, args.image)
        return
    if args.image or args.filter or args.measure or args.layouts:
        parser.error("--image, --filter, --measure and --layouts require --addr32")
    if args.toolchain_check:
        if args.clean or args.route_calls or args.sanitize:
            parser.error("--toolchain-check must run separately")
        directory = BUILD / args.target / args.profile
        directory.mkdir(parents=True, exist_ok=True)
        obj = directory / "toolchain.o"
        archive = directory / ("toolchain.lib" if args.target == TARGET else "libtoolchain.a")
        width = 4 if args.target == TARGET else 8
        run(["clang", f"--target={args.target}", "-ffp-contract=off",
             "-O2" if args.profile == "release" else "-g", "-x", "c", "-c", "-", "-o", obj],
            input=f'_Static_assert(sizeof(void *) == {width}, "ABI"); int width(void) {{ return sizeof(void *); }}')
        run(["llvm-ar", "rcs", archive, obj])
        print(archive)
        return
    if args.target != TARGET:
        parser.error("ARM64 port pending; use --toolchain-check")
    if args.clean:
        for d in (OBJ_DIR, LINK_DIR, GAME_DIR, BUILD / "port_include"):
            shutil.rmtree(d, ignore_errors=True)

    tools = ROOT / "tools"
    print("[1/5] port headers")
    run([sys.executable, tools / "gen_port_headers.py"])

    print("[2/5] compile")
    units = json.loads((BUILD / "units.json").read_text())
    keep = static_functions(units)
    units, keep = add_port_units(units, keep)
    all_units = BUILD / "units_port.json"
    all_units.write_text(json.dumps(units, indent=1), encoding="utf-8")
    cflags = GAME_CFLAGS + (SANITIZE_CFLAGS if args.sanitize else [])
    # Every unit is recompiled when the flags or include paths change (e.g.
    # into or out of a sanitized build).
    stamp = OBJ_DIR / "cflags.txt"
    OBJ_DIR.mkdir(parents=True, exist_ok=True)
    # A new port SDK header shadows the decomp's without touching any
    # dependency file, so their names are part of the signature too.
    sdk_headers = sorted(h.relative_to(SDK_HEADERS).as_posix() for h in SDK_HEADERS.rglob("*.h"))
    signature = " ".join([*cflags, *(str(i) for i in INCLUDES), *sdk_headers])
    if not stamp.exists() or stamp.read_text(encoding="utf-8") != signature:
        stamp.write_text(signature, encoding="utf-8")
    with concurrent.futures.ThreadPoolExecutor(os.cpu_count()) as pool:
        built = sum(pool.map(lambda u: compile_unit(u, keep[u["object"]], cflags, stamp), units))
    print(f"      {built} of {len(units)} units recompiled")
    check_no_sdk_headers()

    print("[3/5] pclink")
    run([sys.executable, tools / "pclink.py", "--units", all_units, *(["--route-calls"] if args.route_calls else [])])
    print("      " + (LINK_DIR / "report.txt").read_text().split("\n\n")[0].replace("\n", "\n      "))

    print("[4/5] runtime")
    GAME_DIR.mkdir(parents=True, exist_ok=True)
    extra = []
    run(["clang", f"--target={TARGET}", "-c", LINK_DIR / "psx_abs.s", "-o", GAME_DIR / "psx_abs.obj"])
    extra.append(GAME_DIR / "psx_abs.obj")
    for src in sorted((ROOT / "port" / "src").glob("*.s")):
        obj = GAME_DIR / f"{src.stem}.obj"
        run(["clang", f"--target={TARGET}", "-c", src, "-o", obj])
        extra.append(obj)
    for src in [LINK_DIR / "thunks.c", LINK_DIR / "pcrt_stubs.c", *sorted((ROOT / "port" / "src").glob("*.c"))]:
        obj = GAME_DIR / f"{src.stem}.obj"
        run(["clang", "-c", *RUNTIME_CFLAGS, "-o", obj, src])
        extra.append(obj)

    tests = []
    for name in ("gte", "memory"):
        obj = GAME_DIR / f"{name}_test.obj"
        flags = ["-Dmain=pc_test_gte"] if name == "gte" else [
            "-D_LANGUAGE_C", "-DPC_PORT", "-Wno-gnu-folding-constant", *(f"-I{p}" for p in INCLUDES)
        ]
        run(["clang", "-c", *RUNTIME_CFLAGS, *flags, "-o", obj, ROOT / "port" / "tests" / f"{name}_test.c"])
        tests.append(obj)
    run(["llvm-lib", f"/out:{GAME_DIR / 'pe2tests.lib'}", *tests])

    print("[5/5] archive")
    lib = GAME_DIR / "pe2game.lib"
    lib.unlink(missing_ok=True)
    objects = sorted((LINK_DIR / "obj").rglob("*.obj")) + extra
    rsp = GAME_DIR / "pe2game.rsp"
    rsp.write_text("\n".join(f'"{o}"' for o in objects), encoding="utf-8")
    run(["llvm-lib", f"/out:{lib}", f"@{rsp}"])
    print(f"      {lib} ({len(objects)} objects, {lib.stat().st_size // 1024} KiB)")


if __name__ == "__main__":
    main()
