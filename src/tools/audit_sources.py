"""Index 32-bit migration candidates by source location, including inactive branches.

Run from the repository root with python3.12 src/tools/audit_sources.py DIRECTORY.
The lexical pass keeps macros and included fragments. It cannot resolve typedefs,
infer operand types or identify indirect calls through aliases. See PLAN-64bits.md.
"""

import argparse
import csv
import hashlib
import json
import re
from collections import Counter
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
COMMON = {
    "sign": r"<<|>>|\b(?:signed|unsigned|[ui]\d+|s(?:8|16|32|64))\b",
    "alignment": r"\b(?:align(?:ed|of|_of|_to)?|_Alignof|_Alignas|offsetof|offset_of|unaligned)\b",
    "packed": r"\b(?:packed|pack|__packed__|PACKED)\b",
    "assembly": r"\b(?:__asm__|__asm|asm|global_asm|naked_asm)\b",
}
C = {
    "pointer": r"\*|->|\b(?:NULL|pc_psx_ptr)\b",
    "function": r"\(\s*\*\s*\w*\s*(?:\[[^\]]*\]\s*)?\)\s*\(|\b(?:callback|Callback)\w*\b",
    "width": r"\b(?:long|u_long|size_t|ptrdiff_t|u?intptr_t|sizeof)\b|\b(?:0[xX][\da-fA-F]+|\d+)[uU]?[lL][uU]?\b",
    "bitfield": r"\b\w+\s*:\s*\d+\s*[,;]",
    "ffi": r"\b(?:extern|(?:pc|pcrt)_\w+)\b",
    "memory": r"\b(?:memcpy|memmove|memset|memcmp|bcopy)\b",
}
RUST = {
    "pointer": r"\*\s*(?:const|mut)\b|\b(?:as_ptr|as_mut_ptr|NonNull|null_mut|null|addr_of|addr_of_mut)\b",
    "function": r"\bfn\s*\(|\b(?:Fn|FnMut|FnOnce)\b",
    "width": r"\b(?:usize|isize|size_of|size_of_val|c_ulong|c_long)\b|\bas\s+[iu](?:8|16|32)\b",
    "ffi": r"\b(?:extern|no_mangle|export_name|link_name|link|repr|(?:pc|pcrt)_\w+)\b",
    "memory": r"\b(?:transmute(?:_copy)?|from_raw(?:_parts(?:_mut)?)?|read_unaligned|write_unaligned|"
              r"copy_nonoverlapping|read_volatile|write_volatile|offset|wrapping_add|wrapping_sub)\b",
    "unsafe": r"\bunsafe\b",
}
ACTION = {
    "pointer": "1.4 pc_ptr/pc_addr; check null and storage",
    "function": "1.6 review signatures and indirect calls",
    "width": "check sizeof, long and narrowing against 32-bit storage",
    "alignment": "compare offsets and test unaligned access",
    "packed": "compare packed layout against i686",
    "bitfield": "compare bit offset, order and width",
    "sign": "check signedness, shifts and wrapping against i686",
    "assembly": "review instruction set, register width and calling convention",
    "ffi": "compare C/Rust signatures, ownership and pointer lifetime",
    "memory": "check copy length, alignment and aliasing",
    "unsafe": "review pointer provenance, bounds and lifetime",
}

# Keep line and column numbers when replacing comments and literals.
LITERALS = r"""//[^\n]*|/\*.*?\*/|"(?:\\.|[^"\\])*"|'(?:\\.|[^'\\\n])+'"""
MASK = {
    ".rs": re.compile(r'(?<!\w)b?r(?P<hash>#{0,255})".*?"(?P=hash)|'
                      + LITERALS.replace("[^'\\\n])+", "[^'\\\n])"), re.S),
    ".s": re.compile(r"#[^\n]*|//[^\n]*|/\*.*?\*/", re.S),
    ".c": re.compile(LITERALS, re.S),
}
PATTERNS = {lang: {key: re.compile(value) for key, value in (COMMON | rules).items()}
            for lang, rules in ((".c", C), (".rs", RUST))}


def findings(path: Path, source: str):
    lang = path.suffix if path.suffix in (".rs", ".s") else ".c"
    masked = MASK[lang].sub(lambda match: re.sub(r"[^\n]", " ", match.group()), source)
    for number, line in enumerate(masked.split("\n"), 1):
        if lang == ".s":
            if line.strip():
                yield number, len(line) - len(line.lstrip()) + 1, "assembly"
            continue
        for category, pattern in PATTERNS[lang].items():
            match = pattern.search(line)
            if match:
                yield number, match.start() + 1, category


def sources(root: Path):
    units = json.loads((root / "snapshot/units.json").read_text())
    counts = Counter(root / "decomp" / unit["source"] for unit in units)
    files = set(counts)
    for tree in ("decomp/src", "decomp/include", "port", "crates"):
        for path in (root / tree).rglob("*"):
            if path.suffix in (".c", ".h", ".inc", ".s", ".rs") and path.is_file():
                files.add(path)
    return counts, sorted(files)


def audit(root: Path, directory: Path):
    units, files = sources(root)
    directory.mkdir(parents=True, exist_ok=True)
    totals = Counter()
    with (directory / "sources.tsv").open("w", encoding="utf-8", newline="") as rows, \
         (directory / "sources-files.tsv").open("w", encoding="utf-8", newline="") as index:
        output = csv.writer(rows, delimiter="\t", lineterminator="\n")
        manifest = csv.writer(index, delimiter="\t", lineterminator="\n")
        output.writerow(("file", "line", "column", "category", "review"))
        manifest.writerow(("file", "units", "sha256", "findings"))
        for path in files:
            name = path.relative_to(root).as_posix()
            data = path.read_bytes()
            count = 0
            for line, column, category in findings(path, data.decode("utf-8", errors="surrogateescape")):
                output.writerow((name, line, column, category, ACTION[category]))
                totals[category] += 1
                count += 1
            manifest.writerow((name, units[path], hashlib.sha256(data).hexdigest(), count))
    print(f"{sum(units.values())} units, {len(units)} distinct sources, {len(files)} files")
    print(dict(sorted(totals.items())))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    audit(ROOT, parser.parse_args().directory)
